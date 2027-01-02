use crate::{
    capture::{Capture, Pixels, Read},
    post,
    reader::{
        readouts,
        shop::{Probe, Stamp, Strip, Supplements},
        Frame, Reader,
    },
    viewport::Viewport,
    Shared,
};
use anyhow::{ensure, Context, Result};
use serde_json::json;
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

#[cfg(not(feature = "smoke"))]
#[path = "clipboard_image.rs"]
mod clipboard_image;

#[path = "worker/settlement.rs"]
mod settlement;

pub enum Task {
    Read {
        epoch: u64,
        force: bool,
    },
    Import {
        epoch: u64,
        image: Option<arboard::ImageData<'static>>,
    },
    ArchiveLineups(bool),
    ScanTarget(u64),
    Lineup {
        request: u64,
        paste: bool,
    },
    Opponent {
        epoch: u64,
        request: u64,
        paste: bool,
    },
    Stop,
    Library,
    Artwork(Arc<serde_json::Value>, crate::reader::Artwork),
    Interval(u64),
    RefreshOverlay,
}

fn get_picture() -> Result<arboard::ImageData<'static>> {
    use arboard::Error::{ClipboardOccupied, ContentNotAvailable};
    for attempt in 0..4 {
        #[cfg(feature = "smoke")]
        let read = crate::smoke::picture();
        #[cfg(not(feature = "smoke"))]
        let read = clipboard_image::read();
        match read {
            Ok(image) => return Ok(image),
            Err(ClipboardOccupied) if attempt < 3 => thread::sleep(Duration::from_millis(45)),
            Err(ClipboardOccupied) => anyhow::bail!("剪贴板正忙，请稍后重试"),
            Err(ContentNotAvailable) => anyhow::bail!("剪贴板里没有图片，请先复制一张对局截图"),
            Err(_) => anyhow::bail!("无法读取剪贴板图片，请重新截图"),
        }
    }
    unreachable!()
}

// An explicit local replay can supply the same pixels without replacing whatever
// the user has copied since. Read the pipe off the capture thread, at most once.
#[cfg(not(feature = "smoke"))]
pub fn startup_preview(app: &AppHandle, state: &Shared) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--preview-stdin"))
            || state.epoch.load(Ordering::SeqCst) != 0
        {
            return;
        }
        let app = app.clone();
        let tx = state.tx.clone();
        thread::spawn(move || {
            crate::low_priority();
            if let Some(image) = clipboard_image::preview_png(std::io::stdin().lock()) {
                let _ = tx.send(Task::Import {
                    epoch: 0,
                    image: Some(image),
                });
            } else {
                post(&app, "toast", "无法从标准输入读取 PNG 图片");
            }
        });
    });
}

fn picture_pixels<'a>(image: &'a arboard::ImageData<'_>) -> Result<Pixels<'a>> {
    let (width, height) = (image.width, image.height);
    let count = width.checked_mul(height).context("截图尺寸过大")?;
    ensure!(
        width >= 8 && height >= 8 && count <= 40_000_000 && image.bytes.len() == count * 4,
        "截图尺寸异常，请重新截图"
    );
    Ok(Pixels {
        data: &image.bytes,
        width,
        height,
        stride: width * 4,
        bgra: false,
    })
}

fn import_picture(state: &Shared, image: arboard::ImageData<'_>) -> Result<Frame> {
    let pixels = picture_pixels(&image)?;
    // A separate reader preserves all live-region caches if the import fails.
    let db = state.lib.read().unwrap().clone();
    let mut reader = Reader::new(&db, &state.dir.join("img"))?;
    let frame = reader.screenshot(pixels)?;
    if let Some(season) = frame.season_mismatch {
        anyhow::bail!("疑似 S{season} 截图，与当前 S{} 资料不符", db["set"]);
    }
    ensure!(frame.matched, "未识别到棋盘，请复制完整的 PC 版备战截图");
    Ok(frame)
}

// One capture and full-board reader. A separate bounded OCR queue only sees
// cropped name strips. Sleeping on a channel costs no timer ticks
// while paused, and missed ticks never queue catch-up work.
pub fn launch(app: AppHandle, state: Arc<Shared>, rx: Receiver<Task>) {
    thread::Builder::new()
        .name("buddy-vision".into())
        .spawn(move || {
            crate::low_priority();
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                post(&app, "error", "无法初始化 Windows 识别服务");
                return;
            }
            run(&app, &state, rx);
            unsafe {
                RoUninitialize();
            }
        })
        .expect("无法启动识别线程");
}
fn set_playing(app: &AppHandle, state: &Shared, playing: bool) {
    if state.playing.swap(playing, Ordering::SeqCst) != playing {
        crate::app_update::notify(app);
    }
}
fn run(app: &AppHandle, state: &Shared, rx: Receiver<Task>) {
    let mut capture = None;
    let mut reader: Option<Reader> = None;
    let supplements = Supplements::default();
    let mut interval = 2000;
    let mut next: Option<Instant> = None;
    let mut current = 0;
    let mut pace = Schedule::default();
    let mut last_match = None;
    let mut archive_enabled = false;
    let mut target: Option<(u64, Instant)> = None;
    loop {
        let task = if let Some(at) = next {
            match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(t) => t,
                Err(RecvTimeoutError::Timeout) => Task::Read {
                    epoch: current,
                    force: false,
                },
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(t) = rx.recv() else { break };
            t
        };
        let (epoch, force) = match task {
            Task::ScanTarget(request) => {
                pace.level = None;
                if request != 0 {
                    pace.settlement = Default::default();
                }
                target = (request != 0 && state.live.load(Ordering::SeqCst))
                    .then(|| (request, Instant::now() + Duration::from_secs(30)));
                if let Some(r) = &mut reader {
                    r.archive.reset();
                }
                if target.is_some() && next.is_some() {
                    pace.probed = None;
                    state.hud.reset();
                    pace.full = None;
                    next = Some(Instant::now());
                }
                continue;
            }
            Task::ArchiveLineups(enabled) => {
                archive_enabled = enabled;
                if let Some(r) = &mut reader {
                    r.archive.reset();
                }
                continue;
            }
            Task::Interval(ms) => {
                interval = ms;
                if next.is_some() {
                    pace.full = None;
                    next = Some(Instant::now());
                }
                continue;
            }
            Task::RefreshOverlay => {
                // Wake only an already running reader. Keep caches, live epoch and AI session.
                if next.is_some() && state.live.load(Ordering::SeqCst) {
                    pace.full = None;
                    next = Some(Instant::now());
                }
                continue;
            }
            Task::Stop => {
                target = None;
                last_match = None;
                set_playing(app, state, false);
                pace = Schedule::default();
                state.hud.reset();
                capture = None;
                reader = None;
                next = None;
                continue;
            }
            Task::Artwork(db, tables) => {
                if let Some(r) = &mut reader {
                    // A metadata-only sync can replace the Arc while icons
                    // are downloading. Retain them only for an identical catalog.
                    let current = state.lib.read().unwrap().clone();
                    if Arc::ptr_eq(&db, &current) || crate::data::same_artwork(&db, &current) {
                        r.update_art(tables);
                    }
                }
                continue;
            }
            Task::Library => {
                target = None;
                pace = Schedule::default();
                state.hud.reset();
                reader = None;
                continue;
            }
            Task::Read { epoch, force } => (epoch, force),
            Task::Lineup { request, paste } => {
                // Explicit one-shot read. No live frame, tracking, learning or AI event.
                let db = state.lib.read().unwrap().clone();
                let result = (|| {
                    if paste {
                        let image = get_picture()?;
                        let px = picture_pixels(&image)?;
                        return crate::reader::lineup::read(
                            Viewport::detect(&px).pixels(&px),
                            &db,
                            true,
                        );
                    }
                    #[cfg(feature = "smoke")]
                    return crate::smoke::lineup(&db);
                    #[cfg(not(feature = "smoke"))]
                    Capture::refresh(&mut None, 1000)?.read(|px| {
                        crate::reader::lineup::read(Viewport::detect(&px).pixels(&px), &db, false)
                    })
                })();
                let data = match result {
                    Ok(ids) => json!({"request":request, "ids":ids}),
                    Err(e) => json!({"request":request, "error":e.to_string()}),
                };
                post(app, "lineupRead", data);
                continue;
            }
            Task::Opponent {
                epoch,
                request,
                paste,
            } => {
                let read = (|| -> Result<Frame> {
                    if paste {
                        return import_picture(state, get_picture()?);
                    }
                    let mut snapshot = None;
                    Capture::refresh(&mut snapshot, interval)?;
                    let db = state.lib.read().unwrap().clone();
                    let mut eye = Reader::new(&db, &state.dir.join("img"))?;
                    let frame = snapshot
                        .as_ref()
                        .context("请先切到对手的棋盘")?
                        .read(|px| eye.scan(Viewport::detect(&px).pixels(&px), true))?;
                    ensure!(frame.matched, "未识别到对手棋盘");
                    Ok(frame)
                })();
                if state.epoch.load(Ordering::SeqCst) == epoch {
                    match read {
                        Ok(frame) => post(
                            app,
                            "rival",
                            json!({"request":request,"traits":frame.traits,"units":frame.units,"round":frame.round,
                                "fromPaste":paste,
                                "pieces":frame.pieces.iter().map(|p|json!({
                                    "name":p.name,"slot":p.slot,"x":p.x,"y":p.y,
                                    "confidence":p.confidence,"star":p.star
                                })).collect::<Vec<_>>()}),
                        ),
                        Err(e) => post(
                            app,
                            "rival",
                            json!({"request":request,"error":e.to_string()}),
                        ),
                    }
                }
                continue;
            }
            Task::Import { epoch, image } => {
                target = None;
                let replay = image.is_some();
                if epoch != state.epoch.load(Ordering::SeqCst) {
                    if !replay {
                        post(app, "importDone", "");
                    }
                    continue;
                }
                let result = image
                    .map_or_else(get_picture, Ok)
                    .and_then(|i| import_picture(state, i));
                if epoch != state.epoch.load(Ordering::SeqCst) {
                    if !replay {
                        post(app, "importDone", "");
                    }
                    continue;
                }
                match result {
                    Ok(frame) => {
                        pace = Schedule::default();
                        state.hud.reset();
                        state.live.store(false, Ordering::SeqCst);
                        state.log.gap("preview");
                        last_match = None;
                        set_playing(app, state, false);
                        capture = None;
                        reader = None;
                        next = None;
                        post(app, "frame", json!({"source":"clipboard","frame":frame}));
                        post(
                            app,
                            "importDone",
                            if replay {
                                "已导入截图"
                            } else {
                                "已从剪贴板导入棋盘"
                            },
                        );
                    }
                    Err(error) => post(app, "importDone", error.to_string()),
                }
                continue;
            }
        };
        if epoch != state.epoch.load(Ordering::SeqCst) {
            continue;
        }
        current = epoch;
        let live = state.live.load(Ordering::SeqCst);
        if force || !live {
            pace.settlement = Default::default();
        }
        let from = if live { "live" } else { "once" };
        let begin = Instant::now();
        let mut delay = interval;
        if force || !live || target.is_some_and(|(_, until)| begin >= until) {
            target = None;
        }
        let mut selection = None;
        let mut suspended = false;
        let focus = state.hud.focus_epoch();
        let mut serial = 0;
        let mut observed = crate::diagnostics::BoardKey::default();
        let mut rolling = false;
        let mut result = (|| -> Result<Option<Frame>> {
            let fast = live && state.hud.fast();
            // A minimized but still existing game is a focus change, not a
            // capture failure. Preserve its reader (including replay state).
            if live && capture.as_ref().is_some_and(Capture::background) {
                suspended = true;
                return Ok(None);
            }
            let c = Capture::refresh(
                &mut capture,
                if pace.away {
                    2000
                } else if fast && pace.ready {
                    pace.poll(begin)
                } else {
                    interval
                },
            )?;
            let game = c.target();
            if live && (!c.foreground() || pace.focus_epoch != focus) {
                suspended = true;
                return Ok(None);
            }
            if pace.game.is_some_and(|old| old != game) {
                target = None;
                reader = None;
                state.hud.reset();
                pace = Schedule {
                    game: Some(game),
                    focus_epoch: focus,
                    ..Default::default()
                };
                if live {
                    suspended = true;
                    return Ok(None);
                }
            }
            if live && !pace.settled(game, Instant::now()) {
                delay = RESUME_MS;
                return Ok(None);
            }
            if live && pace.away {
                let fresh = Capture::restart(&mut capture, interval)?;
                if !fresh.foreground() || fresh.target() != game {
                    suspended = true;
                    return Ok(None);
                }
            }
            let c = capture.as_ref().context("等待游戏窗口")?;
            if reader.is_none() {
                let db = state.lib.read().unwrap().clone();
                reader = Some(Reader::new(&db, &state.dir.join("img"))?);
            }
            let r = reader.as_mut().unwrap();
            let picking = target.is_some();
            let may_probe = fast && !force && !picking && !pace.away && pace.ready;
            let full = !may_probe || pace.needs_board(begin);
            let mut stamp = None;
            let mut board = if full {
                let db = (live && (picking || archive_enabled && !pace.ready))
                    .then(|| state.lib.read().unwrap().clone());
                if !may_probe {
                    r.cancel_supplement();
                }
                let board = c.board(|pixels| {
                    let area = Viewport::detect(&pixels);
                    let pixels = area.pixels(&pixels);
                    let changed = pace.area != area;
                    if changed {
                        pace.reset_layout();
                        r.reset_fast_cache();
                        r.archive.reset();
                        state.hud.reset();
                    }
                    let frame = r.scan_game(
                        crate::capture::Pixels { ..pixels },
                        force || pace.away || changed,
                        db.as_deref(),
                        picking,
                    )?;
                    r.finish_board(
                        frame.round.as_deref(),
                        may_probe && pace.same_scene(&frame, area),
                    );
                    if may_probe && pace.can_overtake(&frame, area, begin.elapsed()) {
                        stamp = Some(Stamp::capture(&pixels, &frame.strip));
                    }
                    let frost = (live
                        && !picking
                        && frame.matched
                        && !frame.scout
                        && !frame.finished
                        && !frame.replay
                        && frame.season_mismatch.is_none()
                        && frame.lineup_page.is_none())
                    .then(|| state.hud.sample(&pixels))
                    .flatten();
                    Ok((frame, frost, area))
                })?;
                if epoch != state.epoch.load(Ordering::SeqCst) {
                    return Ok(None);
                }
                let (frame, frost, area) = match board {
                    Read::Frame(data) => data,
                    Read::Resized => anyhow::bail!("窗口分辨率已改变，正在重新适配"),
                    Read::Idle
                        if live
                            && !force
                            && !picking
                            && pace.missing_result_frame(
                                r.pending_settlement(),
                                game,
                                focus,
                                c.foreground_at(pace.area),
                                Instant::now(),
                            ) =>
                    {
                        // The previous result already withdrew the HUD. A static
                        // animation is no new observation; post nothing and keep
                        // the same reader for a fresh frame, never a cached rank.
                        delay = 240;
                        return Ok(None);
                    }
                    Read::Idle
                        if live
                            && !picking
                            && !pace.away
                            && pace.game == Some(game)
                            && c.foreground_at(pace.area)
                            && state.hud.reading_gap(focus, game, pace.area) =>
                    {
                        // An empty pool does not prove a pause, a new board, or
                        // a purchase. Cancel all marks and require a full read.
                        if !pace.dirty {
                            post(app, "shopDirty", "");
                        }
                        pace.missed_board();
                        r.cancel_supplement();
                        r.reset_fast_cache();
                        r.archive.reset();
                        delay = 260;
                        return Ok(None);
                    }
                    Read::Idle => anyhow::bail!("暂时没有画面，请检查全屏模式或窗口状态"),
                };
                if live && (!c.foreground_at(area) || focus != state.hud.focus_epoch()) {
                    suspended = true;
                    return Ok(None);
                }
                Some((frame, frost, area))
            } else {
                None
            };
            // The same WGC pool may already hold a newer shop after slow full
            // OCR. Never publish an expired board and briefly flash an old buy.
            if board.is_none() || stamp.is_some() {
                let at = Instant::now();
                let probe = c.shop(pace.area, |px| {
                    Ok(
                        (!readouts::replay_in_strip(&px, pace.area.height)).then(|| {
                            let latest = r.quick_probe(&px, pace.strip.pc, &supplements);
                            let same = stamp.as_ref().is_some_and(|s| s.matches(&px));
                            (latest, same)
                        }),
                    )
                })?;
                if epoch != state.epoch.load(Ordering::SeqCst) {
                    return Ok(None);
                }
                if !c.foreground() || focus != state.hud.focus_epoch() {
                    suspended = true;
                    return Ok(None);
                }
                if matches!(probe, Read::Resized | Read::Frame(None)) {
                    if matches!(probe, Read::Frame(None)) {
                        r.suspend_for_replay();
                    }
                    // The window may be unchanged while the content switches
                    // between a native layout and centered black margins.
                    state.hud.reset();
                    if epoch == state.epoch.load(Ordering::SeqCst) && !pace.dirty {
                        post(app, "shopDirty", "");
                    }
                    pace.reset_layout();
                    r.reset_fast_cache();
                    r.archive.reset();
                    delay = 65;
                    return Ok(None);
                }
                if let Read::Frame(Some((probe, same))) = probe {
                    let strip = &probe.strip;
                    if !c.foreground_at(pace.area) {
                        suspended = true;
                        return Ok(None);
                    }
                    // A full read and its matching probe cannot confirm one
                    // another. Only supersede a slow board if the shop moved on.
                    let overtake = board.is_some();
                    if let Some((frame, _, _)) = &mut board {
                        if *strip != frame.strip && same {
                            // The reader can have fewer labels than the supplement,
                            // or disagree on gold across the two crop geometries.
                            // Deliver the board once without an actionable conflict.
                            // Do not count the quick-read name as independent
                            // full-board evidence for an unlock.
                            pace.probed = None;
                            if !reconcile_same_image(frame, strip) {
                                r.reject_conflict(&frame.strip);
                                pace.level = None;
                            }
                        } else if *strip != frame.strip {
                            if pace.overtaken(at) {
                                state.hud.reading_gap(focus, game, pace.area);
                                r.discard_transactions();
                            } else {
                                state.hud.await_board(frame);
                            }
                            board = None;
                        }
                    }
                    if board.is_none() {
                        let changed = overtake || pace.strip != *strip;
                        if changed {
                            if !pace.dirty {
                                post(app, "shopDirty", "");
                                pace.dirty = true;
                            }
                            r.observe_roll(strip);
                        }
                        let supplement = probe.supplement;
                        pace.observe_probe(probe, at);
                        // A static shop can yield no new capture until the next full scan.
                        let remaining = pace.full.map_or(0, |at| {
                            at.saturating_duration_since(Instant::now()).as_millis() as u64
                        });
                        let Some(hold) = state.hud.publish_probe(
                            focus,
                            game,
                            pace.area,
                            pace.strip.clone(),
                            remaining + 650,
                            (changed && epoch == state.epoch.load(Ordering::SeqCst))
                                .then_some((&state.log, at, supplement)),
                        ) else {
                            suspended = true;
                            return Ok(None);
                        };
                        if hold {
                            pace.recheck_soon(at);
                        }
                    }
                }
            }
            let Some((mut frame, frost, area)) = board else {
                delay = pace.poll(Instant::now());
                return Ok(None);
            };
            if let Some(record) = r.archive.take() {
                if let Some((request, until)) = target {
                    if Instant::now() < until {
                        selection = Some(json!({"request":request,"record":record}));
                    }
                } else if archive_enabled {
                    post(app, "lineupSaved", record);
                }
            }
            if r.archive.pending() {
                delay = delay.min(650);
            }
            if fast && !picking && !force && !pace.away && pace.area == area {
                pace.verify_shop(&mut frame, begin);
            }
            if !live || picking || force || pace.away || pace.area != area {
                pace.level = None;
            }
            if live && !picking {
                pace.stabilize_level(&mut frame, begin);
                pace.settlement
                    .observe(&frame, r.pending_settlement(), begin);
            }
            pace.away = false;
            pace.returned = None;
            pace.dirty = false;
            pace.recheck = false;
            pace.overtaken_since = None;
            pace.probed = None;
            pace.size = (frame.width, frame.height);
            pace.area = area;
            pace.game = Some(game);
            if frame.finished || frame.replay || frame.season_mismatch.is_some() {
                target = None;
            }
            let show = live
                && !picking
                && !frame.replay
                && !frame.scout
                && !frame.finished
                && frame.season_mismatch.is_none()
                && (frame.matched || frame.draft);
            pace.ready = show && !frame.combat && !frame.draft && frame.choices.is_empty();
            if picking {
                // Speed up only while the drawer is visible. No extra board
                // inference before it opens, and no OCR on fast shop probes.
                if frame.lineup_page.is_some() {
                    delay = delay.min(850);
                }
            } else if frame.finished {
                // In the result animation the buttons often precede the rank.
                // Recheck the narrow title crop briefly, then resume idle pace.
                delay = pace.result_delay(&frame, interval);
            } else if frame.combat {
                delay = interval.max(3200);
            } else if fast && pace.ready {
                if pace.strip.ids != frame.strip.ids && pace.strip.ids.iter().any(Option::is_some) {
                    pace.burst = Some(begin + Duration::from_millis(1400));
                }
                delay = pace.poll(Instant::now());
                pace.full = Some(begin + Duration::from_millis(interval));
            }
            rolling = fast
                && pace.ready
                && pace
                    .burst
                    .is_some_and(|u| u > begin + Duration::from_millis(950));
            pace.strip = frame.strip.clone();
            if show {
                let Some(key) = state.hud.publish_board(
                    focus,
                    game,
                    pace.area,
                    &frame,
                    frost,
                    if fast && pace.ready {
                        interval + 650
                    } else {
                        delay + 600
                    },
                    (epoch == state.epoch.load(Ordering::SeqCst)).then_some(&state.log),
                ) else {
                    suspended = true;
                    return Ok(None);
                };
                serial = key.serial;
                observed = key;
            } else if live
                && target.is_some()
                && (frame.lineup_page.is_some() || frame.matched)
                && !frame.scout
            {
                // Give the drawer its own epoch. It can carry only the scan status,
                // never the last buy action, board labels or shop fingerprints.
                state.hud.reset();
                let Some(seq) = state.hud.publish_current(
                    focus,
                    game,
                    pace.area,
                    Strip {
                        pc: true,
                        ..Default::default()
                    },
                    false,
                    delay + 650,
                ) else {
                    suspended = true;
                    return Ok(None);
                };
                serial = seq;
            } else if live && !picking && frame.board_gap {
                if state.hud.reading_gap(focus, game, pace.area) {
                    // Retry once sooner while a confirmed board is missing.
                    delay = delay.min(450);
                }
            } else {
                state.hud.reset();
            }
            Ok(Some(frame))
        })();
        if live
            && epoch == state.epoch.load(Ordering::SeqCst)
            && (suspended
                || focus != state.hud.focus_epoch()
                || (result.is_ok() && capture.as_ref().is_some_and(|c| !c.foreground())))
        {
            // Handle loss before capture, during a quick probe and during OCR
            // identically. No queued shop, level or pending archive crosses it.
            let current_focus = state.hud.focus_epoch();
            let already_notified = pace.focus_epoch != current_focus;
            if pace.suspend(current_focus) {
                state.hud.reset();
                state.log.gap("background");
                if !already_notified {
                    post(app, "suspended", "");
                }
                if let Some(r) = &mut reader {
                    r.archive.reset();
                    r.reset_fast_cache();
                }
            }
            suspended = true;
            result = Ok(None);
            delay = if capture.as_ref().is_some_and(Capture::foreground) {
                25
            } else {
                200
            };
        }
        if epoch == state.epoch.load(Ordering::SeqCst) {
            match &result {
                _ if !live => last_match = None,
                Ok(Some(frame)) if frame.finished || frame.replay => last_match = None,
                Ok(Some(frame))
                    if frame.matched
                        || frame.draft
                        || frame.combat
                        || frame.scout
                        || frame.season_mismatch.is_some() =>
                {
                    last_match = Some(begin)
                }
                Ok(Some(_)) | Err(_)
                    if last_match
                        .is_some_and(|t| begin.duration_since(t) > Duration::from_secs(40)) =>
                {
                    last_match = None
                }
                _ => {}
            }
            set_playing(app, state, last_match.is_some());
        }
        if !live || result.is_err() {
            capture = None;
            reader = None;
            pace = Schedule::default();
            state.hud.reset();
        }
        if result.is_ok() {
            if let Some(c) = &mut capture {
                c.set_interval(if suspended { 2000 } else { delay });
            }
        }
        next = live.then(|| {
            (begin + Duration::from_millis(delay))
                .max(Instant::now() + Duration::from_millis(if delay < 800 { 18 } else { 125 }))
        });
        if epoch == state.epoch.load(Ordering::SeqCst) {
            if live && state.log.enabled() {
                let before = state.log.active();
                match &result {
                    Ok(Some(f)) if target.is_none() => {
                        // A catalogue replacement may delay acquiring this read
                        // lock. Do not commit an early draw across a focus loss.
                        let db = state.lib.read().unwrap();
                        if epoch != state.epoch.load(Ordering::SeqCst)
                            || focus != state.hud.focus_epoch()
                            || capture.as_ref().is_none_or(|c| !c.foreground())
                        {
                            state.log.gap("background");
                        } else {
                            state
                                .log
                                .board(f, observed, begin.elapsed().as_millis(), rolling, &db);
                        }
                    }
                    Ok(Some(_)) => state.log.gap("lineup"),
                    Err(e) if e.to_string() == "等待金铲铲 PC 版启动" => {
                        state.log.end("game_exit", None)
                    }
                    Err(_) => state.log.gap("capture_failed"),
                    Ok(None) => {}
                }
                let active = state.log.active();
                if before != active {
                    post(
                        app,
                        "matchLogStatus",
                        if active {
                            "记录中 · 仅存本机，保留最近 10 局"
                        } else {
                            "已开启 · 等待下一局"
                        },
                    );
                }
                if state.log.failed() {
                    post(app, "matchLogStatus", "写入受限 · 请检查空间与目录权限");
                    post(
                        app,
                        "toast",
                        "实战日志写入受限，请检查目录权限、空间和单局大小",
                    );
                }
            }
            match result {
                Ok(Some(_))
                    if live
                        && (focus != state.hud.focus_epoch()
                            || capture.as_ref().is_none_or(|c| !c.foreground())) =>
                {
                    // A late OCR/log completion must not undo the suspension
                    // already sent by the foreground watcher.
                    state.hud.reset();
                    next = Some(Instant::now());
                }
                Ok(Some(frame)) => post(
                    app,
                    "frame",
                    json!({"source":from,"frame":frame,"serial":serial,"rolling":rolling,"target":selection,"scanRequest":target.map(|(id,_)| id)}),
                ),
                Ok(None) => {}
                Err(e) => post(app, "error", format!("{e}")),
            }
        }
    }
}
#[derive(Default)]
struct Schedule {
    level: Option<LevelRead>,
    ready: bool,
    result_retry: Option<(u64, usize)>,
    settlement: settlement::Window,
    probed: Option<Instant>,
    away: bool,
    focus_epoch: u64,
    returned: Option<Instant>,
    dirty: bool,
    recheck: bool,
    overtaken_since: Option<Instant>,
    full: Option<Instant>,
    burst: Option<Instant>,
    strip: Strip,
    size: (usize, usize),
    area: Viewport,
    game: Option<(isize, u32)>,
}
struct LevelRead {
    at: Instant,
    round: String,
    gold: u16,
    level: u16,
    confirmed: bool,
}
const RESUME_MS: u64 = 120;
impl Schedule {
    fn needs_board(&self, now: Instant) -> bool {
        let Some(deadline) = self.full else {
            return true;
        };
        if deadline > now {
            return false;
        }
        // Give the newest card a short opportunity to become legible before
        // a slow board scan. Continuous rolling cannot starve the board.
        self.burst
            .is_none_or(|until| until <= now + Duration::from_millis(1200))
            || now.duration_since(deadline) >= Duration::from_millis(400)
            || self.recheck
    }

    fn can_overtake(&self, frame: &Frame, area: Viewport, elapsed: Duration) -> bool {
        elapsed >= Duration::from_millis(65) && self.same_scene(frame, area)
    }

    fn same_scene(&self, frame: &Frame, area: Viewport) -> bool {
        self.area == area
            && frame.strip.rail.is_some()
            && self.strip.rail == frame.strip.rail
            && self.strip.pc == frame.strip.pc
            && frame.matched
            && frame.choices.is_empty()
            && !frame.combat
            && !frame.replay
            && !frame.scout
            && !frame.finished
            && !frame.draft
            && frame.lineup_page.is_none()
            && frame.season_mismatch.is_none()
    }

    // Continuous real changes must not extend the lifetime of an old
    // board indefinitely, nor start another slow scan at every poll.
    fn overtaken(&mut self, now: Instant) -> bool {
        let since = *self.overtaken_since.get_or_insert(now);
        let expired = now.saturating_duration_since(since) >= Duration::from_millis(650);
        self.full = Some(now + Duration::from_millis(if expired { 400 } else { 115 }));
        expired
    }

    fn observe_probe(&mut self, probe: Probe, now: Instant) {
        let strip = probe.strip;
        self.probed = Some(now);
        if self.strip.gold != strip.gold {
            self.level = None;
        }
        if probe.supplement.is_none()
            && (self.strip.ids != strip.ids || self.strip.empty != strip.empty)
        {
            self.burst = Some(now + Duration::from_millis(1400));
            let uncertain = strip.ids.iter().all(Option::is_none);
            if removed_one(&self.strip, &strip) || uncertain {
                self.recheck_soon(now);
            }
        }
        self.strip = strip;
    }

    fn recheck_soon(&mut self, now: Instant) {
        self.recheck = true;
        self.full = self.full.map(|f| f.min(now + Duration::from_millis(115)));
    }

    fn suspend(&mut self, focus: u64) -> bool {
        let first = !self.away;
        *self = Self {
            game: self.game,
            focus_epoch: focus,
            away: true,
            ..Default::default()
        };
        first
    }

    fn settled(&mut self, game: (isize, u32), now: Instant) -> bool {
        if !self.away {
            return true;
        }
        if self.game != Some(game) {
            self.game = Some(game);
            self.returned = None;
        }
        let since = *self.returned.get_or_insert(now);
        now.saturating_duration_since(since) >= Duration::from_millis(RESUME_MS)
    }

    // A missing name after rescaling is not evidence of a shop refresh.
    fn result_delay(&mut self, frame: &Frame, interval: u64) -> u64 {
        let Some(id) = frame
            .settlement_id
            .filter(|_| frame.finished && !frame.replay && frame.place.is_none())
        else {
            self.result_retry = None;
            return interval;
        };
        let attempt = self
            .result_retry
            .filter(|(key, _)| *key == id)
            .map_or(0, |(_, n)| n);
        let Some(&next) = [240, 420, 680, 950].get(attempt) else {
            return interval;
        };
        self.result_retry = Some((id, attempt + 1));
        next.min(interval)
    }

    fn missed_board(&mut self) {
        *self = Self {
            game: self.game,
            area: self.area,
            size: self.size,
            focus_epoch: self.focus_epoch,
            dirty: true,
            ..Default::default()
        };
    }

    // Preserve the process identity and foreground state for the next frame.
    fn reset_layout(&mut self) {
        *self = Self {
            game: self.game,
            away: self.away,
            focus_epoch: self.focus_epoch,
            returned: self.returned,
            ..Default::default()
        };
    }
    // A transient unreadable level is not a new level. Never infer it from
    // board size, transfer XP or extend the lifetime on a borrowed reading.
    fn stabilize_level(&mut self, frame: &mut Frame, now: Instant) {
        let prior = self.level.take();
        if !frame.matched
            || !frame.pc
            || frame.scout
            || frame.replay
            || frame.finished
            || frame.draft
            || frame.lineup_page.is_some()
            || frame.season_mismatch.is_some()
            || !frame.choices.is_empty()
        {
            return;
        }
        let e = &mut frame.economy;
        let (Some(round), Some(gold)) = (frame.round.as_deref(), e.gold) else {
            return;
        };
        let recent = prior.filter(|r| {
            r.round == round && now.saturating_duration_since(r.at) <= Duration::from_secs(9)
        });
        if let Some(level) = e.level.filter(|_| !e.level_held) {
            self.level = Some(LevelRead {
                at: now,
                round: round.to_owned(),
                gold,
                level,
                confirmed: recent.is_some_and(|r| r.level == level && r.gold == gold),
            });
        } else if let Some(last) =
            recent.filter(|r| r.confirmed && r.gold == gold && e.xp.is_none())
        {
            e.level = Some(last.level);
            e.level_held = true;
            self.level = Some(last);
        }
    }
    // The prep shop may last less than one full read interval. Pair the latest
    // foreground probe with the current full read, never two cached fast reads.
    fn verify_shop(&self, frame: &mut Frame, now: Instant) {
        if !self.ready
            || !frame.matched
            || frame.combat
            || frame.draft
            || frame.scout
            || frame.replay
            || frame.finished
            || frame.lineup_page.is_some()
            || frame.season_mismatch.is_some()
            || !frame.choices.is_empty()
            || self.size != (frame.width, frame.height)
            || self.strip.pc != frame.strip.pc
            || self.strip.rail != frame.strip.rail
            || !self
                .probed
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(900))
        {
            return;
        }
        for (old, current) in self.strip.ids.iter().zip(&frame.strip.ids) {
            if let Some(id) = current.as_ref().filter(|_| old == current) {
                if frame.shop.contains(id) && !frame.verified_shop.contains(id) {
                    frame.verified_shop.push(id.clone());
                }
            }
        }
    }
    fn poll(&self, now: Instant) -> u64 {
        if self.burst.is_some_and(|t| t > now) {
            65
        } else {
            165
        }
    }
}
// Caller has established an identical name band, geometry and own-board
// scene. A supplement may fill missing lettering, but two conflicting facts
// do not resolve one another. Keep the affected slot or balance unknown.
fn reconcile_same_image(frame: &mut Frame, latest: &Strip) -> bool {
    let board = &mut frame.strip;
    let mut consistent = true;
    if board.gold != latest.gold {
        board.gold = None;
        frame.economy.gold = None;
        consistent = false;
    }
    for i in 0..5 {
        if board.empty[i] != latest.empty[i]
            || (board.ids[i].is_some() && latest.ids[i].is_some() && board.ids[i] != latest.ids[i])
        {
            board.ids[i] = None;
            board.empty[i] = false;
            consistent = false;
        } else if board.ids[i].is_none() {
            board.ids[i].clone_from(&latest.ids[i]);
        }
    }
    frame.shop = board.names();
    if !consistent {
        frame.events.clear();
        frame.verified_shop.clear();
    }
    // A full read can also flag an obscuring panel. Supplemental lettering
    // must not grant fresh spending permissions over that independent veto.
    if !consistent || !board.fully_read() {
        frame.shop_complete = Some(false);
    }
    consistent
}
fn removed_one(a: &Strip, b: &Strip) -> bool {
    let mut n = 0;
    for (old, new) in a.ids.iter().zip(&b.ids) {
        if old != new {
            if new.is_some() {
                return false;
            }
            n += 1;
        }
    }
    n == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_away_cancels_bursts_and_requires_stable_foreground_before_reading() {
        let now = Instant::now();
        let game = (10, 12);
        let mut pace = Schedule {
            game: Some(game),
            ready: true,
            dirty: true,
            area: (1366, 768).into(),
            full: Some(now),
            burst: Some(now),
            probed: Some(now),
            ..Default::default()
        };
        pace.strip.ids[1] = Some("4558".into());
        assert!(pace.suspend(1));
        assert_eq!(pace.game, Some(game));
        assert!(pace.away && !pace.ready && !pace.dirty);
        assert!(pace.burst.is_none() && pace.full.is_none() && pace.probed.is_none());
        assert_eq!(pace.strip, Strip::default());
        assert!(!pace.settled(game, now));
        let wait = Duration::from_millis(RESUME_MS);
        assert!(!pace.settled(game, now + wait / 2));
        assert!(!pace.suspend(2), "do not re-post suspended on each poll");
        assert!(!pace.settled(game, now + wait));
        assert!(!pace.settled((10, 13), now + wait * 2));
        assert!(pace.settled((10, 13), now + wait * 3));
        pace.reset_layout();
        assert_eq!(pace.focus_epoch, 2);
        assert!(pace.away && pace.settled((10, 13), now + wait * 3));
    }

    #[test]
    fn changing_layout_does_not_count_as_a_roll_or_confirm_an_unlock() {
        let now = Instant::now();
        let mut strip = Strip::default();
        strip.ids[1] = Some("4558".into());
        strip.ids[4] = Some("2551".into());
        let mut pace = Schedule {
            ready: true,
            dirty: true,
            game: Some((1, 2)),
            area: Viewport {
                client: (1920, 1200),
                y: 60,
                ..Viewport::from((1920, 1080))
            },
            size: (1920, 1080),
            probed: Some(now),
            full: Some(now + Duration::from_secs(1)),
            burst: Some(now + Duration::from_millis(1350)),
            strip: strip.clone(),
            ..Default::default()
        };
        let mut frame = Frame {
            width: 1920,
            height: 1080,
            matched: true,
            shop: vec!["2551".into()],
            strip,
            ..Default::default()
        };
        frame.strip.ids[1] = None;
        pace.reset_layout();
        assert_eq!(pace.game, Some((1, 2)));
        assert!(!pace.ready && !pace.dirty);
        assert!(pace.full.is_none() && pace.probed.is_none());
        assert_eq!(pace.poll(now), 165);
        assert_eq!(pace.strip, Strip::default());
        assert_ne!(pace.area, Viewport::from((1920, 1200)));
        pace.verify_shop(&mut frame, now);
        assert!(frame.verified_shop.is_empty());
    }
    #[test]
    fn late_rank_retries_are_short_bounded_and_exclude_previews() {
        let mut pace = Schedule::default();
        let mut frame = Frame {
            finished: true,
            settlement_id: Some(1),
            ..Default::default()
        };
        for delay in [240, 420, 680, 950, 3000, 3000] {
            assert_eq!(pace.result_delay(&frame, 3000), delay);
        }
        frame.settlement_id = Some(2);
        assert_eq!(pace.result_delay(&frame, 3000), 240);
        frame.place = Some(1);
        assert_eq!(pace.result_delay(&frame, 3000), 3000);
        frame.place = None;
        frame.replay = true;
        assert_eq!(pace.result_delay(&frame, 3000), 3000);
        frame.replay = false;
        frame.settlement_id = None;
        assert_eq!(pace.result_delay(&frame, 3000), 3000);
    }

    #[test]
    fn idle_capture_preserves_only_the_surface_and_requires_a_full_read() {
        let now = Instant::now();
        let size = (1920, 1080);
        let mut pace = Schedule {
            game: Some((19, 3)),
            area: size.into(),
            size,
            ready: true,
            focus_epoch: 7,
            full: Some(now + Duration::from_secs(2)),
            probed: Some(now),
            burst: Some(now + Duration::from_secs(1)),
            ..Default::default()
        };
        pace.strip.ids[1] = Some("4558".into());
        pace.missed_board();
        assert_eq!(pace.game, Some((19, 3)));
        assert_eq!(pace.focus_epoch, 7);
        assert!(pace.area == size.into() && pace.size == size);
        assert!(pace.dirty && !pace.ready && pace.needs_board(now));
        assert!(pace.probed.is_none() && pace.burst.is_none() && pace.level.is_none());
        assert!(pace.strip == Strip::default());
    }

    #[test]
    fn pc_level_survives_only_a_short_same_round_gap() {
        let start = Instant::now();
        let mut frame = Frame {
            matched: true,
            pc: true,
            round: Some("4-6".into()),
            ..Default::default()
        };
        frame.economy.gold = Some(58);
        let mut read = frame.clone();
        read.economy.level = Some(9);
        let at = |seconds| start + Duration::from_secs(seconds);
        let confirm = || {
            let mut pace = Schedule::default();
            pace.stabilize_level(&mut read.clone(), at(0));
            pace.stabilize_level(&mut read.clone(), at(2));
            pace
        };
        let mut pace = confirm();
        for sec in [5, 7, 9, 12] {
            let mut missing = frame.clone();
            pace.stabilize_level(&mut missing, at(sec));
            assert_eq!(missing.economy.level, (sec < 12).then_some(9));
            assert_eq!(missing.economy.level_held, sec < 12);
            assert!(missing.economy.xp.is_none());
        }
        for i in 0..10 {
            let mut pace = confirm();
            let mut bad = frame.clone();
            match i {
                0 => bad.round = Some("4-7".into()),
                1 => bad.economy.gold = Some(54),
                2 => bad.scout = true,
                3 => bad.replay = true,
                4 => bad.finished = true,
                5 => bad.choices.push("1".into()),
                6 => bad.economy.xp = Some([4, 68]),
                7 => bad.economy.gold = None,
                8 => bad.pc = false,
                _ => bad.matched = false,
            }
            pace.stabilize_level(&mut bad, at(3));
            assert_eq!(bad.economy.level, None);
            let mut missing = frame.clone();
            pace.stabilize_level(&mut missing, at(4));
            assert_eq!(missing.economy.level, None);
        }
        let mut pace = confirm();
        let mut newer = frame.clone();
        newer.economy.level = Some(10);
        pace.stabilize_level(&mut newer, at(3));
        assert_eq!(newer.economy.level, Some(10));
        assert!(!newer.economy.level_held);
        pace.stabilize_level(&mut frame, at(4));
        assert_eq!(frame.economy.level, None);
    }
    #[test]
    fn quick_shop_needs_a_fresh_full_read_in_the_same_slot() {
        let now = Instant::now();
        let mut frame = Frame {
            matched: true,
            width: 2560,
            height: 1440,
            shop: vec!["2551".into()],
            ..Default::default()
        };
        frame.strip.ids[4] = Some("2551".into());
        let mut pace = Schedule {
            ready: true,
            size: (2560, 1440),
            probed: Some(now),
            strip: frame.strip.clone(),
            ..Default::default()
        };
        for mut bad in [
            Frame {
                scout: true,
                ..frame.clone()
            },
            Frame {
                replay: true,
                ..frame.clone()
            },
            Frame {
                lineup_page: Some("read"),
                ..frame.clone()
            },
            Frame {
                shop: vec![],
                ..frame.clone()
            },
            Frame {
                choices: vec!["123".into()],
                ..frame.clone()
            },
            Frame {
                season_mismatch: Some(16),
                ..frame.clone()
            },
        ] {
            pace.verify_shop(&mut bad, now);
            assert!(bad.verified_shop.is_empty());
        }
        pace.verify_shop(&mut frame, now + Duration::from_secs(2));
        assert!(frame.verified_shop.is_empty());
        pace.strip.ids.swap(1, 4);
        pace.verify_shop(&mut frame, now);
        assert!(frame.verified_shop.is_empty());
        pace.strip.ids.swap(1, 4);
        pace.verify_shop(&mut frame, now + Duration::from_millis(800));
        assert_eq!(frame.verified_shop, ["2551"]);
        assert!(frame.units.is_empty());
    }
    #[test]
    fn new_shop_wins_over_a_slow_read_but_no_other_scene() {
        let area = Viewport::from((2560, 1440));
        let strip = Strip {
            pc: true,
            rail: Some(crate::reader::shop::rail::Rail {
                top: 1222,
                edge: 849,
                clipped: None,
                centers: [357, 464, 571, 678, 785],
            }),
            ..Strip::default()
        };
        let pace = Schedule {
            area,
            ready: true,
            strip: strip.clone(),
            ..Schedule::default()
        };
        let ok = Frame {
            matched: true,
            strip,
            ..Frame::default()
        };
        let slow = Duration::from_millis(130);
        assert!(pace.can_overtake(&ok, area, slow));
        assert!(!pace.can_overtake(&ok, area, Duration::from_millis(3)));
        assert!(!pace.can_overtake(&ok, (1920, 1080).into(), slow));
        for other in [
            Frame {
                scout: true,
                ..ok.clone()
            },
            Frame {
                combat: true,
                ..ok.clone()
            },
            Frame {
                replay: true,
                ..ok.clone()
            },
            Frame {
                choices: vec!["A".into()],
                ..ok.clone()
            },
            Frame {
                draft: true,
                ..ok.clone()
            },
            Frame {
                finished: true,
                ..ok.clone()
            },
            Frame {
                lineup_page: Some("covered"),
                ..ok.clone()
            },
            Frame {
                season_mismatch: Some(1),
                ..ok.clone()
            },
            Frame::default(),
        ] {
            assert!(!pace.can_overtake(&other, area, slow));
        }
    }

    #[test]
    fn delayed_label_does_not_count_as_a_refresh_and_missing_duplicate_rushes_board() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut pace = Schedule {
            full: Some(after(75)),
            ready: true,
            ..Schedule::default()
        };
        let mut strip = Strip {
            gold: Some(54),
            ..Strip::default()
        };
        strip.ids[2] = Some("Y".into());
        pace.observe_probe(
            Probe {
                strip: strip.clone(),
                supplement: None,
            },
            start,
        );
        let burst = pace.burst;
        assert_eq!(pace.poll(after(5)), 65);
        assert!(!pace.needs_board(after(75)));
        strip.ids[4] = Some("Y".into());
        pace.observe_probe(
            Probe {
                strip: strip.clone(),
                supplement: Some(start),
            },
            after(92),
        );
        assert_eq!(burst, pace.burst);
        assert!(pace.needs_board(after(205)));
        pace.full = Some(after(2500));
        strip.ids[2] = None;
        strip.gold = Some(50);
        pace.observe_probe(
            Probe {
                strip: strip.clone(),
                supplement: None,
            },
            after(230),
        );
        assert_eq!(pace.strip.ids[4].as_deref(), Some("Y"));
        assert!(!pace.strip.empty[2]);
        assert!(!pace.strip.fully_read());
        assert_eq!(pace.full, Some(after(345)));
        assert!(pace.needs_board(after(345)));
        pace.observe_probe(
            Probe {
                strip,
                supplement: None,
            },
            after(350),
        );
        assert_eq!(pace.full, Some(after(345)));
    }

    #[test]
    fn identical_image_supplements_do_not_discard_the_board_or_authorize_spending() {
        let mut current = Frame {
            shop_complete: Some(false),
            shop: vec!["A".into()],
            ..Default::default()
        };
        current.strip.ids[0] = Some("A".into());
        current.strip.gold = Some(58);
        current.economy.gold = Some(58);
        let mut strip = current.strip.clone();
        strip.ids[2] = Some("B".into());
        strip.ids[4] = Some("B".into());
        assert!(reconcile_same_image(&mut current, &strip));
        assert_eq!(current.strip.ids, strip.ids);
        assert_eq!(current.shop, ["A", "B"]);
        assert_eq!(current.shop_complete, Some(false));
        current.shop_complete = Some(true);
        current.verified_shop.push("A".into());
        strip.ids[0] = Some("C".into());
        strip.ids[4] = None;
        strip.empty[4] = true;
        strip.gold = Some(56);
        assert!(!reconcile_same_image(&mut current, &strip));
        assert!(current.strip.ids[0].is_none() && !current.strip.empty[0]);
        assert!(current.strip.ids[4].is_none() && !current.strip.empty[4]);
        assert_eq!(current.shop, ["B"]);
        assert!(current.economy.gold.is_none() && current.strip.gold.is_none());
        assert!(current.verified_shop.is_empty());
        assert_eq!(current.shop_complete, Some(false));
    }

    #[test]
    fn repeatedly_overtaken_boards_expire_without_extending_their_budget() {
        let start = Instant::now();
        let mut pace = Schedule::default();
        for ms in [0, 115, 230, 649, 650, 780, 1300] {
            let now = start + Duration::from_millis(ms);
            assert_eq!(pace.overtaken(now), ms >= 650);
            assert_eq!(
                pace.full,
                Some(now + Duration::from_millis(if ms >= 650 { 400 } else { 115 }))
            );
        }
        pace.reset_layout();
        assert!(!pace.overtaken(start + Duration::from_secs(2)));
    }

    #[test]
    fn continuous_new_cards_cannot_starve_full_reads() {
        let start = Instant::now();
        let mut pace = Schedule {
            full: Some(start),
            ready: true,
            ..Schedule::default()
        };
        for ms in (0..=500).step_by(50) {
            let now = start + Duration::from_millis(ms);
            let mut strip = Strip::default();
            strip.ids[2] = Some(ms.to_string());
            pace.observe_probe(
                Probe {
                    strip,
                    supplement: None,
                },
                now,
            );
            assert_eq!(pace.needs_board(now), ms >= 400);
        }
    }

    #[test]
    fn burst_expires_and_holes_are_not_rerolls() {
        let t = Instant::now();
        let pace = Schedule {
            burst: Some(t + Duration::from_millis(1400)),
            ..Default::default()
        };
        assert_eq!(
            (pace.poll(t), pace.poll(t + Duration::from_secs(2))),
            (65, 165)
        );
        let mut a = Strip::default();
        a.ids[0] = Some("3".into());
        a.ids[2] = Some("3".into());
        let mut b = a.clone();
        b.ids[0] = None;
        assert!(removed_one(&a, &b));
        b.ids[2] = Some("4".into());
        assert!(!removed_one(&a, &b));
    }
}
