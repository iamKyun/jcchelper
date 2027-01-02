//! Read-only, non-activating coach. Only the mascot receives clicks on its own surface.
mod continuity;
mod release_drag;
use crate::reader::shop::{center, Strip};
use crate::viewport::Viewport;
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{sync_channel, RecvTimeoutError, SyncSender, TryRecvError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::Manager;
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    },
};

#[derive(Clone, Default, PartialEq, Debug)]
struct Target {
    name: String,
    id: String,
    price: u16,
    priority: bool,
    recruit: bool,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct Hint {
    x: i32,
    y: i32,
    label: String,
    key: bool,
    cue: Option<BoardCue>,
}
#[derive(Clone, PartialEq, Debug)]
enum BoardCue {
    Origin,
    Keep,
    Augment,
    Position,
    Equip(String),
    AfterBuy,
    Deploy,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct Brief {
    // Local explanation only. Never interpreted as a command, mark or cue.
    insight: String,
    phase: String,
    scene: String,
    why: String,
    compare: String,
    next: String,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct Plan {
    brief: Brief,
    hints: Vec<Hint>,
    board_mark: Option<crate::board_mark::BoardMark>,
    mark_request: Option<u64>,
    mark_line: String,
    suppress_markers: bool,
    title: String,
    heading: String,
    // A verified, short-lived decision can take the place of the roster heading.
    banner: String,
    pending_shop: bool,
    decision_token: Option<u64>,
    scout_token: Option<scout::Token>,
    progress: Option<mission::Progress>,
    cue: Option<mission::Cue>,
    season: u16,
    focus: Focus,
    tactics: tactics::Tactics,
    funds: crate::coach::economy::Funds,
    pair_reserve: Option<u16>,
    next_fill: Option<tactics::NextFill>,
    transfer: bool,
    watch: String,
    watch_ids: Vec<String>,
    round: String,
    step: String,
    ai: String,
    targets: Vec<Target>,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct View {
    hwnd: isize,
    pid: u32,
    viewport: Viewport,
    width: usize,
    height: usize,
    strip: Strip,
    combat: bool,
    frost: Option<Frost>,
    position: Option<glass::Position>,
    detailed: bool,
    zoom: glass::Zoom,
    plan: Plan,
}
impl View {
    fn same_surface(&self, other: &Self) -> bool {
        self.hwnd == other.hwnd
            && self.pid == other.pid
            && self.viewport == other.viewport
            && self.width == other.width
            && self.height == other.height
    }

    // Recognition, shop rails and all local marks use the cropped game area.
    // Convert its origin to screen pixels once, after checking the whole client.
    fn content_origin(&self, client: POINT, w: i32, h: i32) -> anyhow::Result<POINT> {
        let area = self.viewport;
        anyhow::ensure!(
            w >= 640
                && h >= 360
                && area.client == (w as usize, h as usize)
                && (self.width, self.height) == (area.width, area.height)
                && area.width >= 640
                && area.height >= 360
                && client.x.checked_add(w).is_some()
                && client.y.checked_add(h).is_some()
                && area
                    .x
                    .checked_add(area.width)
                    .is_some_and(|x| x <= area.client.0)
                && area
                    .y
                    .checked_add(area.height)
                    .is_some_and(|y| y <= area.client.1),
            "等待新尺寸"
        );
        Ok(POINT {
            x: client.x + area.x as i32,
            y: client.y + area.y as i32,
        })
    }

    fn panel_height(&self) -> f32 {
        if self.detailed {
            briefing::height(&self.plan, self.width as i32, self.height as i32, self.zoom)
        } else {
            glass::HEIGHT
        }
    }
    fn set_detailed(&mut self, detailed: bool) {
        if self.detailed != detailed {
            self.detailed = detailed;
            self.frost = None;
        }
    }
    fn set_position(&mut self, position: Option<glass::Position>) {
        if self.position != position {
            self.position = position;
            self.frost = None;
        }
    }
    // Return a transient position during a drag. Only a release commits it.
    fn interact(
        &mut self,
        action: control::Action,
        left: i32,
        top: i32,
    ) -> Option<glass::Position> {
        match action {
            control::Action::Toggle => self.set_detailed(!self.detailed),
            control::Action::Reset => self.set_position(None),
            control::Action::Drag { mascot, released } => {
                let position = glass::Position::from_handle(
                    self.width as i32,
                    self.height as i32,
                    mascot.x - left,
                    mascot.y - top,
                    self.zoom,
                );
                if !released {
                    return Some(position);
                }
                self.set_position(Some(position));
            }
        }
        None
    }
}
#[derive(Default)]
struct State {
    serial: u64,
    // Board and dispatch order which supplied the currently watched shop IDs.
    // Fast strips can inherit that list without extending the board's validity.
    target_source: Option<(u64, u64)>,
    publication: u64,
    focus_epoch: u64,
    view: View,
    board: Option<tactics::Board>,
    // A fast strip cannot renew full-board evidence for a conditional
    // explanation or for risking interest on a two-star search.
    full_read: bool,
    scout_seconds: u16,
    anchors: Vec<(String, i32, i32)>,
    until: Option<Instant>,
    pin_until: Option<Instant>,
    enabled: bool,
    fast: bool,
    roll: Option<rolling::Window>,
    shop_timing: Option<shop_timing::Pending>,
    roll_limit: Option<rolling::Limit>,
    cues: cues::Feedback,
    // The request and precise, validated Rig answer never come from a
    // translated heading. Native rendering still checks the present frame.
    approved: Option<markers::Approved>,
}
impl State {
    fn moved(&self, anchors: &[(String, i32, i32)]) -> bool {
        self.anchors.len() != anchors.len()
            || self
                .anchors
                .iter()
                .zip(anchors)
                .any(|((a, x, y), (b, u, v))| a != b || x.abs_diff(*u) > 24 || y.abs_diff(*v) > 24)
    }

    fn can_show(&self, view: &View) -> bool {
        self.enabled
            && self.view.same_surface(view)
            && self.until.is_some_and(|t| t > Instant::now())
    }

    fn invalidate(&mut self) {
        self.target_source = None;
        self.shop_timing = None;
        self.approved = None;
        self.cues.invalidate();
        self.until = None;
        self.pin_until = None;
        self.board = None;
        self.full_read = false;
        self.roll = None;
        self.roll_limit = None;
        self.anchors.clear();
        self.serial = self.serial.wrapping_add(1);
        self.view.plan = Plan::default();
        self.view.frost = None;
    }

    fn checked_insight<'a>(&self, plan: &Plan, raw: &'a Value, db: &Value) -> Option<&'a str> {
        use tactics::Pace;
        let text = raw["brief"]["insight"].as_str()?;
        let board = self.board.as_ref()?;
        if !self.full_read
            || self.view.combat
            || !self.can_show(&self.view)
            || board.choices
            || board.round.as_deref() != Some(&plan.round)
            || plan.round.is_empty()
            || plan.season == 0
            || db["set"] != plan.season
            || raw["manual"] != false
            || raw["rolling"] == true
            || ["shopHero", "missionId", "unlock", "mark", "deployCell"]
                .iter()
                .any(|key| !raw[*key].is_null())
            || plan.pending_shop
            || plan.transfer
            || plan.focus.offer.is_some()
            || plan.progress.is_some()
            || plan.cue.is_some()
            || plan.board_mark.is_some()
            || plan.tactics.change.is_some()
            || !crate::data::list(&raw["hud"]["gear"]).is_empty()
            || plan
                .hints
                .iter()
                .any(|h| h.cue.is_some() || matches!(h.label.as_str(), "上场" | "解锁"))
        {
            return None;
        }
        // Keep actionable headings (investment, level + bench preview) intact.
        // A roll needs the fully reconciled target and its native reservation.
        match plan.tactics.pace.as_ref()? {
            Pace::Bank { .. } | Pace::Plan { .. } if plan.ai.is_empty() && plan.step.is_empty() => {
            }
            Pace::Roll { .. } if !plan.banner.is_empty() => {}
            Pace::Level { remix: false, .. } if plan.banner.is_empty() => {}
            Pace::Hold | Pace::Save { .. } => {}
            Pace::Wait { .. } | Pace::Later { .. } if !raw["scoutHint"].is_null() => {}
            _ => return None,
        }
        // Reject oversize text instead of clipping the amount or condition.
        (!text.trim().is_empty()
            && text.chars().take(27).count() <= 26
            && text.chars().filter(|c| !c.is_ascii()).count() <= 18
            && !text.chars().any(char::is_control))
        .then(|| text.trim())
    }

    fn lost_surface(&mut self, serial: u64, publication: u64, view: &View) -> bool {
        // A fresh worker read can arrive while Windows checks the foreground.
        // Identical boards can reuse the serial, but never the publication.
        if self.serial == serial && self.publication == publication && self.view.same_surface(view)
        {
            self.focus_epoch = self.focus_epoch.wrapping_add(1);
            self.invalidate();
            return true;
        }
        false
    }
}
#[derive(Default)]
pub struct Hub {
    state: Arc<Mutex<State>>,
    wake: std::sync::OnceLock<SyncSender<()>>,
    painter: Arc<AtomicU32>,
}
fn short(v: &Value, limit: usize) -> String {
    v.as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}
impl Hub {
    pub fn launch(&self, dir: std::path::PathBuf, app: tauri::AppHandle) {
        let (tx, rx) = sync_channel(1);
        if self.wake.set(tx).is_err() {
            return;
        }
        let state = self.state.clone();
        let painter = self.painter.clone();
        std::thread::spawn(move || {
            crate::low_priority();
            let mut hud = Windows::with_icons(dir);
            unsafe {
                // Create the thread message queue before publishing its ID.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
                painter.store(
                    windows::Win32::System::Threading::GetCurrentThreadId(),
                    Ordering::Release,
                );
            }
            loop {
                let delay = if hud.button.pressed() {
                    8
                } else if hud.art.focused {
                    16
                } else if hud.visible() {
                    24
                } else {
                    900
                };
                if hud.visible() {
                    // The initial press must wake the thread before the cursor
                    // leaves a small grip. Do not spin on high-polling moves.
                    match rx.try_recv() {
                        Err(TryRecvError::Disconnected) => break,
                        Err(TryRecvError::Empty) => unsafe {
                            let _ = MsgWaitForMultipleObjectsEx(
                                None,
                                delay,
                                QS_MOUSEBUTTON | QS_SENDMESSAGE | QS_POSTMESSAGE,
                                MWMO_INPUTAVAILABLE,
                            );
                        },
                        Ok(()) => {}
                    }
                } else if let Err(RecvTimeoutError::Disconnected) =
                    rx.recv_timeout(Duration::from_millis(delay.into()))
                {
                    break;
                }
                let input = unsafe {
                    let messages = std::iter::from_fn(|| {
                        let mut m = MSG::default();
                        PeekMessageW(&mut m, None, 0, 0, PM_REMOVE)
                            .as_bool()
                            .then_some(m)
                    });
                    hud.button.drain(messages, |button, m| {
                        if m.message == WM_LBUTTONDOWN
                            && button.pressed()
                            && hud
                                .last
                                .as_ref()
                                .is_some_and(|(v, _, _)| Windows::screen_origin(v).is_ok())
                        {
                            button.begin_follow();
                        }
                        let _ = DispatchMessageW(m);
                    })
                };
                let mut cursor = POINT::default();
                let cursor = (hud.visible() && unsafe { GetCursorPos(&mut cursor) }.is_ok())
                    .then_some(cursor);
                let mut s = state.lock().unwrap();
                let serial = s.serial;
                let publication = s.publication;
                let now = Instant::now();
                let (detailed, position) = (s.view.detailed, s.view.position);
                let preview = hud.apply_input(&mut s, now, input, cursor, Windows::screen_origin);
                let (mut view, advice) = match s.caption(now) {
                    Some((v, live)) => (Some(v), live),
                    None => (None, false),
                };
                let track_shop = advice && s.shop_timing.is_some();
                drop(s);
                if let Some(v) = view.as_mut() {
                    scout::defer(&mut v.plan, hud.button.pressed(), hud.art.scout_token);
                    if v.detailed != detailed {
                        crate::post(&app, "coachDetailed", v.detailed);
                    }
                    if v.position != position {
                        crate::post(&app, "coachPosition", v.position);
                    }
                    if let Some(p) = preview {
                        v.position = Some(p);
                    }
                }
                let visible = hud.visible();
                let shown = view
                    .filter(|v| !v.plan.title.is_empty() || !v.plan.heading.is_empty())
                    .is_some_and(|v| {
                        let changed = hud.last.as_ref().is_none_or(|(old, _, _)| {
                            old.plan != v.plan
                                || old.strip.ids != v.strip.ids
                                || old.combat != v.combat
                        });
                        let mut report = advice && changed;
                        // The shop layer is ready before the field, portraits
                        // and pinned coach. A slow or failed later layer must
                        // not change this probe's first paint into a reuse.
                        let record_shop = |hud: &Windows| {
                            if !track_shop || !hud.shop.visible() {
                                return;
                            }
                            let shared = app.state::<crate::StateRef>();
                            let mut current = state.lock().unwrap();
                            if shared.live.load(std::sync::atomic::Ordering::SeqCst)
                                && unsafe { GetForegroundWindow() == HWND(v.hwnd as _) }
                            {
                                if let Some(receipt) =
                                    current.shop_receipt(serial, &v, hud.shop_paint, Instant::now())
                                {
                                    shared.log.event(serial, "shopPaint", receipt);
                                }
                            }
                        };
                        let ok = match hud.present_with_shop(&v, cursor, record_shop) {
                            Ok(true) => {
                                // The next publication already signalled a repaint.
                                // A new shop on this same surface should not tear
                                // down the button, abort a drag or log stale marks.
                                let mut current = state.lock().unwrap();
                                report &= current.serial == serial && current.view.plan == v.plan;
                                let ok = if advice {
                                    current.can_show(&v)
                                } else {
                                    current.pin_live(Instant::now())
                                        && current.view.same_surface(&v)
                                };
                                if !ok || !advice || hud.anchor.is_none() {
                                    current.cues.stop_action();
                                }
                                if let Some(cue) = current.take_cue(
                                    serial,
                                    &v,
                                    ok && report && hud.anchor.is_some(),
                                    Instant::now(),
                                ) {
                                    // Queue while the checked decision is still current.
                                    // An immediate pause or replacement can then cancel it.
                                    let shared = app.state::<crate::StateRef>();
                                    if shared.live.load(std::sync::atomic::Ordering::SeqCst)
                                        && unsafe { GetForegroundWindow() == HWND(v.hwnd as _) }
                                    {
                                        crate::sound::play(cue);
                                    }
                                }
                                if ok {
                                    true
                                } else {
                                    report = false;
                                    let waiting = current.fallback(&v, preview);
                                    drop(current);
                                    hud.recover_pin(waiting, cursor)
                                }
                            }
                            Ok(false) => {
                                if state.lock().unwrap().lost_surface(serial, publication, &v) {
                                    // The overlay sees focus changes much sooner than a
                                    // slow full-board read. Wake it even if focus is back.
                                    let shared = app.state::<crate::StateRef>();
                                    if shared.live.load(std::sync::atomic::Ordering::SeqCst) {
                                        crate::post(&app, "suspended", "");
                                        let _ = shared.tx.send(crate::worker::Task::RefreshOverlay);
                                    }
                                }
                                false
                            }
                            Err(_) => {
                                // Leave the actual decision available for the next redraw.
                                report = false;
                                let mut current = state.lock().unwrap();
                                current.cues.stop_action();
                                let waiting = current.fallback(&v, preview);
                                drop(current);
                                hud.recover_pin(waiting, cursor)
                            }
                        };
                        if ok && report {
                            let shared = app.state::<crate::StateRef>();
                            if shared.log.enabled()
                                && shared.live.load(std::sync::atomic::Ordering::SeqCst)
                                && unsafe { GetForegroundWindow() == HWND(v.hwnd as _) }
                            {
                                shared.log.hud(
                                    crate::diagnostics::BoardKey {
                                        serial,
                                        publication,
                                    },
                                    display_log(&v),
                                );
                            }
                            if hud.anchor.is_some()
                                && shared.live.load(std::sync::atomic::Ordering::SeqCst)
                                && unsafe { GetForegroundWindow() == HWND(v.hwnd as _) }
                            {
                                if hud.mark_visible(&v) {
                                    if let Some(receipt) = markers::receipt(&v, serial) {
                                        crate::post(&app, "markShown", receipt);
                                    }
                                }
                                if let Some(receipt) = decision_receipt(&v, serial) {
                                    crate::post(&app, "decisionShown", receipt);
                                }
                                if let Some(receipt) =
                                    scout::receipt(&v, hud.art.scout_token, serial)
                                {
                                    crate::post(&app, "scoutShown", receipt);
                                }
                            }
                        }
                        ok
                    });
                if !shown {
                    if visible {
                        state.lock().unwrap().cues.stop_action();
                        app.state::<crate::StateRef>().log.hud(
                            crate::diagnostics::BoardKey {
                                serial,
                                publication,
                            },
                            serde_json::json!({"shown":false}),
                        );
                    }
                    hud.hide();
                } else if let Some(pt) = cursor.filter(|_| {
                    hud.art.focused && !hud.button.pressed() && !hud.art.spots.is_empty()
                }) {
                    let state = app.state::<crate::StateRef>();
                    if hud.hover_at(pt, &state.lib.read().unwrap()).is_err() {
                        hud.clear_tip();
                    }
                } else {
                    hud.clear_tip();
                }
            }
            painter.store(0, Ordering::Release);
        });
    }
    fn signal(&self) {
        if self.wake.get().is_some_and(|tx| tx.try_send(()).is_ok()) {
            let id = self.painter.load(Ordering::Acquire);
            if id != 0 {
                // Wake only our own overlay thread. Coalesce repeated reads.
                let _ = unsafe {
                    PostThreadMessageW(id, WM_NULL, Default::default(), Default::default())
                };
            }
        }
    }
    // Return true only on a hidden -> enabled transition. Require fresh targets
    // even if the next shop has the same IDs as the one before hiding.
    pub fn configure(&self, v: &Value) -> bool {
        let mut s = self.state.lock().unwrap();
        let enabled = v["enabled"] == true;
        let resumed = enabled && !s.enabled;
        if enabled != s.enabled {
            s.invalidate();
        }
        s.enabled = enabled;
        s.cues.configure(
            enabled && v["cueSounds"] == true,
            enabled && v["speakTips"] == true,
        );
        if let Some(detailed) = v["detailed"].as_bool() {
            s.view.set_detailed(detailed);
        }
        if let Some(size) = v["windowScale"].as_u64() {
            let zoom = glass::Zoom::percent(size);
            if s.view.zoom != zoom {
                s.view.zoom = zoom;
                s.view.frost = None;
            }
        }
        if let Some(value) = v
            .get("position")
            .and_then(|p| serde_json::from_value(p.clone()).ok())
        {
            s.view.set_position(value);
        }
        s.fast = v["fast"] != false;
        if !s.fast {
            s.shop_timing = None;
            if s.roll.is_some() {
                s.cues.invalidate();
                s.forget_roll();
                s.view.plan.clear_actions();
            }
        }
        self.signal();
        resumed
    }
    pub fn sample(&self, pixels: &crate::capture::Pixels) -> Option<Frost> {
        let s = self.state.lock().unwrap();
        let position = s.enabled.then_some(s.view.position)?;
        let height = s.view.panel_height();
        let zoom = s.view.zoom;
        drop(s);
        Some(Frost::sample(pixels, position, height, zoom))
    }
    pub fn fast(&self) -> bool {
        let s = self.state.lock().unwrap();
        s.enabled && s.fast
    }
    pub fn focus_epoch(&self) -> u64 {
        self.state.lock().unwrap().focus_epoch
    }
    pub fn reset(&self) {
        self.state.lock().unwrap().invalidate();
        self.signal();
    }
    // The full read has been overtaken by a newer shop on our own board.
    // Keep only identities to watch. No strip can recreate the old budget.
    pub fn await_board(&self, frame: &crate::reader::Frame) {
        let mut s = self.state.lock().unwrap();
        if !frame.matched
            || frame.replay
            || frame.scout
            || frame.finished
            || frame.combat
            || frame.draft
            || !frame.choices.is_empty()
            || frame.lineup_page.is_some()
            || frame.season_mismatch.is_some()
            || s.board.as_ref().is_some_and(|old| old.restarted(frame))
        {
            s.invalidate();
            self.signal();
            return;
        }
        let board = tactics::Board::read(frame);
        if s.board.as_ref() == Some(&board) && !s.moved(&tactics::anchors(frame)) {
            return;
        }
        s.serial = s.serial.wrapping_add(1);
        s.cues.invalidate();
        // A newer shop beat this board to publication. Changed holdings may
        // already include a merge, so even a watch badge could be obsolete.
        s.retire_lost_pairs(&board);
        if s.view.plan.pending_shop
            || s.board
                .as_ref()
                .is_some_and(|old| old.field != board.field || old.bench != board.bench)
        {
            s.forget_roll();
        }
        s.board = None;
        s.full_read = false;
        s.anchors.clear();
        s.roll = None;
        let plan = &mut s.view.plan;
        plan.clear_actions();
        plan.progress = None;
        for t in &mut plan.targets {
            t.recruit = false;
        }
        self.signal();
    }
    // The WebView can be throttled under a fullscreen game. Until its first
    // plan arrives, the native strip can show facts from a valid board alone.
    #[cfg(any(test, feature = "smoke"))]
    pub fn prime(&self, serial: u64, frame: &crate::reader::Frame, frost: Option<Frost>) -> u64 {
        let mut s = self.state.lock().unwrap();
        self.prime_locked(&mut s, serial, frame, frost)
    }
    fn prime_locked(
        &self,
        s: &mut State,
        serial: u64,
        frame: &crate::reader::Frame,
        frost: Option<Frost>,
    ) -> u64 {
        if !frame.matched
            || frame.replay
            || frame.scout
            || frame.finished
            || frame.lineup_page.is_some()
            || frame.season_mismatch.is_some()
        {
            if s.serial == serial {
                s.approved = None;
                s.cues.invalidate();
                s.full_read = false;
            }
            if s.serial == serial
                && (s.view.plan.next_fill.is_some()
                    || s.view.plan.board_mark.is_some()
                    || s.roll.is_some()
                    || !s.view.plan.brief.insight.is_empty()
                    || s.view.plan.pair_reserve.is_some())
            {
                s.serial = s.serial.wrapping_add(1);
                s.roll = None;
                s.view.plan = Plan::default();
                s.anchors.clear();
                s.board = None;
                self.signal();
                return s.serial;
            }
            return serial;
        }
        if !s.enabled || s.serial != serial {
            return serial;
        }
        s.confirm_board();
        let frost = frost.filter(|sample| {
            sample.position == s.view.position
                && sample.zoom == s.view.zoom
                && sample.height == s.view.panel_height()
        });
        if s.view.frost != frost {
            s.view.frost = frost;
            self.signal();
        }
        // A changed board can have the exact same shop. Invalidate old
        // arrows before the WebView has even had time to plan the new frame.
        let board = tactics::Board::read(frame);
        s.full_read = !board.choices
            && !frame.economy.level_held
            && matches!(frame.economy.timer, Some(5..=90))
            && matches!(frame.economy.hp, Some(1..=100))
            && matches!(frame.economy.level, Some(1..=10))
            && frame.strip == s.view.strip
            && frame.strip.fully_read()
            && matches!(frame.strip.gold, Some(0..=999))
            && frame.strip.gold == frame.economy.gold;
        s.scout_seconds = scout::seconds(frame, s.full_read);
        if s.view
            .plan
            .scout_token
            .is_some_and(|t| s.scout_seconds < t.required())
        {
            s.view.plan.scout_token = None;
            s.view.plan.brief.insight.clear();
            s.view.plan.brief.compare.clear();
            self.signal();
        }
        if s.board.as_ref().is_some_and(|old| *old != board)
            || !s.full_read
                && (!s.view.plan.brief.insight.is_empty() || s.view.plan.pair_reserve.is_some())
        {
            s.serial = s.serial.wrapping_add(1);
            s.retire_lost_pairs(&board);
            s.forget_roll();
            s.view.plan.clear_board();
            self.signal();
        }
        // Current blood bar anchors stay local. Ignore sub-cell jitter,
        // but expire a pending pointer when either end changes location.
        let anchors = tactics::anchors(frame);
        if s.moved(&anchors) {
            if s.board.as_ref() == Some(&board) {
                s.serial = s.serial.wrapping_add(1);
                if s.view.plan.next_fill.is_some()
                    || s.roll.is_some()
                    || !s.view.plan.brief.insight.is_empty()
                    || s.view.plan.pair_reserve.is_some()
                {
                    s.forget_roll();
                    s.view.plan.clear_actions();
                } else {
                    s.view.plan.hints.clear();
                    s.view.plan.board_mark = None;
                    s.view.plan.mark_request = None;
                    s.view.plan.mark_line.clear();
                }
                self.signal();
            }
            s.anchors = anchors;
        }
        let serial = s.serial;
        s.cues.prime(serial, &board);
        s.board = Some(board);
        if !s.view.plan.title.is_empty() || frame.draft {
            return s.serial;
        }
        let plan = &mut s.view.plan;
        let stage =
            frame
                .round
                .as_deref()
                .unwrap_or(if frame.combat { "战斗" } else { "备战" });
        plan.heading = stage.to_owned();
        let e = &frame.economy;
        plan.step = if !frame.choices.is_empty() {
            "正在核对强化选项".into()
        } else if let (Some(level), Some([have, next])) =
            (e.level, e.xp.filter(|[a, b]| a < b && *b <= 200))
        {
            format!("{level} 级 · 升级还差 {} 经验", next - have)
        } else if let (Some(level), Some(gold)) = (e.level, e.gold) {
            format!("{level} 级 · {gold} 金")
        } else {
            "正在核对棋盘".into()
        };
        self.signal();
        s.serial
    }
    #[cfg(any(test, feature = "smoke"))]
    fn targets(&self, v: &Value) {
        self.apply_targets(v, &Value::Null);
    }
    // Tests also exercise the final native checks without an HTTP exchange.
    #[cfg(any(test, feature = "smoke"))]
    fn apply_targets(&self, v: &Value, db: &Value) {
        self.paint_targets(v, db, false);
    }
    pub fn receive_targets(&self, v: &Value, db: &Value) {
        self.paint_targets(v, db, true);
    }
    fn paint_targets(&self, v: &Value, db: &Value, from_client: bool) {
        let mut s = self.state.lock().unwrap();
        let Some(serial) = v["serial"].as_u64() else {
            return;
        };
        let order = v["targetOrder"].as_u64().unwrap_or_default();
        let inherited = s.target_source.filter(|(source, _)| *source == serial);
        if order > 0 && inherited.is_some_and(|(_, seen)| seen >= order) {
            return;
        }
        if serial != s.serial {
            // While the native strip is ahead, a newly locked conditional
            // lineup can cancel its own inherited targets. A stale message
            // must never supply new text, actions, or clear a newer plan.
            if v["waitingForHex"] == true
                && !s.full_read
                && order > 0
                && inherited.is_some_and(|(_, seen)| seen > 0)
                && !s.view.plan.round.is_empty()
                && v["round"] == s.view.plan.round
                && s.board
                    .as_ref()
                    .is_some_and(|b| b.round.as_ref() == Some(&s.view.plan.round))
            {
                s.roll = None;
                s.cues.invalidate();
                s.target_source = None;
                s.view.plan = Plan {
                    heading: "核对阵容中".into(),
                    suppress_markers: true,
                    ..Plan::default()
                };
                self.signal();
            }
            return;
        }
        s.target_source = Some((serial, order));
        let icon = |key: &str| {
            v[key]
                .as_str()
                .filter(|id| crate::data::valid_id(id))
                .unwrap_or_default()
                .to_owned()
        };
        let brief = &v["brief"];
        let approved = s.approved.as_ref().filter(|a| a.matches(s.serial, v, db));
        let show = v["fieldMarks"] != false;
        let allow_mark = show && (!from_client || approved.is_some());
        let mut plan = Plan {
            brief: Brief {
                insight: String::new(),
                phase: short(&brief["phase"], 14),
                scene: short(&brief["scene"], 45),
                why: short(&brief["why"], 130),
                compare: short(&brief["compare"], 70),
                next: short(&brief["next"], 96),
            },
            progress: None,
            cue: None,
            season: v["season"]
                .as_u64()
                .filter(|n| (1..=999).contains(n))
                .unwrap_or_default() as u16,
            tactics: tactics::Tactics::default(),
            funds: crate::coach::economy::Funds::from_message(db, v),
            pair_reserve: None,
            next_fill: None,
            focus: Focus {
                portrait: icon("portrait"),
                trait_icon: icon("traitIcon"),
                offer: None,
            },
            title: short(&v["title"], 26),
            heading: short(&v["heading"], 32),
            banner: String::new(),
            pending_shop: false,
            decision_token: v["decisionToken"].as_u64().filter(|t| *t > 0),
            scout_token: None,
            transfer: v["transfer"] == true,
            watch: short(&v["watch"], 32),
            watch_ids: Vec::new(),
            round: short(&v["round"], 8),
            step: short(&v["step"], 38),
            ai: short(&v["ai"], 38),
            board_mark: None,
            suppress_markers: !show,
            mark_request: None,
            mark_line: String::new(),
            hints: crate::data::list(&v["hints"])
                .iter()
                .take(if show { 19 } else { 0 })
                .filter_map(|m| {
                    let label = short(&m["label"], 6);
                    let x = m["x"].as_u64()?;
                    let y = m["y"].as_u64()?;
                    if label.is_empty() || !(215..=795).contains(&x) || !(335..=763).contains(&y) {
                        return None;
                    }
                    Some(Hint {
                        x: x as i32,
                        y: y as i32,
                        label,
                        key: m["key"] == true,
                        cue: None,
                    })
                })
                .collect(),
            targets: crate::data::list(&v["targets"])
                .iter()
                .take(32)
                .filter_map(|t| {
                    let id = short(&t["id"], 18);
                    let price = t["price"].as_u64()?;
                    (crate::data::valid_id(&id) && (1..=99).contains(&price)).then(|| Target {
                        name: short(&t["name"], 12),
                        id,
                        price: price as u16,
                        priority: t["priority"] == true,
                        recruit: t["recruit"] == true,
                    })
                })
                .collect(),
        };
        if !s.view.combat {
            if db["set"] == plan.season
                && plan.season != 0
                && !crate::data::list(&db["heroes"]).is_empty()
            {
                for t in &mut plan.targets {
                    if let Some(hero) = crate::synergy::hero(db, &t.id)
                        .filter(|h| h["price"] == t.price && h["name"].is_string())
                    {
                        // Names may be abbreviated in the main window. The shop
                        // always uses the same name that is printed on the card.
                        t.name = short(&hero["name"], 12);
                    } else {
                        t.recruit = false;
                    }
                }
            }
            if let Some(board) = s.board.as_ref().filter(|b| b.bench.len() >= 9) {
                for t in &mut plan.targets {
                    t.recruit &= board.can_buy(&t.id);
                }
            }
            for id in crate::data::list(&v["watchIds"])
                .iter()
                .take(3)
                .filter_map(Value::as_str)
            {
                if plan.targets.iter().any(|t| t.id == id)
                    && !plan.watch_ids.iter().any(|prior| prior == id)
                {
                    plan.watch_ids.push(id.to_owned());
                }
            }
            if v["rolling"] != true && v["hud"].is_object() {
                if let Some(checked) = s.board.as_ref().and_then(|board| {
                    plan.next_fill = board.next_fill(&plan, &v["nextFill"], db);
                    if s.full_read && s.can_show(&s.view) {
                        plan.pair_reserve = board.checked_pair(v, &plan, &s.view.strip, db);
                    }
                    tactics::Tactics::checked(&v["hud"], board, &s.view.strip, &plan, db)
                }) {
                    plan.tactics = checked;
                } else if v["shopHero"].is_null() {
                    plan.clear_actions();
                }
            }
            if v["rolling"] == true {
                plan.clear_actions();
            } else if let Some(id) = v["shopHero"].as_str() {
                // An offer can only refer to a card still on this exact strip.
                plan.step.clear();
                plan.ai.clear();
                plan.show_offer(Some(id), &s.view.strip);
                if !plan.focus.offer.as_ref().is_some_and(|o| o.buy) {
                    plan.brief = Brief::default();
                }
            }
            if v["rolling"] != true {
                if let Some(board) = &s.board {
                    mission::apply(db, board, &s.view.strip, &mut plan, v);
                } else if !v["unlock"].is_null() {
                    plan.clear_actions();
                }
            }
        }
        // Match a single approved shop intention against the live strip.
        // Model output carries no pixel coordinates or card indices.
        if let Some(crate::board_mark::BoardMark::Shop { id }) =
            crate::board_mark::BoardMark::checked(&v["mark"]).filter(|_| allow_mark)
        {
            if let Some(board) = s.board.as_ref().filter(|b| {
                !b.choices
                    && b.round.as_deref() == Some(&plan.round)
                    && !s.view.combat
                    && v["rolling"] != true
                    && b.can_buy(&id)
                    && !plan.round.is_empty()
                    && plan.focus.portrait == id
                    && plan.focus.offer.as_ref().is_some_and(|o| o.buy)
                    && plan.targets.iter().any(|t| {
                        t.id == id
                            && t.recruit
                            && crate::synergy::hero(db, &id).is_some_and(|h| {
                                h["price"] == t.price
                                    && h["name"].as_str().is_some_and(|name| {
                                        v["ai"] == format!("拿下{name} · {} 金", t.price)
                                    })
                            })
                    })
                    && db["set"] == plan.season
            }) {
                plan.hints.clear();
                plan.tactics = Default::default();
                if let Some(mission::Cue::Draw { after: Some(off) }) = &plan.cue {
                    if let Some(hint) = board.after_buy(&s.anchors, off) {
                        plan.hints.push(hint);
                    }
                }
                plan.board_mark = Some(crate::board_mark::BoardMark::Shop { id });
            }
        }
        if allow_mark
            && !s.view.combat
            && !plan.ai.is_empty()
            && v["rolling"] != true
            && v["shopHero"].as_str().is_none()
        {
            if let Some(board) = &s.board {
                board.annotate(
                    &mut plan,
                    &s.anchors,
                    &v["mark"],
                    short(&v["markName"], 12),
                    db,
                    approved.is_some(),
                );
            }
        }
        if !s.view.combat
            && v["fieldMarks"] != false
            && v["rolling"] != true
            && (!v["mark"].is_object() || plan.board_mark.is_some())
            && v["shopHero"].as_str().is_none()
        {
            if let Some(board) = &s.board {
                board.mark_landing(&mut plan, &s.anchors, &v["deployCell"], db);
            }
        }
        if plan.board_mark.is_some() {
            plan.mark_request = approved.map(|a| a.request);
            if plan.mark_request.is_some() {
                plan.mark_line =
                    markers::instruction(&plan, s.board.as_ref(), db).unwrap_or_default();
            }
        }
        s.reconcile_roll(&mut plan, v, db);
        if let Some(tactics::Pace::Level {
            now: true,
            level,
            fill,
            ..
        }) = &plan.tactics.pace
        {
            if let Some((cost, left)) = plan
                .next_fill
                .as_ref()
                .filter(|n| n.id == *fill && n.level == *level)
                .and_then(|n| n.cost)
                .and_then(|cost| {
                    s.view
                        .strip
                        .gold?
                        .checked_sub(cost)
                        .map(|left| (cost, left))
                })
            {
                plan.banner = format!("花 {cost} 金升 {level} · 留 {left} 金");
            }
        }
        if v["rolling"] == true && s.roll.is_none() && !s.view.combat {
            plan.show_offer(None, &s.view.strip);
        }
        if let Some(text) = s.checked_insight(&plan, v, db) {
            let hint = &v["scoutHint"];
            if hint.is_null() {
                plan.brief.insight = text.to_owned();
            } else if let Some(token) = scout::checked(&s, &plan, hint, db, text) {
                // The result never opens another question or consumes budget.
                plan.scout_token = Some(token);
                plan.brief.insight = text.to_owned();
                plan.brief.compare = short(&hint["detail"], 70);
            }
        }
        s.view.plan = plan;
        s.prepare_cue(v, db);
        self.signal();
    }
    #[cfg(any(test, feature = "smoke"))]
    pub fn publish(
        &self,
        game: (isize, u32),
        size: impl Into<Viewport>,
        strip: Strip,
        combat: bool,
        ttl: u64,
    ) -> u64 {
        self.publish_current(self.focus_epoch(), game, size.into(), strip, combat, ttl)
            .expect("test publication has a stable foreground")
    }
    pub fn publish_current(
        &self,
        focus: u64,
        game: (isize, u32),
        viewport: Viewport,
        strip: Strip,
        combat: bool,
        ttl: u64,
    ) -> Option<u64> {
        let mut s = self.state.lock().unwrap();
        if s.focus_epoch != focus {
            return None;
        }
        Self::publish_locked(&mut s, game, viewport, strip, combat, ttl);
        self.signal();
        Some(s.serial)
    }
    // Never wake the painter with new slots and the previous holdings. A
    // merge may already have completed while another copy remains in store.
    #[allow(clippy::too_many_arguments)]
    pub fn publish_board(
        &self,
        focus: u64,
        game: (isize, u32),
        viewport: Viewport,
        frame: &crate::reader::Frame,
        frost: Option<Frost>,
        ttl: u64,
        log: Option<&crate::diagnostics::Log>,
    ) -> Option<crate::diagnostics::BoardKey> {
        let mut s = self.state.lock().unwrap();
        if s.focus_epoch != focus {
            return None;
        }
        // Clear the previous game's targets before this shop can reuse them.
        // Keep the window's layout and position on the same game client.
        if s.board.as_ref().is_some_and(|old| old.restarted(frame)) {
            s.invalidate();
        }
        Self::publish_locked(
            &mut s,
            game,
            viewport,
            frame.strip.clone(),
            frame.combat,
            ttl,
        );
        let serial = s.serial;
        let serial = self.prime_locked(&mut s, serial, frame, frost);
        let key = crate::diagnostics::BoardKey {
            serial,
            publication: s.publication,
        };
        if let Some(log) = log {
            log.prepare(key);
        }
        self.signal();
        Some(key)
    }
    fn publish_locked(
        s: &mut State,
        game: (isize, u32),
        viewport: Viewport,
        strip: Strip,
        combat: bool,
        ttl: u64,
    ) {
        s.publication = s.publication.wrapping_add(1);
        // A fresh strip cannot validate a board after a gap in capture. Retire
        // the entire decision before waking the painter, even for the same shop.
        let now = Instant::now();
        let expired = s.until.is_some_and(|t| t <= now);
        if (s.view.hwnd, s.view.pid) != game || s.view.viewport != viewport || expired {
            let pin = s.same_pin(game, viewport, now);
            s.invalidate();
            s.pin_until = pin;
        } else if s.view.strip != strip || s.view.combat != combat {
            s.cues.invalidate();
            s.full_read = false;
            s.serial = s.serial.wrapping_add(1);
            if s.view.combat != combat {
                s.forget_roll();
            } else {
                s.observe_strip(&strip);
            }
            // Keep the objective and names. Re-evaluate the new shop from scratch.
            // In particular, a sale or buy from the last frame is no longer safe.
            let plan = &mut s.view.plan;
            if plan.cue.is_some() && plan.progress.is_none() {
                plan.heading = "核对阵容中".into();
            }
            plan.clear_actions();
            if let Some(m) = plan.progress.as_mut() {
                if !m.refresh(&strip) {
                    plan.heading = format!("{} · 核对任务中", m.name);
                    plan.progress = None;
                }
            }
            if s.view.combat != combat {
                s.view.plan.progress = None;
                s.view.plan.watch.clear();
                s.view.plan.watch_ids.clear();
            } else if !combat && (!s.view.plan.heading.is_empty() || s.roll.is_some()) {
                // Fast scans only read the current slots. Do not revive a previous action.
                s.refresh_offer(&strip);
            }
        }
        let v = &mut s.view;
        v.hwnd = game.0;
        v.pid = game.1;
        v.viewport = viewport;
        v.width = viewport.width;
        v.height = viewport.height;
        v.strip = strip;
        v.combat = combat;
        s.until = s
            .enabled
            .then(|| Instant::now() + Duration::from_millis(ttl));
    }
}

#[cfg(any(feature = "smoke", test))]
pub(crate) fn tactics_preview(
    dir: &std::path::Path,
    file: &std::path::Path,
    board: &image::RgbaImage,
    comparison: &std::path::Path,
) -> anyhow::Result<usize> {
    use serde_json::json;
    let mut hud = Windows::with_icons(dir.to_owned());
    let db = crate::data::load(dir.parent().unwrap())
        .ok_or_else(|| anyhow::anyhow!("浮层测试缺少赛季资料"))?;
    let scale = glass::scale(2560, 22);
    let px = |value: f32| (value * scale).round() as u32;
    let (width, short) = (px(glass::WIDTH), px(glass::HEIGHT));
    let mut out =
        image::RgbaImage::from_pixel(width, 4 * short + 42, image::Rgba([25, 25, 26, 255]));
    let mut v = View::default();
    v.plan.heading = "已锁定 · 五杀摇滚".into();
    v.width = 2560;
    v.height = 1440;
    v.strip.pc = true;
    v.plan.season = 19;
    let samples = [
        json!({"change":{"off":"1554","add":"4569","slot":3},"gear":[{"item":"2010","to":"4558","mode":"give"},{"item":"2028","to":"4569","mode":"after"}],"pace":{"kind":"roll","id":"4558","max":4,"keep":54,"star":2}}),
        json!({"gear":[{"item":"2010","to":"4558","mode":"loan"},{"item":"2028","to":"4569","mode":"save"}],"pace":{"kind":"level","level":8,"at":74,"now":false,"fill":"","seek":"4558","when":8}}),
        json!({"pace":{"kind":"level","level":8,"at":74,"now":true,"fill":"4569","seek":"4558","when":8}}),
    ];
    let mut drawn = 0;
    for (i, raw) in samples.iter().enumerate() {
        v.plan.tactics = serde_json::from_value(raw.clone())?;
        hud.at(
            &v,
            POINT {
                x: -30000,
                y: -30000,
            },
            2560,
            1440,
        )?;
        let a = hud.anchor.unwrap();
        let frame = hud.top.pixels.as_ref().unwrap().clone();
        let expected: &[&str] = match i {
            0 => &["1554", "4569", "4558", "4569", "4558"],
            1 => &["4558", "4569", "4558"],
            _ => &["4569", "4558"],
        };
        anyhow::ensure!(hud.art.spots.len() == expected.len(), "动作头像数量不符");
        for (j, id) in expected.iter().enumerate() {
            let spot = &hud.art.spots[j];
            anyhow::ensure!(spot.id == *id, "动作头像顺序不符");
            hud.hover_at(
                POINT {
                    x: a.x + spot.x,
                    y: a.y + spot.y,
                },
                &db,
            )?;
            anyhow::ensure!(hud.hovered == Some(j), "悬停未命中");
            if i == 0 && j == 1 {
                let mut rect = RECT::default();
                unsafe { GetWindowRect(hud.tip.hwnd, &mut rect)? };
                let flags = unsafe { GetWindowLongW(hud.tip.hwnd, GWL_EXSTYLE) } as u32;
                let pass = (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED).0;
                anyhow::ensure!(flags & pass == pass, "名称提示拦截输入");
                image::imageops::overlay(
                    &mut out,
                    hud.tip.pixels.as_ref().unwrap(),
                    (rect.left - a.x) as i64,
                    (rect.top - a.y) as i64,
                );
            }
        }
        hud.hover_at(a.mascot(), &db)?;
        anyhow::ensure!(
            hud.hovered.is_none() && !unsafe { IsWindowVisible(hud.tip.hwnd) }.as_bool(),
            "悬停未撤回"
        );
        // Check both rows of the rendered frame, including the action text.
        let lit = |y: u32| {
            frame
                .enumerate_pixels()
                .filter(|(x, row, p)| {
                    (px(80.)..px(434.)).contains(x)
                        && row.abs_diff(y) < 11
                        && p[3] > 200
                        && p[1] > 160
                })
                .count()
        };
        if lit(px(37.)) > 80 && lit(px(83.)) > 80 {
            drawn += 1;
        }
        image::imageops::overlay(
            &mut out,
            &frame,
            0,
            i as i64 * short as i64 + if i > 0 { 42 } else { 0 },
        );
    }
    let origin = POINT {
        x: -30000,
        y: -30000,
    };
    let first_hwnd = hud.top.hwnd;
    v.plan.tactics = serde_json::from_value(samples[0].clone())?;
    v.detailed = true;
    v.plan.round = "4-2".into();
    let carry = crate::data::list(&db["heroes"])
        .iter()
        .find(|h| h["id"] == "4558")
        .and_then(|h| h["name"].as_str())
        .unwrap_or("主力");
    v.plan.step = format!("最多 D 4 次找{carry}，剩 54 金或两星停");
    v.plan.brief = Brief {
        insight: String::new(),
        phase: "AI 已复核".into(),
        scene: "8 级 · 48 血 · 62 金 · 2 连败".into(),
        why: format!("上轮掉了 12 血，{carry}差一张两星。先补约里克稳住前排，再找最后一张。"),
        compare: "升 9 还差 28 金。现在小 D 四次，仍能留足买主力的钱和满额利息。".into(),
        next: format!("如果刷到{carry}，就停手买下。没来就守住 54 金，下轮看掉血再决定。"),
    };
    let tall = px(v.panel_height());
    let mut sheet =
        image::RgbaImage::from_pixel(width, 5 * short + tall + 42, image::Rgba([25, 25, 26, 255]));
    image::imageops::overlay(&mut sheet, &out, 0, 0);
    out = sheet;
    let mascot = hud.anchor.map(Anchor::mascot);
    {
        let mut sample = v.clone();
        sample.position = Some(glass::Position::from_handle(
            2560,
            1440,
            840,
            434,
            sample.zoom,
        ));
        sample.frost = Some(Frost::sample(
            &crate::capture::Pixels {
                data: board.as_raw(),
                width: board.width() as usize,
                height: board.height() as usize,
                stride: board.width() as usize * 4,
                bgra: false,
            },
            sample.position,
            sample.panel_height(),
            sample.zoom,
        ));
        hud.at(&sample, origin, 2560, 1440)?;
        let a = hud.anchor.unwrap();
        let pad = 16;
        let w = width + 2 * pad;
        let h = tall + 2 * pad;
        let scene = image::imageops::crop_imm(
            board,
            (a.x - origin.x) as u32 - pad,
            (a.y - origin.y) as u32 - pad,
            w,
            h,
        );
        let mut pair = image::RgbaImage::new(2 * w, h);
        for (i, pt) in [None, Some(a.mascot())].into_iter().enumerate() {
            hud.at_pointer(&sample, origin, 2560, 1440, pt)?;
            anyhow::ensure!(hud.art.focused == pt.is_some(), "详细浮层悬停状态错误");
            let left = i as i64 * w as i64;
            image::imageops::overlay(&mut pair, &*scene, left, 0);
            image::imageops::overlay(
                &mut pair,
                hud.top.pixels.as_ref().unwrap(),
                left + pad as i64,
                pad as i64,
            );
        }
        pair.save(comparison)?;
    }
    hud.at_pointer(&v, origin, 2560, 1440, mascot)?;
    let detailed = hud.top.pixels.as_ref().unwrap();
    anyhow::ensure!(
        detailed.dimensions() == (width, tall)
            && hud.top.hwnd == first_hwnd
            && hud.art.spots.len() == 5
            && hud.art.spots[4].id == "4558"
            && (hud.art.spots[4].y - px(83.) as i32).abs() < 2
            && detailed
                .enumerate_pixels()
                .any(|(x, y, color)| x > 100 && y > px(250.) && color[1] > 175),
        "详细模式应保留换人、装备、D 牌目标与停手线，并显示本轮判断"
    );
    image::imageops::overlay(&mut out, detailed, 0, (3 * short + 42) as i64);
    v.detailed = false;
    v.plan.brief = Brief::default();
    v.plan.tactics = Default::default();
    v.plan.heading = "海之歌过渡".into();
    v.plan.step = "存钱升 7，先不 D".into();
    v.plan.watch_ids = vec!["2551".into(), "1562".into(), "1550".into()];
    hud.at(&v, origin, 2560, 1440)?;
    let waiting = hud.top.pixels.as_ref().unwrap();
    anyhow::ensure!(
        waiting.dimensions() == (width, short)
            && hud.top.hwnd == first_hwnd
            && hud
                .art
                .spots
                .iter()
                .map(|s| &s.id)
                .eq(v.plan.watch_ids.iter()),
        "关注牌与行动牌混淆"
    );
    image::imageops::overlay(&mut out, waiting, 0, (3 * short + 42 + tall) as i64);
    v.plan.watch_ids.clear();
    v.plan.step.clear();
    // Changing only the explanation must repaint the first row. Keep the
    // target, amount to reserve, refresh count and stop exactly where they are.
    let mut pair = v.clone();
    pair.plan.targets = vec![Target {
        id: "4569".into(),
        name: "约里克".into(),
        price: 4,
        priority: true,
        recruit: true,
    }];
    pair.plan.tactics = serde_json::from_value(json!({"pace":
        {"kind":"roll","id":"4569","max":2,"keep":54,"star":2}}))?;
    pair.plan.banner = "找 1 张约里克 · 预留 4 金".into();
    pair.plan.brief.insight = "约里克差一张".into();
    hud.at(&pair, origin, 2560, 1440)?;
    let before = hud.top.pixels.as_ref().unwrap().clone();
    pair.plan.brief.insight = "约里克再来一张就两星".into();
    hud.at(&pair, origin, 2560, 1440)?;
    let after = hud.top.pixels.as_ref().unwrap();
    anyhow::ensure!(
        after.dimensions() == (width, short)
            && hud.art.spots.len() == 1
            && hud.art.spots[0].id == "4569"
            && before != *after
            && after
                .enumerate_pixels()
                .all(|(x, y, color)| y < short / 2 || color == before.get_pixel(x, y)),
        "缩略判断变化时须保留来牌头像、费用和停手线"
    );
    image::imageops::overlay(&mut out, after, 0, (4 * short + 42 + tall) as i64);
    // Hit areas and the gap between avatar rows follow the actual scale.
    for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
        v.width = w;
        v.height = h;
        let u = glass::scale(w as i32, (h as i32 / 63).clamp(13, 32));
        let origin = POINT {
            x: -30000,
            y: -30000,
        };
        v.plan.tactics = serde_json::from_value(samples[0].clone())?;
        hud.at(&v, origin, w as i32, h as i32)?;
        let spots = &hud.art.spots;
        anyhow::ensure!(spots.len() == 5, "缩放后动作丢失");
        let (first, last) = (&spots[0], &spots[4]);
        let air = last.y - first.y - first.radius - last.radius;
        anyhow::ensure!(
            air as f32 >= 14. * u - 2. && spots[1].x - first.x >= (60. * u) as i32,
            "头像排列过密"
        );
        let right = hud.anchor.unwrap().width;
        anyhow::ensure!(
            spots
                .iter()
                .all(|s| s.x + s.radius < right - (23. * u) as i32),
            "头像超出内容区"
        );
        let a = hud.anchor.unwrap();
        hud.hover_at(
            POINT {
                x: a.x + first.x,
                y: a.y + first.y,
            },
            &db,
        )?;
        anyhow::ensure!(hud.hovered == Some(0), "换人头像未命中");
        // Adjacent items worn by the same hero share the receiver. A loan
        // still needs its own direction and cannot be merged into a gift.
        v.plan.tactics = serde_json::from_value(json!({"gear":[
          {"item":"2010","to":"4558","mode":"give"},
          {"item":"2028","to":"4558","mode":"give"},
          {"item":"2010","to":"4558","mode":"loan"}
        ]}))?;
        hud.at(&v, origin, w as i32, h as i32)?;
        anyhow::ensure!(
            hud.hovered.is_none()
                && hud.art.spots.len() == 2
                && hud.art.spots[0].x >= (183. * u) as i32
                && hud.art.spots[1].x > hud.art.spots[0].x,
            "同人装备分组或悬停清理错误"
        );
    }
    // Shop targets and different client sizes must use the actual drawn rect,
    // even when the client origin is on a monitor left of the primary screen.
    v.plan.tactics = Default::default();
    v.strip.ids[0] = Some("4558".into());
    v.strip.gold = Some(8);
    v.plan.targets.push(Target {
        id: "4558".into(),
        name: "凯尔".into(),
        price: 4,
        recruit: true,
        priority: true,
    });
    v.plan.show_offer(Some("4558"), &v.strip);
    for (w, h) in [(1280, 720), (1920, 1080), (3840, 2160)] {
        v.width = w;
        v.height = h;
        hud.at(
            &v,
            POINT {
                x: -30000,
                y: -30000,
            },
            w as i32,
            h as i32,
        )?;
        let a = hud.anchor.unwrap();
        anyhow::ensure!(
            hud.art.spots.len() == 1 && hud.art.spots[0].id == "4558",
            "来牌头像不符"
        );
        let spot = &hud.art.spots[0];
        let point = POINT {
            x: a.x + spot.x,
            y: a.y + spot.y,
        };
        hud.hover_at(point, &db)?;
        anyhow::ensure!(hud.hovered == Some(0), "缩放后未命中");
        hud.hover_at(point, &json!({"set":18}))?;
        anyhow::ensure!(hud.hovered.is_none(), "错季仍显示名称");
        hud.hover_at(point, &db)?;
        hud.hide();
        anyhow::ensure!(
            hud.hovered.is_none()
                && hud.art.spots.is_empty()
                && !unsafe { IsWindowVisible(hud.tip.hwnd) }.as_bool(),
            "隐藏时残留名称"
        );
    }
    out.save(file)?;
    Ok(drawn)
}
mod briefing;
mod canvas;
mod control;
mod cues;
mod glass;
mod glyphs;
#[cfg(test)]
mod marker_checks;
mod markers;
mod mission;
#[cfg(any(test, feature = "smoke"))]
mod mission_checks;
pub(crate) use glass::Frost;
#[cfg(feature = "smoke")]
pub(crate) use mission_checks::preview as mission_preview;
#[cfg(feature = "smoke")]
pub(crate) use mission_checks::{linked_preview, tempo_preview};
mod paint;
mod rolling;
#[cfg(test)]
mod rolling_checks;
mod scout;
mod shop_timing;
#[cfg(test)]
pub(crate) use rolling_checks::replay_merges;
mod tactics;
mod wing;
use canvas::{label, Canvas, Face, Ink};
use glyphs::Glyph;
use paint::{paint_hint, paint_shop};
use wing::Caption;

pub fn load_fonts(app: &tauri::AppHandle) {
    canvas::register_fonts(|path| {
        app.asset_resolver()
            .get(path.to_owned())
            .map(|asset| asset.bytes)
    });
}

fn shop_height(f: i32) -> i32 {
    // Leave a clear gap above the game's own circular card badge.
    (f * 19 + 9) / 10
}

fn shop_top(v: &View, h: i32, f: i32) -> i32 {
    let rim = v
        .strip
        .rail
        .map_or(h * if v.strip.pc { 860 } else { 812 } / 1000, |r| r.top);
    rim - shop_height(f)
}

const MINT: Ink = 0x75efdb;
const PRIORITY: Ink = 0xffd078;
#[derive(Debug, PartialEq, Eq)]
struct Mark {
    center: usize,
    color: Ink,
    priority: bool,
    selected: bool,
}
// The five bits are physical shop positions, including gaps and duplicates.
#[derive(Default, Clone, PartialEq, Debug)]
struct Focus {
    portrait: String,
    trait_icon: String,
    offer: Option<Offer>,
}

#[derive(Clone, PartialEq, Debug)]
struct Offer {
    slots: u8,
    buy: bool,
}

impl Plan {
    fn clear_board(&mut self) {
        if self.progress.is_some() || self.cue.is_some() {
            self.watch.clear();
            self.watch_ids.clear();
            self.targets.clear();
            self.heading = "核对局势中".into();
            self.progress = None;
        }
        self.clear_actions();
    }
    fn clear_actions(&mut self) {
        if self.progress.is_some() || self.cue.is_some() {
            // Fast strips know neither the new bench nor the task result.
            // A fresh full plan can authorize a purchase on this board.
            for t in &mut self.targets {
                t.recruit = false;
            }
        }
        self.cue = None;
        self.banner.clear();
        self.pending_shop = false;
        self.decision_token = None;
        self.scout_token = None;
        self.brief = Brief::default();
        self.step.clear();
        self.ai.clear();
        self.focus = Focus::default();
        self.tactics = tactics::Tactics::default();
        self.pair_reserve = None;
        self.next_fill = None;
        self.transfer = false;
        self.hints.clear();
        self.board_mark = None;
        self.mark_request = None;
        self.mark_line.clear();
    }
    fn show_offer(&mut self, id: Option<&str>, strip: &Strip) {
        self.offer_at(id, strip, None);
    }

    fn offer_at(&mut self, id: Option<&str>, strip: &Strip, run: Option<&rolling::Window>) {
        let affordable = |t: &Target| {
            t.recruit
                && (id.is_some() || run.is_some())
                && strip.gold.is_some_and(|g| {
                    self.funds.spend(g, t.price)
                        && (id.is_some()
                            || self.funds.interest(g) == self.funds.interest(g - t.price))
                        && run.is_none_or(|r| r.can_pay(t, g - t.price))
                })
        };
        let Some(t) = self
            .targets
            .iter()
            .filter(|t| !t.name.is_empty() && id.is_none_or(|i| i == t.id))
            .filter(|t| strip.ids.iter().any(|slot| slot.as_ref() == Some(&t.id)))
            .min_by_key(|t| {
                (
                    run.is_some() && !affordable(t),
                    strip.gold.is_some_and(|g| !self.funds.spend(g, t.price)),
                    run.is_some_and(|r| r.id != t.id),
                    !t.priority,
                )
            })
        else {
            return;
        };
        let mut slots = 0;
        for (i, slot) in strip.ids.iter().enumerate() {
            if slot.as_ref() == Some(&t.id) {
                slots |= 1 << i;
            }
        }
        // Budget remains a safety check, never a shop annotation. A rapid
        // read alone cannot authorize a purchase across an interest breakpoint.
        let buy = affordable(t);
        self.step = if buy {
            format!("拿{}", t.name)
        } else {
            t.name.clone()
        };
        self.focus = Focus {
            portrait: t.id.clone(),
            trait_icon: String::new(),
            offer: Some(Offer { slots, buy }),
        };
        self.ai.clear();
        self.transfer = false;
    }
}

// Record only the accepted, presented action. The heading can contain a
// private roster title, so it is deliberately excluded.
// A mark on the board alone is not proof that the pinned action was visible.
// Return structured, checked fields only, never the model text or the board.
fn decision_receipt(v: &View, serial: u64) -> Option<Value> {
    use tactics::Pace;
    let p = &v.plan;
    let token = p.decision_token?;
    if v.combat
        || p.pending_shop
        || p.progress.is_some()
        || p.cue.is_some()
        || p.focus.offer.is_some()
        || p.tactics.change.is_some()
        || !p.tactics.gear.is_empty()
    {
        return None;
    }
    let mut data = match p.tactics.pace.as_ref()? {
        Pace::Level {
            level,
            now: true,
            fill,
            ..
        } => {
            let n = p
                .next_fill
                .as_ref()
                .filter(|n| n.level == *level && n.id == *fill)?;
            serde_json::json!({"kind":"level","id":fill,"level":level,"cost":n.cost?})
        }
        Pace::Roll { id, keep, .. } => serde_json::json!({"kind":"roll","id":id,"keep":keep}),
        Pace::Hold => serde_json::json!({"kind":"hold"}),
        // “攒到 … 升级” really showed a reason to wait, not an immediate
        // level-up. Require the same checked opportunity as the review.
        Pace::Level {
            level,
            now: false,
            fill,
            remix: false,
            ..
        } if p.next_fill.as_ref().is_some_and(|n| {
            n.level == *level && n.id == *fill && n.cost.is_some() && !n.gain.is_empty()
        }) =>
        {
            serde_json::json!({"kind":"hold"})
        }
        _ => return None,
    };
    data["round"] = Value::from(p.round.as_str());
    data["token"] = Value::from(token);
    data["serial"] = Value::from(serial);
    Some(data)
}

fn display_log(v: &View) -> Value {
    let p = &v.plan;
    let at = marked_slots(v)
        .map(|(i, t)| {
            serde_json::json!(
                {"slot":i+1,"id":t.id,"priority":t.priority,"recruit":t.recruit}
            )
        })
        .collect::<Vec<_>>();
    let action = [&p.ai, &p.step, &p.watch]
        .into_iter()
        .find(|v| !v.is_empty())
        .map(|t| crate::diagnostics::clean(t));
    let after = match &p.cue {
        Some(mission::Cue::Draw { after })
            if p.hints.iter().any(|h| h.cue == Some(BoardCue::AfterBuy)) =>
        {
            after.as_deref()
        }
        _ => None,
    };
    serde_json::json!({"shown":true,"ai":!p.ai.is_empty()||p.board_mark.is_some(),"action":action,"tactics":p.tactics,"afterBuy":after,
        "marked":at,"boardMark":p.board_mark,"progress":p.progress.as_ref().map(|m|m.value),"panel":p.progress.as_ref().is_some_and(|m|m.panel),"offer":p.focus.offer.as_ref().map(|o|serde_json::json!({"buy":o.buy,"mask":o.slots}))})
}
fn marked_slots(v: &View) -> impl Iterator<Item = (usize, &Target)> {
    let enabled = !v.combat && !v.plan.pending_shop && !v.plan.suppress_markers;
    v.strip.ids.iter().enumerate().filter_map(move |(i, k)| {
        if !enabled {
            return None;
        }
        let t = v.plan.targets.iter().find(|t| Some(&t.id) == k.as_ref())?;
        Some((i, t))
    })
}
fn marks(v: &View) -> Vec<Mark> {
    marked_slots(v)
        .map(|(i, t)| Mark {
                center: v
                    .strip
                    .rail
                    .map_or_else(|| center(v.strip.pc, i), |r| r.centers[i]),
                color: if t.priority { PRIORITY } else { MINT },
                priority: t.priority,
                selected: matches!(&v.plan.board_mark,Some(crate::board_mark::BoardMark::Shop{id}) if id==&t.id),
        })
        .collect()
}
// Physical bounds shared by the mascot's hit area and hero tooltips.
#[derive(Clone, Copy)]
struct Anchor {
    mascot_y: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
impl Anchor {
    fn mascot(self) -> POINT {
        POINT {
            x: self.x + (glass::HANDLE_X * self.width as f32 / glass::WIDTH).round() as i32,
            y: self.y + self.mascot_y,
        }
    }
}
#[derive(Default)]
struct Windows {
    art: wing::Art,
    button: control::Button,
    top: Layer,
    shop: Layer,
    shop_paint: Option<Instant>,
    field: Layer,
    tip: Layer,
    hovered: Option<usize>,
    anchor: Option<Anchor>,
    last: Option<(View, i32, i32)>,
}
impl Windows {
    fn apply_input(
        &mut self,
        state: &mut State,
        now: Instant,
        input: Option<control::Action>,
        cursor: Option<POINT>,
        origin: impl FnOnce(&View) -> anyhow::Result<POINT>,
    ) -> Option<glass::Position> {
        if !self.button.pressed() && input.is_none() {
            return None;
        }
        let active = state.pin_live(now) || state.enabled && state.until.is_some_and(|u| u > now);
        let v = &mut state.view;
        let Some((_, x, y)) = self.last.as_ref().filter(|(prev, x, y)| {
            active
                && prev.same_surface(v)
                && self.button.attached(self.top.hwnd)
                && origin(v).is_ok_and(|pt| (pt.x, pt.y) == (*x, *y))
        }) else {
            self.button.cancel();
            return None;
        };
        let action = input.or_else(|| self.button.follow(cursor))?;
        v.interact(action, *x, *y)
    }

    fn with_icons(dir: std::path::PathBuf) -> Self {
        Self {
            art: wing::Art::new(dir),
            ..Self::default()
        }
    }
    fn visible(&self) -> bool {
        self.last.is_some()
    }
    fn clear_tip(&mut self) {
        if self.hovered.take().is_some() {
            self.tip.hide();
        }
    }
    fn hover_at(&mut self, pt: POINT, db: &Value) -> anyhow::Result<()> {
        let Some(a) = self.anchor else {
            self.clear_tip();
            return Ok(());
        };
        let Some((v, left, top)) = self.last.as_ref() else {
            self.clear_tip();
            return Ok(());
        };
        let hit = self
            .art
            .spots
            .iter()
            .position(|s| s.contains(pt.x - a.x, pt.y - a.y));
        if hit.is_none() || db["set"] != v.plan.season {
            self.clear_tip();
            return Ok(());
        }
        if self.hovered == hit {
            return Ok(());
        }
        let spot = &self.art.spots[hit.unwrap()];
        let name = crate::data::list(&db["heroes"])
            .iter()
            .find(|h| h["id"] == spot.id)
            .map(|h| short(&h["name"], 32))
            .unwrap_or_default();
        if name.trim().is_empty() {
            self.clear_tip();
            return Ok(());
        }
        let u = a.width as f32 / glass::WIDTH;
        let run = label(
            &name,
            (17. * u).max(13.),
            Face::Action,
            v.width as f32 * 0.42,
        );
        let w = (run.width() + 24. * u).ceil() as i32;
        let h = (31. * u).ceil().max(24.) as i32;
        let x = (a.x + spot.x - w / 2).clamp(*left, left + v.width as i32 - w);
        let y = if a.y + a.height + h <= top + v.height as i32 {
            a.y + a.height
        } else {
            a.y - h
        };
        self.tip.update(x, y, w, h, |c| {
            let mid = h as f32 / 2.;
            c.pill(
                [1., mid, w as f32 - 2., mid - 1.],
                [0x404043, 0x1d1d1f],
                [0xc5c5c8, 0x747478],
                u,
            );
            c.write(&run, (w as f32 - run.width()) / 2., mid, 0xf9f9fb);
        })?;
        self.hovered = hit;
        Ok(())
    }
    fn hide(&mut self) {
        self.art.reset_panel();
        self.clear_tip();
        self.button.hide();
        self.top.hide();
        self.shop.hide();
        self.field.hide();
        self.anchor = None;
        self.last = None;
    }
    fn screen_origin(v: &View) -> anyhow::Result<POINT> {
        let game = HWND(v.hwnd as _);
        let mut pos = POINT::default();
        let client = crate::capture::foreground_client(game, v.pid)
            .ok_or_else(|| anyhow::anyhow!("非前台对局"))?;
        unsafe {
            ClientToScreen(game, &mut pos).ok()?;
        }
        v.content_origin(pos, client.right, client.bottom)
    }
    // Ok(false) means the last captured surface is gone. Keep drawing errors
    // separate so a transient DIB failure can recover without a new game frame.
    fn present(&mut self, v: &View, cursor: Option<POINT>) -> anyhow::Result<bool> {
        self.present_with_shop(v, cursor, |_| {})
    }
    fn present_with_shop(
        &mut self,
        v: &View,
        cursor: Option<POINT>,
        record_shop: impl FnOnce(&Self),
    ) -> anyhow::Result<bool> {
        let Ok(origin) = Self::screen_origin(v) else {
            return Ok(false);
        };
        self.draw_layers(
            v,
            origin,
            v.width as i32,
            v.height as i32,
            cursor,
            record_shop,
        )?;
        // Loading icons and drawing a detailed plate can span an Alt+Tab.
        Ok(unsafe { GetForegroundWindow() == HWND(v.hwnd as _) })
    }
    #[cfg(any(test, feature = "smoke"))]
    fn at(&mut self, v: &View, pos: POINT, w: i32, h: i32) -> anyhow::Result<()> {
        self.at_pointer(v, pos, w, h, None)
    }
    #[cfg(any(test, feature = "smoke"))]
    fn at_pointer(
        &mut self,
        v: &View,
        pos: POINT,
        w: i32,
        h: i32,
        cursor: Option<POINT>,
    ) -> anyhow::Result<()> {
        self.draw_layers(v, pos, w, h, cursor, |_| {})
    }
    fn draw_layers(
        &mut self,
        v: &View,
        pos: POINT,
        w: i32,
        h: i32,
        cursor: Option<POINT>,
        record_shop: impl FnOnce(&Self),
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            w >= 640 && h >= 360 && w as usize == v.width && h as usize == v.height,
            "等待新尺寸"
        );
        self.shop_paint = None;
        let height = v.panel_height();
        let (x, y, scale, above) = glass::placement(w, h, v.position, height, v.zoom);
        // Mouse focus is visual only. The caption remains click-through.
        let focused = self.button.pressed()
            || cursor.is_some_and(|pt| {
                glass::contains(pt.x - pos.x - x, pt.y - pos.y - y, scale, height)
            });
        let focus_changed = self.art.focused != focused;
        // Windows can hide a layered window externally. A matching view
        // alone is not proof that the last pixels are still on screen.
        let restore = self.anchor.is_some() && !self.top.visible();
        // The click region is a separate owned HWND. A hidden or failed
        // control must recover even when all the drawn pixels are unchanged.
        let restore_button = self.anchor.is_some() && !self.button.visible(self.top.hwnd);
        let restore_shop = !self.shop.visible() && marked_slots(v).next().is_some();
        let restore_field = !v.combat && !v.plan.hints.is_empty() && !self.field.visible();
        if !focus_changed
            && !restore
            && !restore_button
            && !restore_shop
            && !restore_field
            && self
                .last
                .as_ref()
                .is_some_and(|(old, x, y)| old == v && *x == pos.x && *y == pos.y)
        {
            record_shop(self);
            return Ok(());
        }
        let f = (h / 63).clamp(13, 32);

        let prior = self
            .last
            .as_ref()
            .filter(|(old, x, y)| {
                *x == pos.x && *y == pos.y && old.same_surface(v) && old.combat == v.combat
            })
            .map(|(old, ..)| old);
        // Show the card before decoding item icons, unit portraits or text.
        if restore_shop
            || !prior.is_some_and(|old| {
                old.strip == v.strip
                    && old.plan.targets == v.plan.targets
                    && old.plan.pending_shop == v.plan.pending_shop
                    && old.plan.suppress_markers == v.plan.suppress_markers
                    && old.plan.board_mark == v.plan.board_mark
                    && old.combat == v.combat
            })
        {
            let list = marks(v);
            if list.is_empty() {
                self.shop.hide();
            } else if restore_shop
                || !prior.is_some_and(|old| {
                    shop_top(old, h, f) == shop_top(v, h, f) && marks(old) == list
                })
            {
                // A gold change or unrelated roll can leave every painted badge unchanged.
                let y = shop_top(v, h, f);
                self.shop.update(
                    pos.x + w / 5,
                    pos.y + y,
                    w * 7 / 10,
                    shop_height(f),
                    |canvas| paint_shop(canvas, w, f as f32, &list),
                )?;
                self.shop_paint = Some(Instant::now());
            }
        }
        record_shop(self);
        // Shop bursts never repaint the larger transparent position layer.
        if v.combat || v.plan.hints.is_empty() {
            self.field.hide();
        } else if restore_field
            || !prior.is_some_and(|old| {
                old.plan.hints == v.plan.hints && old.plan.season == v.plan.season
            })
        {
            // A single carry or bench tag should only allocate a label-sized layer.
            let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
            for hint in &v.plan.hints {
                let x = w * hint.x / 1000;
                let y = h * hint.y / 1000;
                let (radius, above, below) = paint::margins(hint, f);
                left = left.min(x - radius);
                top = top.min(y - above);
                right = right.max(x + radius);
                bottom = bottom.max(y + below);
            }
            self.field.update(
                pos.x + left,
                pos.y + top,
                right - left,
                bottom - top,
                |canvas| {
                    markers::connect(canvas, &v.plan.hints, w, h, (left, top), f);
                    for hint in &v.plan.hints {
                        let x = w * hint.x / 1000 - left;
                        let y = h * hint.y / 1000 - top;
                        let icon = if let Some(BoardCue::Equip(item)) = &hint.cue {
                            self.art.icon(v.plan.season, 'i', item, f as f32 / 21.)
                        } else {
                            None
                        };
                        paint_hint(
                            canvas,
                            x as f32,
                            y as f32,
                            f as f32,
                            w,
                            hint,
                            icon.as_deref(),
                        );
                    }
                },
            )?;
        }
        let repaint = focus_changed
            || restore
            || !prior.is_some_and(|old| {
                old.detailed == v.detailed
                    && old.zoom == v.zoom
                    && (old.strip.gold == v.strip.gold
                        || !matches!(v.plan.tactics.pace, Some(tactics::Pace::Bank { .. })))
                    && old.plan.title == v.plan.title
                    && old.plan.round == v.plan.round
                    && old.plan.heading == v.plan.heading
                    && old.plan.banner == v.plan.banner
                    && old.plan.brief.insight == v.plan.brief.insight
                    && old.plan.scout_token == v.plan.scout_token
                    && (!v.detailed || old.plan.brief == v.plan.brief)
                    && old.plan.progress == v.plan.progress
                    && old.plan.cue == v.plan.cue
                    && old.plan.board_mark == v.plan.board_mark
                    && old.plan.mark_line == v.plan.mark_line
                    && old.frost == v.frost
                    && old.plan.season == v.plan.season
                    && old.plan.focus == v.plan.focus
                    && old.plan.tactics == v.plan.tactics
                    && old.plan.pair_reserve == v.plan.pair_reserve
                    && old.plan.next_fill == v.plan.next_fill
                    && old.plan.transfer == v.plan.transfer
                    && old.plan.watch == v.plan.watch
                    && old.plan.watch_ids == v.plan.watch_ids
                    && old.plan.ai == v.plan.ai
                    && old.plan.step == v.plan.step
            });
        let moved = prior.is_some_and(|old| old.position != v.position);
        if repaint || moved {
            self.tip.hide();
            self.hovered = None;
            if let Some(caption) = Caption::new(v, w, f) {
                self.art.focused = focused;
                let compact = (glass::HEIGHT * scale).round() as i32;
                let mascot_y = compact / 2 + if above { caption.height - compact } else { 0 };
                if repaint || self.anchor.is_none_or(|a| a.mascot_y != mascot_y) {
                    self.top.update(
                        pos.x + x,
                        pos.y + y,
                        caption.width,
                        caption.height,
                        |canvas| caption.paint(canvas, v, &mut self.art, above),
                    )?;
                } else {
                    // Move the existing pixels. Shop markers and the board stay put.
                    unsafe {
                        SetWindowPos(
                            self.top.hwnd,
                            None,
                            pos.x + x,
                            pos.y + y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        )?;
                    }
                }
                let anchor = Anchor {
                    mascot_y,
                    x: pos.x + x,
                    y: pos.y + y,
                    width: caption.width,
                    height: caption.height,
                };
                self.anchor = Some(anchor);
            } else {
                self.art.focused = false;
                self.art.spots.clear();
                self.button.hide();
                self.anchor = None;
                self.top.hide();
            }
        }
        if let Some(anchor) = self.anchor.filter(|_| restore_button || repaint || moved) {
            // A control failure must not take the actual advice down with it.
            if self.button.place(self.top.hwnd, anchor).is_err() {
                self.button.hide();
            }
        }
        self.last = Some((v.clone(), pos.x, pos.y));
        Ok(())
    }
}
#[derive(Default)]
struct Layer {
    hwnd: HWND,
    #[cfg(any(test, feature = "smoke"))]
    pixels: Option<image::RgbaImage>,
}
// These windows are created and destroyed on the painter thread. Never
// change or destroy a handle recycled by Windows for another thread.
fn owned_window(hwnd: HWND) -> bool {
    !hwnd.0.is_null()
        && unsafe {
            GetWindowThreadProcessId(hwnd, None)
                == windows::Win32::System::Threading::GetCurrentThreadId()
        }
}
impl Drop for Layer {
    fn drop(&mut self) {
        if owned_window(self.hwnd) {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
impl Layer {
    fn visible(&self) -> bool {
        owned_window(self.hwnd) && unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }
    fn hide(&self) {
        unsafe {
            if self.visible() {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    fn update(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        draw: impl FnOnce(&mut Canvas),
    ) -> anyhow::Result<()> {
        unsafe {
            if !owned_window(self.hwnd) {
                self.hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                    w!("STATIC"),
                    w!("金铲铲搭子 · 局内提示"),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )?;
            }
            let mut canvas = Canvas::new(w, h)?;
            draw(&mut canvas);
            #[cfg(any(test, feature = "smoke"))]
            {
                self.pixels = Some(canvas.image());
            }
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w, cy: h }),
                Some(canvas.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                }),
                ULW_ALPHA,
            )?;
            // UpdateLayeredWindow moves and replaces the pixels atomically.
            // Re-showing it on every read also reorders it against the grip.
            if !self.visible() {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                )?;
            }
        }
        Ok(())
    }
}
// Only the smoke fixture and the in-process drawing surfaces are saved.
// We never request a screen DC capture or simulate any input.
#[cfg(any(test, feature = "smoke"))]
pub fn smoke(
    hwnd: usize,
    f: &crate::reader::Frame,
    mut b: image::RgbaImage,
    dir: &std::path::Path,
) -> anyhow::Result<Value> {
    let mut bars = Windows::default();
    // Same confirmed unit and proposal as the loopback tool turn. Exercise
    // the actual WebView -> Hub checks instead of pre-drawing a label.
    use serde_json::json;
    let hub = Hub::default();
    hub.configure(&json!({"enabled":true}));
    let mut frame = f.clone();
    let first = frame
        .pieces
        .first_mut()
        .ok_or_else(|| anyhow::anyhow!("测试棋盘缺少场上弈子"))?;
    first.name = Some("3563".into());
    first.confidence = 97;
    frame.units = vec!["3563".into()];
    let serial = hub.publish(
        (hwnd as isize, std::process::id()),
        (f.width, f.height),
        f.strip.clone(),
        false,
        2500,
    );
    let serial = hub.prime(serial, &frame, Some(Frost::from_image(&b)));
    hub.targets(&json!({"serial":serial,"title":"五杀摇滚","heading":"已锁定 · 五杀摇滚","round":"4-2","season":19,
        "ai":"先留钱，不刷新","markName":"斯维因","mark":{"kind":"position","id":"3563","row":3,"col":2},
        "hints":[{"x":261,"y":762,"label":"上场","key":true}],
        "targets":[{"id":"4558","price":4,"priority":true},{"id":"2557","price":2}]}));
    let v = hub.state.lock().unwrap().view.clone();
    let mut origin = POINT::default();
    let game = HWND(hwnd as _);
    let before = unsafe { GetForegroundWindow() };
    unsafe {
        ClientToScreen(game, &mut origin).ok()?;
    }
    if before == game {
        anyhow::ensure!(bars.present(&v, None)?, "测试窗口已切换或改变尺寸");
    } else {
        // Headless or unfocused test runner. Exercise the same native windows
        // offscreen without putting anything over another application.
        origin = POINT {
            x: -30000,
            y: -30000,
        };
        bars.at(&v, origin, f.width as i32, f.height as i32)?;
    }
    let mut pass = true;
    let mut aligned = false;
    let mut marked_pixel = false;
    let mut hits = 0;
    for layer in [&bars.top, &bars.shop, &bars.field] {
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(layer.hwnd, &mut rect)?;
            let flags = GetWindowLongW(layer.hwnd, GWL_EXSTYLE) as u32;
            let required =
                (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0;
            pass &= flags & required == required;
            let under = WindowFromPoint(POINT {
                x: rect.left + (rect.right - rect.left) / 2,
                y: rect.top + 12,
            });
            pass &= under != bars.top.hwnd && under != bars.shop.hwnd && under != bars.field.hwnd;
            hits += usize::from(under == game || IsChild(game, under).as_bool());
        }
        if layer.hwnd == bars.shop.hwnd {
            aligned = rect.left - origin.x == 512
                && rect.bottom - origin.y == 1238
                && (rect.right - rect.left) == 1792;
        }
        let image = layer
            .pixels
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("浮层没有绘制"))?;
        if layer.hwnd == bars.field.hwnd {
            // Centre of row 3, column 2, relative to the 2K client area.
            let x = (f.width * 360 / 1000) as i32 - (rect.left - origin.x);
            let y = (f.height * 556 / 1000) as i32 - (rect.top - origin.y);
            marked_pixel = image
                .get_pixel_checked(x as u32, y as u32)
                .is_some_and(|p| p[3] > 160 && p[1] > 200);
        }
        image::imageops::overlay(
            &mut b,
            image,
            (rect.left - origin.x) as i64,
            (rect.top - origin.y) as i64,
        );
    }
    let plate = bars.top.pixels.as_ref().unwrap();
    let blended = plate.pixels().any(|px| (8..245).contains(&px.0[3]));
    let caption = plate.dimensions();
    let glass = [0, caption.0 - 1]
        .into_iter()
        .all(|x| plate.get_pixel(x, 0)[3] == 0 && plate.get_pixel(x, caption.1 - 1)[3] == 0)
        && [65, 131, 331, 386]
            .into_iter()
            .all(|x| plate.get_pixel(x, 53)[3] == 255);
    let mascot = plate
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            (21..49).contains(x)
                && (33..65).contains(y)
                && p[0] > 220
                && p[1] > 135
                && p[2] < 150
                && p[3] > 200
        })
        .count();
    let compact = caption == (401, 106) && bars.art.spots.is_empty();
    let idle = plate.get_pixel(200, 53)[3];
    let rim_idle = plate.get_pixel(13, 53)[3];
    let shop_height = bars.shop.pixels.as_ref().unwrap().height();
    let button = bars.button.handle_for_test();
    let mut button_box = RECT::default();
    let a = bars.anchor.unwrap();
    let mascot_center = a.mascot();
    let grip = POINT {
        x: mascot_center.x,
        y: mascot_center.y - 30,
    };
    let toggle = unsafe {
        GetWindowRect(button, &mut button_box)?;
        let region = CreateRectRgn(0, 0, 0, 0);
        let _ = GetWindowRgn(button, region);
        let mascot_only = [grip.y, mascot_center.y, mascot_center.y + 20]
            .into_iter()
            .all(|y| {
                PtInRegion(
                    region,
                    mascot_center.x - button_box.left,
                    y - button_box.top,
                )
                .as_bool()
            })
            && !PtInRegion(region, 0, 0).as_bool()
            && !PtInRegion(region, 23, 71).as_bool()
            && !PtInRegion(region, 39, 11).as_bool()
            && !PtInRegion(region, 44, 40).as_bool();
        let _ = DeleteObject(region.into());
        mascot_only
            && SendMessageW(button, WM_MOUSEACTIVATE, None, None).0 == MA_NOACTIVATE as isize
            && IsWindowVisible(button).as_bool()
            && GetWindow(button, GW_OWNER)? == bars.top.hwnd
            && (GetWindowLongW(button, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0) != 0
            && button_box.left == mascot_center.x - 23
            && button_box.right == mascot_center.x + 23
            && button_box.top == mascot_center.y - 40
            && button_box.bottom == mascot_center.y + 41
            && (before != game
                || (WindowFromPoint(mascot_center) == button
                    && WindowFromPoint(grip) == button
                    && [(0, 31), (16, -29), (21, 0), (168, 0)]
                        .into_iter()
                        .all(|(dx, dy)| {
                            let under = WindowFromPoint(POINT {
                                x: mascot_center.x + dx,
                                y: mascot_center.y + dy,
                            });
                            under == game || IsChild(game, under).as_bool()
                        })))
    };
    // Pass coordinates to our own input handler, never to the game or OS.
    let text = POINT {
        x: a.x + 200,
        y: a.y + 72,
    };
    bars.at_pointer(&v, origin, 2560, 1440, Some(text))?;
    let focused = bars.top.pixels.as_ref().unwrap().get_pixel(200, 53)[3];
    let rim_focused = bars.top.pixels.as_ref().unwrap().get_pixel(13, 53)[3];
    bars.at_pointer(&v, origin, 2560, 1440, Some(origin))?;
    let faded = bars.top.pixels.as_ref().unwrap().get_pixel(200, 53)[3];
    let rim_exit = bars.top.pixels.as_ref().unwrap().get_pixel(13, 53)[3];
    let event = |message, pt| MSG {
        hwnd: button,
        message,
        pt,
        wParam: windows::Win32::Foundation::WPARAM(usize::from(message == WM_MOUSEMOVE)),
        ..Default::default()
    };
    bars.button.handle(&event(WM_LBUTTONDOWN, grip));
    let target = POINT {
        x: grip.x - 330,
        y: grip.y + 160,
    };
    let mut committed = v.clone();
    let mut preview = v.clone();
    let drag = bars
        .button
        .handle(&event(WM_MOUSEMOVE, target))
        .ok_or_else(|| anyhow::anyhow!("拖动未开始"))?;
    preview.position = committed.interact(drag, origin.x, origin.y);
    bars.at_pointer(&preview, origin, 2560, 1440, Some(origin))?;
    let moving = bars.art.focused && committed.position.is_none() && bars.button.pressed();
    let up = bars
        .button
        .handle(&event(WM_LBUTTONUP, target))
        .ok_or_else(|| anyhow::anyhow!("拖动未结束"))?;
    committed.interact(up, origin.x, origin.y);
    bars.at(&committed, origin, 2560, 1440)?;
    let mut moved = RECT::default();
    unsafe { GetWindowRect(button, &mut moved)? };
    let dragged = moving
        && !bars.button.pressed()
        && !bars.art.focused
        && committed.position.is_some()
        && committed.position == preview.position
        && committed.detailed == v.detailed
        && moved.left == button_box.left - 330
        && moved.top == button_box.top + 160
        && bars.anchor.unwrap().x == a.x - 330;
    let same = before == unsafe { GetForegroundWindow() };
    bars.hide();
    let hidden = unsafe {
        !IsWindowVisible(button).as_bool()
            && !IsWindowVisible(bars.top.hwnd).as_bool()
            && !IsWindowVisible(bars.shop.hwnd).as_bool()
            && !IsWindowVisible(bars.field.hwnd).as_bool()
    };
    b.save(dir.join("hud.png"))?;
    Ok(
        serde_json::json!({"mark":display_log(&v)["boardMark"],"markPixel":marked_pixel,"fonts":canvas::available(),"aligned":aligned,"mousePass":pass,"toggle":toggle,"noActivate":same,"hidden":hidden,"blended":blended,"glass":glass,"mascot":mascot,"compact":compact,"caption":caption,"shopHeight":shop_height,
      "dragged":dragged,"alpha":[idle, focused, faded],"rimAlpha":[rim_idle,rim_focused,rim_exit],"foreground":before==game,"hitTest":hits,"centers":marks(&v).iter().map(|v|v.center).collect::<Vec<_>>()}),
    )
}

#[cfg(test)]
pub(crate) fn preview_pc(
    frame: &crate::reader::Frame,
    mut img: image::RgbaImage,
    path: &std::path::Path,
) -> anyhow::Result<()> {
    let mut v = View {
        width: frame.width,
        height: frame.height,
        strip: frame.strip.clone(),
        combat: frame.combat,
        ..Default::default()
    };
    v.frost = Some(Frost::from_image(&img));
    v.plan.round = frame.round.clone().unwrap_or_default();
    // Synthetic coaching target, actual PC shop IDs, gold and physical slots.
    v.plan.season = 19;
    if frame.combat {
        v.plan.heading = "战斗中 · 下轮计划".into();
        v.plan.step = "下轮 · 先看对手站位".into();
    } else {
        if let Some(piece) = frame.pieces.iter().find(|p| p.slot.is_some()) {
            v.plan.hints.push(Hint {
                x: i32::from(piece.x),
                y: (i32::from(piece.y) + 109).min(763),
                label: "上场".into(),
                key: true,
                cue: None,
            });
        }
        for (id, name, price, priority) in [
            ("5564", "崔斯特", 5, true),
            ("3559", "卡莎", 3, true),
            ("2554", "", 2, false),
            ("4550", "", 4, false),
            ("4554", "", 4, true),
        ] {
            v.plan.targets.push(Target {
                name: name.into(),
                id: id.into(),
                price,
                priority,
                recruit: true,
            });
        }
        v.plan.heading = "卡奇丽 95 · 主力来牌".into();
        v.plan.show_offer(None, &v.strip);
        assert!(v.plan.focus.offer.is_some());
    }
    let mut hud = Windows::with_icons(path.parent().unwrap().join("sync-test/img"));
    let origin = POINT {
        x: -30000,
        y: -30000,
    };
    hud.at(&v, origin, frame.width as i32, frame.height as i32)?;
    let list = marks(&v);
    assert_eq!(list.is_empty(), frame.combat);
    for layer in [&hud.top, &hud.shop, &hud.field] {
        if layer.hwnd.0.is_null() {
            continue;
        }
        let mut rect = RECT::default();
        unsafe { GetWindowRect(layer.hwnd, &mut rect)? };
        if layer.hwnd == hud.shop.hwnd {
            assert!(rect.bottom - origin.y <= v.strip.rail.unwrap().top);
        } else if layer.hwnd == hud.top.hwnd && frame.width == 2560 && frame.height == 1440 {
            assert_eq!((rect.left - origin.x, rect.top - origin.y), (1648, 29));
            assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (401, 106));
        }
        image::imageops::overlay(
            &mut img,
            layer.pixels.as_ref().unwrap(),
            (rect.left - origin.x) as i64,
            (rect.top - origin.y) as i64,
        );
    }
    hud.hide();
    img.save(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_loss_waits_for_a_fresh_board_without_erasing_a_newer_publication() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"detailed":true}));
        let publish = || hud.publish((1, 2), (1366, 768), Strip::default(), false, 2500);
        let serial = publish();
        let before_focus = hud.focus_epoch();
        let plan = serde_json::json!({"serial":serial,"heading":"五杀摇滚","ai":"拿下凯尔",
            "hints":[{"x":261,"y":762,"label":"上场"}]});
        hud.targets(&plan);
        let (old, view) = {
            let s = hud.state.lock().unwrap();
            (s.publication, s.view.clone())
        };
        assert_eq!(publish(), serial);
        {
            let mut s = hud.state.lock().unwrap();
            let publication = s.publication;
            assert!(!s.lost_surface(serial, old, &view));
            assert!(!s.lost_surface(serial.wrapping_sub(1), publication, &view));
            let shifted = View {
                hwnd: 3,
                ..view.clone()
            };
            assert!(!s.lost_surface(serial, publication, &shifted));
            assert_eq!(s.view.plan.ai, "拿下凯尔");
            assert_eq!(s.focus_epoch, before_focus);
            assert!(s.lost_surface(serial, publication, &view));
            assert_ne!(s.focus_epoch, before_focus);
            assert!(s.until.is_none() && s.board.is_none() && s.anchors.is_empty());
            assert_eq!(s.view.plan, Plan::default());
            assert!(s.view.detailed);
        }
        assert!(hud
            .publish_current(
                before_focus,
                (1, 2),
                (1366, 768).into(),
                Strip::default(),
                false,
                2500
            )
            .is_none());
        assert!(hud.state.lock().unwrap().until.is_none());
        let fresh = publish();
        assert_ne!(serial, fresh);
        hud.targets(&plan);
        assert_eq!(hud.state.lock().unwrap().view.plan, Plan::default());
        let frame = crate::reader::Frame {
            matched: true,
            round: Some("2-5".into()),
            width: 1366,
            height: 768,
            ..Default::default()
        };
        hud.prime(fresh, &frame, None);
        let s = hud.state.lock().unwrap();
        assert_eq!(s.view.plan.heading, "2-5");
        assert!(s.view.plan.ai.is_empty() && s.view.plan.hints.is_empty());
    }

    #[test]
    fn normal_shop_updates_keep_the_control_surface_but_a_pause_removes_it() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut strip = Strip::default();
        let prior = hud.publish((1, 2), (1920, 1080), strip.clone(), false, 2000);
        let view = hud.state.lock().unwrap().view.clone();
        strip.ids[1] = Some("4558".into());
        assert_ne!(hud.publish((1, 2), (1920, 1080), strip, false, 2000), prior);
        assert!(hud.state.lock().unwrap().can_show(&view));
        hud.reset();
        assert!(!hud.state.lock().unwrap().can_show(&view));
    }

    #[test]
    fn new_client_or_bars_invalidate_an_identically_sized_board() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut strip = Strip::default();
        strip.ids[1] = Some("4558".into());
        let mut area = Viewport::from((1280, 720));
        let publish = |area| hud.publish((1, 2), area, strip.clone(), false, 2500);
        let mut serial = publish(area);
        for (client, x, y) in [
            ((1280, 800), 0, 40),
            ((1280, 800), 0, 39),
            ((1680, 720), 200, 0),
        ] {
            let old = serde_json::json!({"serial":serial,"heading":"五杀摇滚","ai":"拿下凯尔",
                "hints":[{"x":261,"y":762,"label":"上场"}],
                "targets":[{"id":"4558","price":2}]});
            hud.targets(&old);
            assert_eq!(publish(area), serial);
            let previous = {
                let mut s = hud.state.lock().unwrap();
                s.board = Some(tactics::Board::default());
                s.anchors.push(("4558".into(), 261, 762));
                assert_eq!(s.view.plan.hints.len(), 1);
                s.view.clone()
            };
            area = Viewport {
                client,
                x,
                y,
                ..area
            };
            let next = publish(area);
            assert_ne!(next, serial);
            hud.targets(&old);
            let s = hud.state.lock().unwrap();
            assert!(!previous.same_surface(&s.view));
            assert!(s.board.is_none() && s.anchors.is_empty());
            assert_eq!(s.view.plan, Plan::default());
            assert_eq!((s.view.width, s.view.height), (1280, 720));
            serial = next;
        }
    }

    #[test]
    fn content_requires_a_matching_physical_client_and_valid_insets() {
        let mut view = View {
            width: 1280,
            height: 720,
            viewport: Viewport {
                client: (1680, 720),
                x: 200,
                y: 0,
                width: 1280,
                height: 720,
            },
            ..Default::default()
        };
        let origin = POINT { x: -1800, y: 25 };
        let point = view.content_origin(origin, 1680, 720).unwrap();
        assert_eq!((point.x, point.y), (-1600, 25));
        assert!(view.content_origin(origin, 1280, 720).is_err());
        assert!(view.content_origin(origin, 1680, 721).is_err());
        view.viewport.x = 401;
        assert!(view.content_origin(origin, 1680, 720).is_err());
        view.viewport.x = usize::MAX;
        assert!(view.content_origin(origin, 1680, 720).is_err());
    }

    #[test]
    fn field_bench_shop_and_controls_share_the_cropped_origin() -> anyhow::Result<()> {
        let client = POINT {
            x: -30000,
            y: -30000,
        };
        let rect = |hwnd| -> anyhow::Result<RECT> {
            let mut r = RECT::default();
            unsafe { GetWindowRect(hwnd, &mut r)? };
            Ok(r)
        };
        let dir = tempfile::tempdir()?;
        image::RgbaImage::from_pixel(32, 32, image::Rgba([18, 191, 157, 255]))
            .save(dir.path().join("19-h4558.png"))?;
        let db = serde_json::json!({"set":19,"heroes":[{"id":"4558","name":"凯尔"}]});
        let mut hud = Windows::with_icons(dir.path().to_path_buf());
        let hub = Hub::default();
        hub.configure(&serde_json::json!({"enabled":true}));
        for (cw, ch, x, y) in [
            (1280, 720, 0, 0),
            (1366, 768, 0, 0),
            (1920, 1200, 0, 60),
            (3440, 1440, 440, 0),
            (1920, 1200, 0, 0),
            (3440, 1440, 0, 0),
            (3840, 2160, 0, 0),
        ] {
            let (width, height) = (cw - 2 * x, ch - 2 * y);
            let area = Viewport {
                client: (cw, ch),
                x,
                y,
                width,
                height,
            };
            let (w, h) = (width as i32, height as i32);
            let rail = crate::reader::shop::rail::Rail {
                top: h * 864 / 1000,
                edge: 864,
                clipped: None,
                centers: [343, 449, 555, 661, 767],
            };
            let mut strip = Strip {
                pc: true,
                rail: Some(rail),
                ..Default::default()
            };
            strip.ids[4] = Some("4558".into());
            let serial = hub.publish((1, 2), area, strip, false, 2500);
            hub.targets(
                &serde_json::json!({"serial":serial,"heading":"本轮运营","step":"留钱","season":19,
                "hints":[{"x":261,"y":762,"label":"上场"}],"watchIds":["4558"],
                "targets":[{"id":"4558","price":2,"priority":true}]}),
            );
            let mut v = hub.state.lock().unwrap().view.clone();
            let (col, row) = crate::board_mark::BoardMark::cell(3, 2).unwrap();
            v.plan.hints.push(Hint {
                x: col,
                y: row,
                label: "落位".into(),
                key: true,
                cue: Some(BoardCue::Position),
            });
            let origin = v.content_origin(client, cw as i32, ch as i32)?;
            assert_eq!(
                (origin.x, origin.y),
                (client.x + x as i32, client.y + y as i32)
            );
            hud.at(&v, origin, w, h)?;
            let field = rect(hud.field.hwnd)?;
            let pixels = hud.field.pixels.as_ref().unwrap();
            for (u, t) in [(360, 556), (261, 762)] {
                let dx = origin.x + w * u / 1000 - field.left;
                let dy = origin.y + h * t / 1000 - field.top;
                assert!(pixels
                    .get_pixel_checked(dx as u32, dy as u32)
                    .is_some_and(|p| p[3] > 120));
            }
            let shop = rect(hud.shop.hwnd)?;
            assert_eq!(
                (shop.left, shop.bottom),
                (origin.x + w / 5, origin.y + rail.top)
            );
            let dx = origin.x + w * 767 / 1000 - shop.left;
            let pixels = hud.shop.pixels.as_ref().unwrap();
            assert!((0..pixels.height()).any(|j| pixels.get_pixel(dx as u32, j)[3] > 150));
            // Resizing a live coach moves its handle and portrait targets only.
            for percent in [50, 100, 150] {
                v.position = None;
                v.zoom = glass::Zoom::percent(percent);
                hud.at(&v, origin, w, h)?;
                let a = hud.anchor.unwrap();
                let mascot = a.mascot();
                let grip = rect(hud.button.handle_for_test())?;
                assert_eq!(grip.left + (grip.right - grip.left) / 2, mascot.x);
                assert_eq!(grip.top + (grip.bottom - grip.top) / 2, mascot.y);
                hud.at_pointer(&v, origin, w, h, Some(mascot))?;
                assert!(hud.art.focused);
                let spot = hud.art.spots.first().unwrap();
                let over = POINT {
                    x: a.x + spot.x,
                    y: a.y + spot.y,
                };
                hud.hover_at(over, &db)?;
                assert_eq!(hud.hovered, Some(0));
                let tip = rect(hud.tip.hwnd)?;
                assert!(tip.left >= origin.x && tip.right <= origin.x + w);
                assert!(tip.top >= origin.y && tip.bottom <= origin.y + h);
                let (_, left, top) = hud.last.as_ref().unwrap();
                let target = POINT {
                    x: origin.x + w / 2,
                    y: origin.y + h / 2,
                };
                v.interact(
                    control::Action::Drag {
                        mascot: target,
                        released: true,
                    },
                    *left,
                    *top,
                );
                hud.at(&v, origin, w, h)?;
                let moved = hud.anchor.unwrap().mascot();
                assert_eq!((moved.x, moved.y), (target.x, target.y));
                hud.hover_at(over, &db)?;
                assert!(hud.hovered.is_none());
                assert_eq!(rect(hud.field.hwnd)?, field);
                assert_eq!(rect(hud.shop.hwnd)?, shop);
            }
        }
        Ok(())
    }

    #[test]
    fn native_grip_moves_both_windows_and_restores_opacity() -> anyhow::Result<()> {
        // Same native controls as the desktop check, with no live game required.
        let mut client = Layer::default();
        client.update(-30000, -30000, 8, 8, |_| {})?;
        let mut frame = crate::reader::Frame {
            matched: true,
            width: 2560,
            height: 1440,
            pieces: vec![crate::reader::pieces::Piece {
                x: 382,
                y: 411,
                slot: None,
                star: 1,
                preview: String::new(),
                feature: vec![],
                name: None,
                confidence: 97,
                recovered: false,
                contour_only: false,
                overlap: false,
            }],
            ..Default::default()
        };
        frame.strip.pc = true;
        frame.strip.ids[1] = Some("4558".into());
        frame.strip.ids[2] = Some("2557".into());
        let dir = tempfile::tempdir()?;
        let result = smoke(
            client.hwnd.0 as usize,
            &frame,
            image::RgbaImage::new(2560, 1440),
            dir.path(),
        )?;
        for check in [
            "dragged",
            "toggle",
            "glass",
            "mousePass",
            "hidden",
            "compact",
        ] {
            assert_eq!(result[check], true, "{result}");
        }
        assert!(result["mascot"].as_u64().unwrap() >= 12, "{result}");
        let alpha = &result["alpha"];
        assert_eq!(alpha[0], 255);
        let rim = &result["rimAlpha"];
        assert!((1..255).contains(&rim[0].as_u64().unwrap()));
        assert_eq!(rim[1], 255);
        assert_eq!(rim[2], rim[0]);
        assert_eq!(alpha[1], 255);
        assert_eq!(alpha[2], alpha[0]);
        Ok(())
    }

    #[test]
    fn identical_probe_after_expiry_cannot_revive_a_board_or_late_reply() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true,"detailed":true}));
        let mut strip = Strip::default();
        strip.ids[1] = Some("4558".into());
        let publish = || hud.publish((1, 2), (1366, 768), strip.clone(), false, 2500);
        let serial = publish();
        let old = serde_json::json!({"serial":serial,"title":"五杀摇滚","ai":"拿下凯尔",
            "brief":{"why":"凯尔可以合星"},"targets":[{"id":"4558","name":"凯尔","price":4}],
            "hints":[{"x":261,"y":762,"label":"上场"}]});
        hud.targets(&old);
        assert_eq!(publish(), serial);
        {
            let mut s = hud.state.lock().unwrap();
            assert_eq!(s.view.plan.ai, "拿下凯尔");
            assert_eq!(s.view.plan.hints.len(), 1);
            assert!(s.view.plan.next_fill.is_none());
            s.view.plan.board_mark = Some(crate::board_mark::BoardMark::Shop { id: "4558".into() });
            s.board = Some(tactics::Board::default());
            s.anchors.push(("4558".into(), 261, 762));
            s.until = Some(Instant::now());
        }
        let current = publish();
        assert_ne!(serial, current);
        hud.targets(&old);
        {
            let s = hud.state.lock().unwrap();
            assert_eq!(s.view.plan, Plan::default());
            assert!(s.board.is_none() && s.anchors.is_empty() && s.view.detailed);
        }
        hud.targets(&serde_json::json!({"serial":current,"heading":"核对新棋盘"}));
        assert_eq!(hud.state.lock().unwrap().view.plan.heading, "核对新棋盘");
    }

    #[test]
    fn old_plan_cannot_restore_an_expired_recommendation() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true}));
        let mut strip = Strip::default();
        strip.ids[0] = Some("4558".into());
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 600);
        let old = serde_json::json!({"serial":serial,"title":"五杀摇滚","ai":"拿下凯尔",
            "brief":{"phase":"AI 已复核","why":"凯尔可以合星","next":"买后核对星级"},
            "targets":[{"id":"4558","name":"凯尔","price":4}]});
        hud.targets(&old);
        assert_eq!(hud.state.lock().unwrap().view.plan.ai, "拿下凯尔");
        assert_eq!(
            hud.state.lock().unwrap().view.plan.brief.why,
            "凯尔可以合星"
        );
        strip.ids[0] = None;
        hud.publish((1, 2), (2560, 1440), strip, false, 600);
        hud.targets(&old);
        assert!(hud.state.lock().unwrap().view.plan.ai.is_empty());
        assert_eq!(hud.state.lock().unwrap().view.plan.brief, Brief::default());
        hud.reset();
        hud.targets(&old);
        assert!(hud.state.lock().unwrap().view.plan.title.is_empty());
        hud.configure(&serde_json::json!({"enabled":false}));
        assert!(!hud.fast());
    }
    #[test]
    fn hover_follows_the_plate_without_changing_the_plan() -> anyhow::Result<()> {
        let mut hud = Windows::default();
        let origin = POINT {
            x: -30000,
            y: -30000,
        };
        let mut v = View::default();
        v.strip.pc = true;
        v.plan.heading = "海之歌过渡".into();
        v.plan.step = "攒钱升 7".into();
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            v.width = w as usize;
            v.height = h as usize;
            for detailed in [false, true] {
                v.detailed = detailed;
                for position in [None, Some(glass::Position::from_handle(w, h, w, h, v.zoom))] {
                    v.position = position;
                    hud.at(&v, origin, w, h)?;
                    let a = hud.anchor.unwrap();
                    let idle = hud.top.pixels.as_ref().unwrap().clone();
                    let handle = hud.top.hwnd;
                    let gap = (a.width as u32 / 2, a.mascot_y as u32);
                    assert_eq!(idle.get_pixel(gap.0, gap.1)[3], 255);
                    let rim = (a.width as f32 * 13. / glass::WIDTH).round() as u32;
                    assert!((1..255).contains(&idle.get_pixel(rim, gap.1)[3]));
                    for cursor in [
                        a.mascot(),
                        POINT {
                            x: a.x + a.width / 2,
                            y: a.y + a.height / 2,
                        },
                    ] {
                        hud.at_pointer(&v, origin, w, h, Some(cursor))?;
                        assert!(hud.art.focused);
                        assert_eq!(hud.top.hwnd, handle);
                        assert_eq!(
                            hud.top.pixels.as_ref().unwrap().get_pixel(gap.0, gap.1)[3],
                            255
                        );
                        assert_eq!(
                            hud.top.pixels.as_ref().unwrap().get_pixel(rim, gap.1)[3],
                            255
                        );
                        assert_eq!(hud.last.as_ref().unwrap().0, v);
                    }
                    hud.at_pointer(
                        &v,
                        origin,
                        w,
                        h,
                        Some(POINT {
                            x: a.x + 1,
                            y: a.y + 1,
                        }),
                    )?;
                    assert!(!hud.art.focused);
                    assert_eq!(hud.top.pixels.as_ref().unwrap(), &idle);
                }
            }
        }
        Ok(())
    }
    #[test]
    fn drag_saves_on_release_and_stays_in_the_client() -> anyhow::Result<()> {
        let mut v = View {
            width: 2560,
            height: 1440,
            detailed: true,
            ..Default::default()
        };
        v.strip.pc = true;
        v.plan.heading = "海之歌过渡".into();
        v.plan.step = "攒钱升 7".into();
        let mut windows = Windows::default();
        let pos = POINT {
            x: -30000,
            y: -30000,
        };
        windows.at(&v, pos, 2560, 1440)?;
        let start = windows.anchor.unwrap();
        let hwnd = windows.button.handle_for_test();
        let msg = |message, dx, dy| MSG {
            hwnd,
            message,
            wParam: windows::Win32::Foundation::WPARAM(usize::from(message == WM_MOUSEMOVE)),
            pt: POINT {
                x: start.x + 42 + dx,
                y: start.y + 41 + dy,
            },
            ..Default::default()
        };
        windows.button.handle(&msg(WM_LBUTTONDOWN, 0, 0));
        let action = windows
            .button
            .handle(&msg(WM_MOUSEMOVE, -500, 300))
            .unwrap();
        let mut dragging = v.clone();
        dragging.position = v.interact(action, pos.x, pos.y);
        assert!(v.position.is_none());
        windows.at(&dragging, pos, 2560, 1440)?;
        let a = windows.anchor.unwrap();
        assert_eq!((a.x, a.y), (start.x - 500, start.y + 300));
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(windows.top.hwnd, &mut rect)?;
        }
        assert_eq!((rect.left, rect.top), (a.x, a.y));
        assert!(windows.button.pressed());
        let release = windows
            .button
            .handle(&msg(WM_LBUTTONUP, 4000, 3000))
            .unwrap();
        v.interact(release, pos.x, pos.y);
        assert!(v.detailed && v.position.is_some() && !windows.button.pressed());
        let hub = Hub::default();
        hub.configure(&serde_json::json!({"enabled":true,"detailed":true,"position":v.position}));
        hub.reset();
        assert_eq!(hub.state.lock().unwrap().view.position, v.position);
        for (w, h) in [(2560, 1440), (1920, 1080), (1280, 720)] {
            v.width = w;
            v.height = h;
            for detailed in [true, false] {
                v.detailed = detailed;
                windows.at(&v, pos, w as i32, h as i32)?;
                let a = windows.anchor.unwrap();
                assert_eq!(a.x + a.width, pos.x + w as i32);
                assert_eq!(a.y + a.height, pos.y + h as i32);
                assert_eq!(
                    a.y + a.mascot_y,
                    pos.y + h as i32
                        - ((glass::HEIGHT * glass::scale(w as i32, (h as i32 / 63).clamp(13, 32)))
                            .round() as i32
                            + 1)
                            / 2
                );
            }
        }
        // The original screen point no longer belongs to the handle.
        windows.button.handle(&msg(WM_LBUTTONDOWN, 0, 0));
        assert!(!windows.button.pressed());
        let current = windows.anchor.unwrap().mascot();
        let msg = |message, dx, dy| MSG {
            pt: POINT {
                x: current.x + dx,
                y: current.y + dy,
            },
            ..msg(message, 0, 0)
        };
        windows.button.handle(&msg(WM_LBUTTONDOWN, 0, 0));
        assert!(matches!(
            windows.button.handle(&msg(WM_LBUTTONUP, 2, 1)),
            Some(control::Action::Toggle)
        ));
        windows.button.handle(&msg(WM_LBUTTONDOWN, 0, 0));
        windows.button.handle(&msg(WM_MOUSEMOVE, 100, 0));
        assert!(matches!(
            windows.button.handle(&msg(WM_LBUTTONUP, 0, 0)),
            Some(control::Action::Drag { released: true, .. })
        ));
        let reset = windows.button.handle(&msg(WM_RBUTTONDOWN, 0, 0)).unwrap();
        v.interact(reset, pos.x, pos.y);
        assert!(v.position.is_none());
        windows.button.handle(&msg(WM_LBUTTONDOWN, 0, 0));
        windows.hide();
        assert!(!windows.button.pressed());
        Ok(())
    }
    #[test]
    fn mode_changes_use_the_same_plan_and_mascot() -> anyhow::Result<()> {
        let hub = Hub::default();
        hub.configure(&serde_json::json!({"enabled":true}));
        let serial = hub.publish((1, 2), (2560, 1440), Strip::default(), false, 1200);
        hub.targets(&serde_json::json!({"serial":serial,"title":"阵容","heading":"海之歌过渡","step":"先攒钱",
            "watchIds":["2551","2551","9999"],"targets":[{"id":"2551","name":"艾希","price":2,"recruit":false}]}));
        let before = hub.state.lock().unwrap().view.clone();
        assert_eq!(before.plan.watch_ids, ["2551"]);
        assert!(!before.detailed);
        let mut windows = Windows::default();
        let origin = POINT {
            x: -30000,
            y: -30000,
        };
        windows.at(&before, origin, 2560, 1440)?;
        let handle = windows.top.hwnd;
        let expanded = windows.anchor.unwrap();
        let mascot = windows.button.handle_for_test();
        assert!(!mascot.0.is_null());
        let click = |message| MSG {
            hwnd: mascot,
            message,
            pt: expanded.mascot(),
            ..Default::default()
        };
        assert!(windows.button.handle(&click(WM_LBUTTONUP)).is_none());
        assert!(windows.button.handle(&click(WM_LBUTTONDOWN)).is_none());
        assert!(matches!(
            windows.button.handle(&click(WM_LBUTTONUP)),
            Some(control::Action::Toggle)
        ));
        for detailed in [true, false, true] {
            assert!(!hub.configure(&serde_json::json!({"enabled":true,"detailed":detailed})));
            let state = hub.state.lock().unwrap();
            assert_eq!(state.serial, serial);
            assert_eq!(state.view.plan, before.plan);
            windows.at(&state.view, origin, 2560, 1440)?;
            let a = windows.anchor.unwrap();
            assert_eq!(
                a.height,
                (state.view.panel_height() * glass::scale(2560, 22)).round() as i32
            );
            assert_eq!(windows.top.hwnd, handle);
            assert_eq!(windows.button.handle_for_test(), mascot);
            assert!(windows
                .top
                .pixels
                .as_ref()
                .unwrap()
                .enumerate_pixels()
                .any(|(x, _, px)| x > 80 && px[1] > 160));
            let mut bounds = RECT::default();
            unsafe { GetWindowRect(mascot, &mut bounds)? };
            let center = bounds.top + (bounds.bottom - bounds.top) / 2;
            assert_eq!(center, a.y + a.mascot_y);
            assert_eq!(center, expanded.y + expanded.mascot_y);
        }
        windows.hide();
        assert!(!unsafe { IsWindowVisible(mascot) }.as_bool());
        assert!(windows.button.handle(&click(WM_LBUTTONDOWN)).is_none());
        assert!(windows.button.handle(&click(WM_LBUTTONUP)).is_none());
        Ok(())
    }
    #[test]
    fn local_strip_needs_a_current_board_and_yields_to_the_coach() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let serial = hud.publish((1, 2), (2560, 1440), Strip::default(), false, 2500);
        let mut f = crate::reader::Frame {
            matched: true,
            scout: true,
            ..Default::default()
        };
        f.economy.level = Some(8);
        f.economy.xp = Some([28, 68]);
        hud.prime(serial, &f, None);
        assert!(hud.state.lock().unwrap().view.plan.heading.is_empty());
        f.scout = false;
        hud.prime(serial, &f, None);
        assert_eq!(
            hud.state.lock().unwrap().view.plan.step,
            "8 级 · 升级还差 40 经验"
        );
        hud.targets(&serde_json::json!({"serial":serial,"title":"已选择","step":"攒钱升 9"}));
        hud.prime(serial, &f, None);
        assert_eq!(hud.state.lock().unwrap().view.plan.step, "攒钱升 9");
        hud.reset();
        hud.prime(serial, &f, None);
        assert!(hud.state.lock().unwrap().view.plan.heading.is_empty());
    }
    #[test]
    fn board_tool_checks_cells_anchors_and_movement() -> anyhow::Result<()> {
        use serde_json::json;
        let hud = Hub::default();
        hud.configure(&json!({"enabled":true}));
        let serial = hud.publish((1, 2), (2560, 1440), Strip::default(), false, 2500);
        let unit = |id: &str, slot: Option<usize>, x, y| crate::reader::pieces::Piece {
            name: Some(id.into()),
            slot,
            x,
            y,
            star: 1,
            confidence: 98,
            preview: String::new(),
            feature: vec![],
            recovered: false,
            contour_only: false,
            overlap: false,
        };
        let mut f = crate::reader::Frame {
            matched: true,
            round: Some("4-2".into()),
            units: vec!["4558".into(), "4569".into()],
            items: vec!["2010".into()],
            pieces: vec![
                unit("4558", None, 382, 411),
                unit("4569", Some(0), 254, 655),
            ],
            ..Default::default()
        };
        f.economy.level = Some(1);
        assert_eq!(hud.prime(serial, &f, None), serial);
        let mut p = json!({"serial":serial,"round":"4-2","ai":"先留钱，不刷新","markName":"凯尔",
            "mark":{"kind":"position","id":"4558","row":4,"col":1}});
        let hints = || hud.state.lock().unwrap().view.plan.hints.clone();
        hud.targets(&p);
        assert_eq!((hints()[0].x, hints()[0].y), (319, 621));
        let view = || hud.state.lock().unwrap().view.clone();
        let mut windows = Windows::default();
        let pos = POINT {
            x: -30000,
            y: -30000,
        };
        let shown = view();
        windows.at(&shown, pos, 2560, 1440)?;
        assert_eq!(display_log(&shown)["boardMark"], p["mark"]);
        assert!(unsafe { IsWindowVisible(windows.field.hwnd) }.as_bool());
        assert!(windows
            .field
            .pixels
            .as_ref()
            .unwrap()
            .pixels()
            .any(|px| px[3] > 160));
        p["mark"]["row"] = json!(5);
        hud.targets(&p);
        assert!(hints().is_empty());
        windows.at(&view(), pos, 2560, 1440)?;
        assert!(!unsafe { IsWindowVisible(windows.field.hwnd) }.as_bool());
        assert!(display_log(&view())["boardMark"].is_null());
        p["mark"] = json!({"kind":"equip","id":"4558","item":"2010"});
        hud.targets(&p);
        assert!(hints().is_empty());
        p["hud"] = json!({"gear":[{"to":"4558","mode":"give","item":"2010"}]});
        hud.targets(&p);
        assert_eq!(display_log(&view())["boardMark"], p["mark"]);
        assert_eq!(hints()[0].cue, Some(BoardCue::Equip("2010".into())));
        assert_eq!((hints()[0].x, hints()[0].y), (382, 520));
        p["mark"] = json!({"kind":"deploy","id":"4569","off":"4558"});
        p["hud"] = json!({"change":{"add":"4569","off":"4558","slot":1}});
        let db = json!({"set":19,"heroes":[{"id":"4558","name":"凯尔"},{"id":"4569","name":"测试替补"}]});
        p["season"] = json!(19);
        p["markName"] = json!("测试替补");
        hud.apply_targets(&p, &db);
        assert!(hints().is_empty(), "不能给留钱动作配上换人箭头");
        p["ai"] = json!("下凯尔，上测试替补");
        hud.apply_targets(&p, &db);
        assert_eq!(
            hints().iter().map(|h| h.label.as_str()).collect::<Vec<_>>(),
            ["换下", "上场 1"]
        );
        assert_eq!(display_log(&view())["boardMark"], p["mark"]);
        f.pieces[0].x += 3;
        assert_eq!(serial, hud.prime(serial, &f, None));
        f.pieces[0].x += 60;
        let next = hud.prime(serial, &f, None);
        assert_ne!(serial, next);
        hud.apply_targets(&p, &db);
        assert!(hints().is_empty());
        assert!(display_log(&view())["boardMark"].is_null());
        p["serial"] = json!(next);
        hud.apply_targets(&p, &db);
        assert_eq!(hints()[0].x, 445);
        hud.publish((1, 2), (2560, 1440), Strip::default(), true, 2500);
        hud.apply_targets(&p, &db);
        assert!(hints().is_empty());
        assert!(display_log(&view())["boardMark"].is_null());
        windows.hide();
        Ok(())
    }
    #[test]
    fn next_level_preview_is_conditional_and_expires_on_movement() -> anyhow::Result<()> {
        use serde_json::json;
        let hud = Hub::default();
        hud.configure(&json!({"enabled":true}));
        let strip = Strip {
            gold: Some(40),
            pc: true,
            ..Strip::default()
        };
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 2500);
        let unit = |id: &str, slot, x, y| crate::reader::pieces::Piece {
            name: Some(id.into()),
            slot,
            x,
            y,
            star: 1,
            confidence: 97,
            preview: String::new(),
            feature: vec![],
            recovered: false,
            contour_only: false,
            overlap: false,
        };
        let mut f = crate::reader::Frame {
            matched: true,
            round: Some("2-3".into()),
            units: ["1554", "1555", "1556", "1557", "1558", "4569"]
                .map(str::to_string)
                .to_vec(),
            pieces: vec![
                unit("1554", None, 319, 512),
                unit("1555", None, 384, 512),
                unit("1556", None, 449, 512),
                unit("1557", None, 514, 512),
                unit("1558", None, 579, 512),
                unit("4569", Some(2), 380, 655),
            ],
            ..Default::default()
        };
        f.economy.level = Some(5);
        f.economy.xp = Some([2, 20]);
        assert_eq!(hud.prime(serial, &f, None), serial);
        let db = json!({"set":19,"heroes":[{"id":"4569","name":"测试替补"}]});
        let mut p = json!({"serial":serial,"round":"2-3","season":19,"title":"过渡阵容",
            "step":"3连胜 · 先存到50金","fieldMarks":true,
            "hud":{"pace":{"kind":"plan","round":"2-5","level":6,"mode":"push","fill":"4569"}},
            "nextFill":{"id":"4569","slot":3,"star":1,"level":6,"row":4,"col":6}});
        let read = |v: &Value| {
            hud.apply_targets(v, &db);
            hud.state.lock().unwrap().view.clone()
        };
        let shown = read(&p);
        assert!(shown.plan.next_fill.is_some());
        assert!(shown.plan.hints.is_empty() && shown.plan.board_mark.is_none());
        assert!(shown.plan.tactics.change.is_none());
        assert!(matches!(
            shown.plan.tactics.pace,
            Some(tactics::Pace::Plan { .. })
        ));
        // A projected card and position are never deployment permission.
        p["deployCell"] = json!({"id":"4569","slot":3,"star":1,"row":4,"col":6});
        assert!(read(&p).plan.hints.is_empty());
        for (key, value) in [
            ("star", json!(2)),
            ("slot", json!(1)),
            ("level", json!(9)),
            ("id", json!("1554")),
        ] {
            let mut invalid = p.clone();
            invalid["nextFill"][key] = value;
            let v = read(&invalid);
            assert!(v.plan.hints.is_empty() && v.plan.tactics.pace.is_none());
        }
        p["fieldMarks"] = json!(false);
        let title_only = read(&p);
        assert!(title_only.plan.hints.is_empty() && title_only.plan.tactics.pace.is_some());
        p["fieldMarks"] = json!(true);
        p["ai"] = json!("先留钱，不刷新");
        p["mark"] = json!({"kind":"position","id":"1554","row":1,"col":2});
        p["markName"] = json!("主力");
        let priority = read(&p);
        assert!(priority.plan.board_mark.is_some());
        assert_eq!(priority.plan.hints.len(), 2);
        assert_eq!(priority.plan.hints[0].label, "主力");
        assert_eq!(priority.plan.hints[0].cue, Some(BoardCue::Position));
        assert_eq!(priority.plan.hints[1].cue, Some(BoardCue::Origin));
        assert!(!priority.plan.hints.iter().any(|h| h.label == "补位"));
        p["mark"] = Value::Null;
        p["ai"] = Value::Null;
        assert!(read(&p).plan.hints.is_empty());
        f.pieces[5].x += 58;
        let moved = hud.prime(serial, &f, None);
        assert_ne!(serial, moved);
        let stale = read(&p);
        assert!(stale.plan.hints.is_empty() && stale.plan.tactics.pace.is_none());
        f.pieces[5].slot = Some(3);
        p["serial"] = json!(hud.prime(moved, &f, None));
        assert!(read(&p).plan.tactics.pace.is_none());
        p["nextFill"]["slot"] = json!(4);
        assert!(read(&p).plan.next_fill.is_some());
        hud.state.lock().unwrap().until = Some(Instant::now());
        let fresh = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 2500);
        assert!(read(&p).plan.next_fill.is_none());
        p["serial"] = json!(hud.prime(fresh, &f, None));
        assert!(read(&p).plan.next_fill.is_some());
        f.scout = true;
        let scout = hud.prime(p["serial"].as_u64().unwrap(), &f, None);
        assert!(read(&p).plan.next_fill.is_none());
        f.scout = false;
        p["serial"] = json!(hud.prime(scout, &f, None));
        assert!(read(&p).plan.next_fill.is_some());
        let mut duplicate = f.clone();
        duplicate.pieces.push(unit("4569", Some(4), 496, 655));
        p["serial"] = json!(hud.prime(p["serial"].as_u64().unwrap(), &duplicate, None));
        assert!(read(&p).plan.next_fill.is_none());
        f.pieces[0].confidence = 20;
        p["serial"] = json!(hud.prime(p["serial"].as_u64().unwrap(), &f, None));
        assert!(read(&p).plan.next_fill.is_none());
        f.pieces[0].confidence = 97;
        p["serial"] = json!(hud.prime(p["serial"].as_u64().unwrap(), &f, None));
        p["nextFill"] = Value::Null;
        p["hud"] = json!({"change":{"add":"4569","off":"","slot":4}});
        p["deployCell"]["slot"] = json!(4);
        p["step"] = json!("有空位上测试替补");
        assert!(read(&p).plan.hints.is_empty());
        f.economy.level = Some(6);
        p["serial"] = json!(hud.prime(p["serial"].as_u64().unwrap(), &f, None));
        let shown = read(&p);
        assert_eq!(
            shown
                .plan
                .hints
                .iter()
                .map(|h| (h.label.as_str(), h.x, h.y))
                .collect::<Vec<_>>(),
            [("上场 4", 438, 763), ("补位", 644, 621)]
        );
        assert!(shown.plan.board_mark.is_none());
        let mut windows = Windows::default();
        windows.at(
            &shown,
            POINT {
                x: -30000,
                y: -30000,
            },
            2560,
            1440,
        )?;
        assert!(windows
            .field
            .pixels
            .as_ref()
            .unwrap()
            .pixels()
            .any(|p| p[3] > 160));
        assert!(windows
            .top
            .pixels
            .as_ref()
            .unwrap()
            .pixels()
            .any(|p| p[3] > 160));
        windows.hide();
        for (key, value) in [
            ("slot", json!(3)),
            ("star", json!(2)),
            ("id", json!("1554")),
        ] {
            let mut bad = p.clone();
            bad["deployCell"][key] = value;
            assert!(read(&bad).plan.hints.is_empty());
        }
        for col in [0, 1, 8] {
            let mut bad = p.clone();
            bad["deployCell"]["col"] = json!(col);
            let plan = read(&bad).plan;
            assert_eq!(plan.hints.len(), 1);
            assert_eq!(plan.hints[0].cue, Some(BoardCue::Deploy));
        }
        p["fieldMarks"] = json!(false);
        assert!(read(&p).plan.hints.is_empty());
        p["fieldMarks"] = json!(true);
        f.pieces.push(unit("1554", None, 644, 512));
        p["serial"] = json!(hud.prime(p["serial"].as_u64().unwrap(), &f, None));
        assert!(read(&p).plan.hints.is_empty());
        p["serial"] = json!(hud.publish((1, 2), (2560, 1440), strip, true, 2500));
        let fighting = read(&p);
        assert!(fighting.plan.hints.is_empty() && fighting.plan.tactics.pace.is_none());
        Ok(())
    }
    #[test]
    fn insight_requires_a_current_checked_pace_and_yields_to_actions() {
        use serde_json::json;
        let hud = Hub::default();
        hud.configure(&json!({"enabled":true}));
        let db = json!({"set":19,"heroes":[{"id":"4569","name":"约里克","price":4}]});
        let mut f = crate::reader::Frame {
            matched: true,
            round: Some("6-1".into()),
            ..Default::default()
        };
        f.economy.level = Some(8);
        f.economy.gold = Some(58);
        f.economy.hp = Some(44);
        f.economy.timer = Some(12);
        f.strip.gold = f.economy.gold;
        f.strip.ids = ["1558", "1551", "3558", "3555", "3563"].map(|s| Some(s.into()));
        let publish = |f: &crate::reader::Frame| {
            hud.publish((1, 2), (2560, 1440), f.strip.clone(), f.combat, 25_000)
        };
        let serial = hud.prime(publish(&f), &f, None);
        let mut message = json!({
            "serial":serial,"manual":false,"season":19,"round":"6-1",
            "title":"当前阵容","heading":"已锁定 · 当前阵容",
            "brief":{"insight":"先空刷再升会少 1 金利息"},
            "step":"这轮留钱","hud":{"pace":{"kind":"hold"}}
        });
        let read = |msg: &Value| {
            hud.apply_targets(msg, &db);
            hud.state.lock().unwrap().view.plan.clone()
        };
        assert_eq!(read(&message).brief.insight, "先空刷再升会少 1 金利息");
        for (key, value) in [
            ("manual", json!(true)),
            ("rolling", json!(true)),
            ("transfer", json!(true)),
            ("missionId", json!("7552")),
            ("shopHero", json!("4569")),
            ("unlock", json!({"kind":"assist"})),
            ("mark", json!({"kind":"position"})),
            ("deployCell", json!({"id":"4569"})),
            ("round", json!("5-7")),
            ("season", json!(18)),
            ("hud", Value::Null),
            (
                "hud",
                json!({"pace":{"kind":"hold"},"gear":[{"item":"2010","to":"4569","mode":"save"}]}),
            ),
            ("brief", json!({"insight":"一".repeat(19)})),
            ("brief", json!({"insight":"A".repeat(27)})),
            ("brief", json!({"insight":"假设\n拿牌"})),
        ] {
            let mut invalid = message.clone();
            invalid[key] = value;
            assert!(read(&invalid).brief.insight.is_empty(), "{key}");
        }
        let mut roll = message.clone();
        roll["hud"] = json!({"pace":{"kind":"roll","id":"4569","max":2,"keep":54,"star":0}});
        roll["rollScope"] = json!("live");
        roll["targets"] = json!([{"id":"4569","name":"约里克","price":4,"recruit":true}]);
        let shown = read(&roll);
        assert_eq!(shown.banner, "找约里克 · 预留 4 金");
        assert!(!shown.brief.insight.is_empty());
        roll["hud"]["pace"]["keep"] = json!(50);
        assert!(read(&roll).brief.insight.is_empty());
        assert!(!read(&message).brief.insight.is_empty());
        f.strip.ids.swap(0, 1);
        let next = publish(&f);
        assert_ne!(serial, next);
        assert!(read(&message).brief.insight.is_empty());
        message["serial"] = json!(next);
        assert!(read(&message).brief.insight.is_empty(), "快读不能授权判断");
        message["serial"] = json!(hud.prime(next, &f, None));
        assert!(!read(&message).brief.insight.is_empty());
        f.economy.timer = Some(4);
        message["serial"] = json!(hud.prime(publish(&f), &f, None));
        let late = read(&message);
        assert!(matches!(late.tactics.pace, Some(tactics::Pace::Hold)));
        assert!(late.brief.insight.is_empty());
        f.economy.timer = Some(12);
        message["serial"] = json!(hud.prime(publish(&f), &f, None));
        assert!(!read(&message).brief.insight.is_empty());
        f.combat = true;
        publish(&f);
        assert!(read(&message).brief.insight.is_empty());
        f.combat = false;
        message["serial"] = json!(hud.prime(publish(&f), &f, None));
        assert!(!read(&message).brief.insight.is_empty());
        hud.state.lock().unwrap().until = Some(Instant::now());
        assert!(read(&message).brief.insight.is_empty());
        publish(&f);
        assert!(read(&message).brief.insight.is_empty());
    }

    #[test]
    fn selected_investment_protects_eighty_even_when_the_shop_changes() {
        use serde_json::json;
        let hud = Hub::default();
        hud.configure(&json!({"enabled":true}));
        let mut strip = Strip {
            pc: true,
            gold: Some(79),
            ..Strip::default()
        };
        strip.ids[1] = Some("4558".into());
        let publish = |s: &Strip| hud.publish((1, 2), (2560, 1440), s.clone(), false, 1200);
        let serial = publish(&strip);
        let mut f = crate::reader::Frame {
            matched: true,
            round: Some("2-3".into()),
            ..Default::default()
        };
        f.economy.level = Some(5);
        hud.prime(serial, &f, None);
        let db = json!({"set":19,"hex":{"30009":"投资++","1713":"对冲基金"}});
        let mut msg = json!({"serial":serial,"title":"阵容","heading":"已锁定","round":"2-3","season":19,
            "augments":["30009"],"step":"先存到80金","hud":{"pace":{"kind":"bank","at":80}},
            "targets":[{"id":"4558","price":4,"name":"凯尔","recruit":true}]});
        let plan = || hud.state.lock().unwrap().view.plan.clone();
        hud.apply_targets(&msg, &db);
        assert!(matches!(
            plan().tactics.pace,
            Some(tactics::Pace::Bank { at: 80 })
        ));
        msg["shopHero"] = json!("4558");
        msg["ai"] = json!("拿下凯尔 · 4 金");
        hud.apply_targets(&msg, &db);
        assert!(!plan().focus.offer.unwrap().buy);
        for (gold, buy) in [(80, false), (83, false), (84, false)] {
            strip.gold = Some(gold);
            publish(&strip);
            assert_eq!(plan().focus.offer.unwrap().buy, buy);
        }
        msg["serial"] = json!(publish(&strip));
        hud.apply_targets(&msg, &db);
        assert!(
            plan().focus.offer.unwrap().buy,
            "整盘复核后可用 80 金以上的余额"
        );
        msg["augments"] = json!(["1713"]);
        hud.apply_targets(&msg, &db);
        strip.gold = Some(81);
        publish(&strip);
        assert!(
            !plan().focus.offer.unwrap().buy,
            "对冲基金快读不能越过 80 金利息档"
        );
    }
    #[test]
    fn a_new_health_streak_or_augment_reading_retires_the_explanation() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut frame = crate::reader::Frame {
            matched: true,
            streak: Some(3),
            ..Default::default()
        };
        frame.economy.hp = Some(88);
        let mut serial = hud.publish((1, 2), (2560, 1440), Strip::default(), false, 2500);
        assert_eq!(hud.prime(serial, &frame, None), serial);
        for change in 0..4 {
            let reply = serde_json::json!({"serial":serial,"heading":"本轮","title":"当前阵容",
                "brief":{"why":"先观察一轮","scene":"5 级 · 88 血 · 3 连胜"}});
            hud.targets(&reply);
            assert!(!hud.state.lock().unwrap().view.plan.brief.why.is_empty());
            match change {
                0 => frame.economy.hp = Some(80),
                1 => frame.streak = Some(-1),
                2 => frame.picked.push("投资++".into()),
                _ => frame.augment_icons.push(vec!["123".into()]),
            }
            let next = hud.prime(serial, &frame, None);
            assert_ne!(serial, next);
            hud.targets(&reply);
            assert_eq!(hud.state.lock().unwrap().view.plan.brief, Brief::default());
            serial = next;
        }
    }

    #[test]
    fn same_shop_board_changes_expire_arrows_and_late_replies() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let strip = Strip {
            gold: Some(62),
            ..Strip::default()
        };
        let serial = hud.publish((1, 2), (2560, 1440), strip, false, 2500);
        let mut f = crate::reader::Frame {
            matched: true,
            ..Default::default()
        };
        f.economy.level = Some(8);
        let reply = serde_json::json!({"serial":serial,"title":"当前阵容","heading":"本轮",
            "hud":{"pace":{"kind":"roll","id":"4558","max":4,"keep":54,"star":2}},
            "targets":[{"id":"4558","price":4,"recruit":true}]});
        assert_eq!(hud.prime(serial, &f, None), serial);
        hud.targets(&reply);
        assert!(hud.state.lock().unwrap().view.plan.tactics.pace.is_some());
        assert_eq!(hud.prime(serial, &f, None), serial);
        f.items.push("2028".into());
        assert_ne!(hud.prime(serial, &f, None), serial);
        hud.targets(&reply);
        assert!(hud.state.lock().unwrap().view.plan.tactics.pace.is_none());
    }
    #[test]
    fn fast_shop_summarizes_the_current_slot_without_reusing_old_actions() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut strip = Strip {
            pc: true,
            gold: Some(2),
            ..Default::default()
        };
        let publish = |strip: &Strip| hud.publish((1, 2), (2560, 1440), strip.clone(), false, 1100);
        let serial = publish(&strip);
        let targets = serde_json::json!({"serial":serial,"title":"阵容","heading":"解锁组","ai":"旧动作",
            "targets":[{"id":"3558","price":3,"name":"奎桑提","priority":true,"recruit":true},{"id":"1562","price":1,"name":"芸阿娜","recruit":true}]});
        hud.targets(&targets);
        let plan = || hud.state.lock().unwrap().view.plan.clone();
        strip.ids[2] = Some("3558".into());
        publish(&strip);
        assert_eq!(plan().step, "奎桑提");
        assert_eq!(
            plan().focus.offer.unwrap(),
            Offer {
                slots: 4,
                buy: false
            }
        );
        strip.ids[4] = Some("1562".into());
        publish(&strip);
        assert_eq!(plan().step, "芸阿娜", "无本轮计划时只提醒来牌");
        assert_eq!(plan().focus.portrait, "1562");
        assert_eq!(plan().focus.offer.unwrap().slots, 16);
        strip.gold = Some(21);
        strip.ids[3] = Some("3558".into());
        publish(&strip);
        assert_eq!(plan().step, "奎桑提");
        assert_eq!(
            plan().focus.offer.unwrap(),
            Offer {
                slots: 12,
                buy: false
            }
        );
        strip.gold = None;
        publish(&strip);
        assert!(!plan().focus.offer.unwrap().buy);
        assert!(!plan().step.starts_with('拿'));
        strip.ids.fill(None);
        publish(&strip);
        hud.targets(&targets);
        assert!(plan().step.is_empty() && plan().ai.is_empty());
        assert_eq!(plan().focus, Focus::default());
    }
    #[test]
    fn full_read_uses_the_selected_offer_and_rejects_a_vanished_slot() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut strip = Strip {
            pc: true,
            gold: Some(60),
            ..Default::default()
        };
        strip.ids[0] = Some("3558".into());
        strip.ids[3] = Some("5564".into());
        strip.ids[4] = Some("5564".into());
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 1200);
        let mut msg = serde_json::json!({"serial":serial,"title":"卡奇丽95","heading":"已锁定 · 卡奇丽95",
            "season":19,"shopHero":"5564","ai":"拿下崔斯特 · 5 金","targets":[
            {"id":"3558","name":"奎桑提","price":3,"priority":true},
            {"id":"5564","name":"崔斯特","price":5,"recruit":true}]});
        let plan = || hud.state.lock().unwrap().view.plan.clone();
        hud.targets(&msg);
        assert_eq!(plan().step, "拿崔斯特");
        assert_eq!(plan().focus.offer.unwrap().slots, 0b11000);
        strip.ids[3] = None;
        strip.ids[4] = None;
        msg["serial"] = hud.publish((1, 2), (2560, 1440), strip, false, 1200).into();
        // A watched unit alone never becomes a buy recommendation.
        assert_eq!(plan().step, "奎桑提");
        assert!(!plan().focus.offer.unwrap().buy);
        hud.targets(&msg);
        assert!(plan().step.is_empty() && plan().ai.is_empty() && plan().focus.offer.is_none());
    }
    fn test_progress(n: u32) -> mission::Progress {
        mission::Progress {
            id: "7552".into(),
            name: "史密奇".into(),
            value: n,
            target: 9,
            unit: "个羁绊",
            panel: false,
            multipart: false,
            level: None,
        }
    }
    #[test]
    fn coach_plate_keeps_only_the_watch_list_across_a_shop_change() -> anyhow::Result<()> {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true}));
        let mut strip = Strip {
            pc: true,
            ..Default::default()
        };
        strip.ids[0] = Some("3558".into());
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 2650);
        let heading = "史密奇 · 凑齐羁绊";
        let msg = serde_json::json!({"serial":serial,"title":"解锁过渡","heading":heading,"transfer":true,"portrait":"3558","season":19,
            "step":"上奎桑提，补心之钢","ai":"拿下奎桑提 · 3 金","watch":"留意 · 奎桑提、布隆",
            "hints":[{"x":465,"y":726,"label":"上场"}]});
        hud.targets(&msg);
        hud.state.lock().unwrap().view.plan.progress = Some(test_progress(8));
        for refreshed in [false, true] {
            if refreshed {
                strip.ids[0] = None;
                hud.publish((1, 2), (2560, 1440), strip.clone(), false, 1300);
                hud.targets(&msg);
            }
            let v = hud.state.lock().unwrap().view.clone();
            assert_eq!(v.plan.heading, heading);
            assert_eq!(v.plan.progress, Some(test_progress(8)));
            assert_eq!(v.plan.ai.is_empty(), refreshed);
            assert_eq!(v.plan.focus.portrait, if refreshed { "" } else { "3558" });
            assert_eq!(v.plan.transfer, !refreshed);
            assert_eq!(v.plan.step.is_empty(), refreshed);
            assert_eq!(v.plan.hints.is_empty(), refreshed);
            assert!(v.plan.watch.starts_with("留意"));
            let plate = Caption::new(&v, 2560, 22).unwrap();
            assert_eq!((plate.width, plate.height), (401, 106));
            let mut canvas = Canvas::new(plate.width, plate.height)?;
            plate.paint(&mut canvas, &v, &mut wing::Art::default(), false);
        }
        hud.publish((2, 3), (2560, 1440), strip, false, 1300);
        assert!(hud.state.lock().unwrap().view.plan.heading.is_empty());
        Ok(())
    }
    #[test]
    fn current_task_preserves_source_and_renders_changes_at_game_scale() -> anyhow::Result<()> {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let mut v = View::default();
            v.strip.pc = true;
            v.plan.heading = "史密奇 · 8 级 → 9 级".into();
            v.plan.progress = Some(test_progress(6));
            v.plan.step = "下吉格斯，上梅尔".into();
            v.plan.transfer = true;
            let render = |v: &View| -> anyhow::Result<_> {
                let cap = Caption::new(v, w, (h / 63).clamp(13, 32)).unwrap();
                assert!(cap.width <= w * 22 / 100 && cap.height <= h / 10);
                let mut c = Canvas::new(cap.width, cap.height)?;
                cap.paint(&mut c, v, &mut wing::Art::default(), false);
                Ok(c.image())
            };
            let six = render(&v)?;
            assert_eq!(six.get_pixel(0, 0)[3], 0);
            assert!(six.pixels().any(|p| p.0 == [170, 247, 220, 255]));
            v.plan.progress = Some(test_progress(7));
            let seven = render(&v)?;
            v.plan.progress.as_mut().unwrap().panel = true;
            assert_ne!(seven, render(&v)?);
            assert_eq!(six.dimensions(), seven.dimensions());
            assert_ne!(six, seven);
            v.plan.heading = "史密奇 · 等结算".into();
            v.plan.progress = Some(test_progress(9));
            v.plan.progress.as_mut().unwrap().panel = true;
            v.plan.transfer = false;
            v.plan.step = "保持阵容打一轮，留 5 金".into();
            let full = render(&v)?;
            assert!(!full.pixels().any(|p| p.0 == [170, 247, 220, 255]));
            v.plan.heading = "已锁定 · 很长的自定义阵容标题用于检查截断边界".into();
            v.plan.progress = None;
            v.plan.ai = "下轮先上前排，核对任务栏进度和剩余金币，然后按商店实际来牌补齐羁绊".into();
            let _ = render(&v)?;
        }
        Ok(())
    }

    #[test]
    fn toggling_overlay_requires_current_targets_and_preserves_slow_mode() {
        let hud = Hub::default();
        let on = serde_json::json!({"enabled":true,"fast":false});
        assert!(hud.configure(&on));
        let publish = || hud.publish((1, 2), (2560, 1440), Strip::default(), false, 900);
        let serial = publish();
        let old = serde_json::json!({"serial":serial,"title":"五杀摇滚","step":"先买凯尔"});
        hud.targets(&old);
        assert!(!hud.configure(&on));
        assert_eq!(hud.state.lock().unwrap().view.plan.step, "先买凯尔");
        assert!(!hud.configure(&serde_json::json!({"enabled":false,"fast":false})));
        hud.targets(&old);
        {
            let s = hud.state.lock().unwrap();
            assert!(s.until.is_none() && s.board.is_none() && s.anchors.is_empty());
            assert_eq!(s.view.plan, Plan::default());
        }
        publish();
        assert!(hud.state.lock().unwrap().until.is_none());
        assert!(hud.configure(&on));
        assert!(!hud.fast());
        hud.targets(&old);
        assert!(hud.state.lock().unwrap().view.plan.title.is_empty());
        let fresh = publish();
        assert_ne!(fresh, serial);
        hud.targets(&serde_json::json!({"serial":fresh,"title":"五杀摇滚","step":"留金币"}));
        assert_eq!(hud.state.lock().unwrap().view.plan.step, "留金币");
    }
    #[test]
    fn draw_during_shop_transition() -> anyhow::Result<()> {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true}));
        let mut strip = Strip::default();
        let mut last = 0;
        assert_eq!(label("  ", 22., Face::Action, 500.).width(), 0.);
        for i in 0..100 {
            strip.ids[1] = if i % 2 == 0 {
                Some("4558".into())
            } else {
                None
            };
            let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 800);
            if i != 0 {
                hud.targets(&serde_json::json!({"serial":last,"title":"旧计划","step":"过期"}));
                let pending = hud.state.lock().unwrap().view.clone();
                assert_eq!(pending.plan.title, "五杀摇滚");
                assert!(pending.plan.ai.is_empty() && pending.plan.step.is_empty());
                assert_eq!(Caption::new(&pending, 2560, 22).unwrap().width, 401);
            }
            hud.targets(&serde_json::json!({"serial":serial,"title":"五杀摇滚","step":"补前排","ai":"拿凯尔"}));
            let ready = hud.state.lock().unwrap().view.clone();
            let caption = Caption::new(&ready, 2560, 22).unwrap();
            assert_eq!((caption.width, caption.height), (401, 106));
            let mut c = Canvas::new(caption.width, caption.height)?;
            caption.paint(&mut c, &ready, &mut wing::Art::default(), false);
            last = serial;
        }
        Ok(())
    }
    #[test]
    fn transparent_shop_does_not_cover_portraits() -> anyhow::Result<()> {
        for (w, h) in [(640, 360), (1694, 953), (2560, 1440), (3840, 2160)] {
            for pc in [true, false] {
                let mut view = View::default();
                view.strip.pc = pc;
                view.strip.gold = Some(43);
                view.strip.ids = std::array::from_fn(|_| Some("4".into()));
                view.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id: "4".into(),
                    price: 4,
                    priority: true,
                });
                let sh = h - shop_top(&view, h, (h / 63).clamp(13, 32));
                let mut c = Canvas::new(w * 7 / 10, sh)?;
                let list = marks(&view);
                paint_shop(&mut c, w, (h / 63).clamp(13, 32) as f32, &list);
                let im = c.image();
                let max_height = shop_height((h / 63).clamp(13, 32)) as usize;
                assert!(im.rows().skip(max_height).flatten().all(|p| p.0[3] == 0));
                for m in list {
                    let x = (w * m.center as i32 / 1000 - w / 5) as u32;
                    assert_eq!(im.get_pixel(x, sh as u32 / 2).0[3], 0);
                    assert!(im
                        .rows()
                        .any(|row| row.into_iter().nth(x as usize).unwrap().0[3] > 180));
                }
            }
        }
        Ok(())
    }

    // Public PC crops reconstructed onto a test canvas, not full screenshots.
    #[test]
    #[ignore = "requires .work/pc-public-{0,1}.png"]
    fn preview_pc_shop() -> anyhow::Result<()> {
        let work = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work");
        let mut found = false;
        for source in ["pc-public-0", "pc-public-1"] {
            let path = work.join(format!("{source}.png"));
            if !path.exists() {
                continue;
            }
            found = true;
            let mut img = image::open(path)?.to_rgba8();
            let (w, h) = img.dimensions();
            let pixels = crate::capture::Pixels {
                width: w as usize,
                height: h as usize,
                data: img.as_raw(),
                stride: w as usize * 4,
                bgra: false,
            };
            let rail = crate::reader::shop::rail::locate(&pixels);
            eprintln!("{source} {w}x{h} {rail:?}");
            {
                let detected = rail.expect("missing PC rail");
                let (top, centers) = if source == "pc-public-0" {
                    (1244, [879, 1150, 1421, 1692, 1963])
                } else {
                    (1238, [914, 1192, 1470, 1748, 2026])
                };
                assert!(detected.top.abs_diff(top) <= 4);
                for (u, x) in detected.centers.into_iter().zip(centers) {
                    assert!((u * w as usize / 1000).abs_diff(x) <= 6);
                }
            }
            let mut v = View {
                width: w as usize,
                height: h as usize,
                strip: Strip {
                    rail,
                    ..Default::default()
                },
                ..Default::default()
            };
            v.strip.pc = true;
            v.frost = Some(Frost::sample(&pixels, None, glass::HEIGHT, v.zoom));
            v.strip.gold = Some(if source == "pc-public-0" { 7 } else { 22 });
            v.plan.round = "2-5".into();
            v.plan.heading = "史密奇 · 凑齐羁绊".into();
            v.plan.season = 19;
            v.plan.focus.portrait = "3558".into();
            v.plan.focus.trait_icon = "85000101".into();
            v.plan.progress = Some(test_progress(8));
            v.plan.step = "上奎桑提，补心之钢".into();
            if source == "pc-public-1" {
                v.plan.heading = "史密奇 · 升九过渡".into();
                v.plan.focus.portrait = "4561".into();
                v.plan.focus.trait_icon.clear();
                v.plan.progress = Some(test_progress(6));
                v.plan.step = "下吉格斯，上梅尔".into();
                v.plan.transfer = true;
            }
            for (i, price) in [(1, 1), (2, 1), (4, 3)] {
                let id = i.to_string();
                v.strip.ids[i] = Some(id.clone());
                v.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id,
                    price,
                    priority: i == 1,
                });
            }
            let mut hud = Windows::with_icons(work.join("sync-test/img"));
            let origin = POINT {
                x: -30000,
                y: -30000,
            };
            hud.at(&v, origin, w as i32, h as i32)?;
            for layer in [&hud.top, &hud.shop] {
                let mut rect = RECT::default();
                unsafe { GetWindowRect(layer.hwnd, &mut rect)? };
                image::imageops::overlay(
                    &mut img,
                    layer.pixels.as_ref().unwrap(),
                    (rect.left - origin.x) as i64,
                    (rect.top - origin.y) as i64,
                );
            }
            // Keep the transparent HUD separate for checking subpixel edges on
            // both a full client frame and the cropped shop fixtures.
            let top = hud.top.pixels.as_ref().unwrap();
            assert_eq!(top.dimensions(), (401, 106));
            top.save(work.join(format!("hud-{source}-wing.png")))?;
            hud.hide();
            img.save(work.join(format!("hud-{source}.png")))?;
        }
        anyhow::ensure!(found, "缺少 PC 版商店样本");
        Ok(())
    }

    #[test]
    #[ignore = "requires the local smoke season icon cache"]
    fn preview_tactics() -> anyhow::Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        canvas::register_fonts(|name| std::fs::read(root.join("ui").join(name)).ok());
        let count = tactics_preview(
            &root.join(".work/sync-test/img"),
            &root.join(".work/temp/hud-plans.png"),
            &image::open(root.join(".work/full-sim.png"))?.to_rgba8(),
            &root.join(".work/temp/hud-focus.png"),
        )?;
        assert_eq!(count, 3);
        Ok(())
    }

    #[test]
    #[ignore = "requires Node and the local smoke season icon cache"]
    fn preview_conditional_plans() -> anyhow::Result<()> {
        use image::{imageops::overlay, Rgba, RgbaImage};
        use serde_json::json;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let js = std::process::Command::new("node")
            .current_dir(&root)
            .args(["tests/outlook.cjs", "--preview"])
            .output()?;
        anyhow::ensure!(
            js.status.success(),
            "本机规划失败 {}",
            String::from_utf8_lossy(&js.stderr)
        );
        let mut plans: Vec<Value> = serde_json::from_slice(&js.stdout)?;
        assert_eq!(plans.len(), 6);
        for key in [
            "round", "gold", "level", "hp", "timer", "xp", "field", "bench", "shop",
        ] {
            assert_eq!(plans[0]["frame"][key], plans[1]["frame"][key], "{key}");
        }
        let source: Value = serde_json::from_str(include_str!("../../tests/rounds.json"))?;
        canvas::register_fonts(|name| std::fs::read(root.join("ui").join(name)).ok());
        let mut art = wing::Art::new(root.join(".work/sync-test/img"));
        let mut tiles = Vec::new();
        // Keep the actual caption pixels at native resolution. The only
        // additions are the comparison headings and a neutral background.
        for (i, raw) in plans.iter_mut().enumerate() {
            let r = &raw["frame"];
            let (mut f, db) = rolling_checks::board_fixture(&source, r);
            assert_eq!(r["round"], raw["round"]);
            assert_eq!(r["gold"], raw["gold"]);
            let slots = r["shop"].as_array().unwrap();
            assert!(slots.is_empty() || slots.len() == 5);
            for (j, slot) in slots.iter().enumerate() {
                f.strip.ids[j] = slot.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
            }
            // The JS fixture explicitly models a completely read shop.
            f.strip.empty = f.strip.ids.each_ref().map(Option::is_none);
            f.shop_complete = Some(true);
            f.shop = f.strip.names();
            let hud = Hub::default();
            hud.configure(&json!({"enabled":true,"fast":true,"windowScale":150}));
            raw["manual"] = json!(false);
            raw["rollScope"] = json!("conditional-preview");
            let mut view = rolling_checks::full(&hud, &f, &db, raw);
            let pace = view.plan.tactics.pace.as_ref().expect("本机复核未通过");
            assert_eq!(
                *pace,
                serde_json::from_value::<tactics::Pace>(raw["hud"]["pace"].clone())?
            );
            let b = &view.plan.brief;
            assert!(b.next.contains("如果") && raw["brief"]["next"] == b.next);
            assert!(raw["brief"]["why"] == b.why && raw["brief"]["compare"] == b.compare);
            if i < 2 || raw["hud"]["pace"]["kind"] == "roll" {
                assert!(!b.insight.is_empty() && raw["brief"]["insight"] == b.insight);
            } else {
                assert!(b.insight.is_empty(), "不可覆盖升级费用或投资目标");
            }
            let mut capture = |detailed| -> anyhow::Result<RgbaImage> {
                view.set_detailed(detailed);
                let cap = Caption::new(&view, 2560, 22).unwrap();
                let mut c = Canvas::new(cap.width, cap.height)?;
                cap.paint(&mut c, &view, &mut art, false);
                let target = raw["hud"]["pace"]["id"]
                    .as_str()
                    .or_else(|| raw["hud"]["pace"]["fill"].as_str())
                    .filter(|id| !id.is_empty());
                if let Some(id) = target {
                    assert!(
                        art.spots.iter().any(|s| s.id == id),
                        "缺少本季目标头像 {id}"
                    );
                }
                Ok(c.image())
            };
            let short = capture(false)?;
            let long = capture(true)?;
            assert_eq!(long.width(), short.width());
            assert!(long.height() > short.height());
            let mut head = Canvas::new(short.width() as i32, 58)?;
            let run = label(
                raw["label"].as_str().unwrap(),
                23.,
                Face::Action,
                short.width() as f32 - 32.,
            );
            head.write(&run, 14., 33., 0xdce9ff);
            tiles.push((head.image(), short, long));
        }
        let pad = 24;
        let gap = 16;
        let width = tiles[0].1.width();
        let h = tiles
            .iter()
            .map(|(head, short, long)| head.height() + short.height() + gap + long.height() + pad)
            .max()
            .unwrap();
        let mut sheet = RgbaImage::from_pixel(
            2 * width + 3 * pad,
            (tiles.len() as u32).div_ceil(2) * h,
            Rgba([18, 22, 29, 255]),
        );
        for (i, (head, short, long)) in tiles.iter().enumerate() {
            let x = i64::from(pad + (i as u32 % 2) * (width + pad));
            let y = i64::from((i as u32 / 2) * h);
            overlay(&mut sheet, head, x, y);
            overlay(&mut sheet, short, x, y + i64::from(head.height()));
            overlay(
                &mut sheet,
                long,
                x,
                y + i64::from(head.height() + short.height() + gap),
            );
        }
        let output = root.join(".work/temp");
        std::fs::create_dir_all(&output)?;
        sheet.save(output.join("hud-conditional.png"))?;
        Ok(())
    }

    #[test]
    #[ignore = "requires the local smoke season icon cache"]
    fn preview_round_decisions() -> anyhow::Result<()> {
        use serde_json::json;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        canvas::register_fonts(|name| std::fs::read(root.join("ui").join(name)).ok());
        let mut art = wing::Art::new(root.join(".work/sync-test/img"));
        let mut v = View {
            width: 2560,
            height: 1440,
            ..Default::default()
        };
        v.plan.season = 19;
        v.plan.heading = "已锁定 · 当前阵容".into();
        v.strip.gold = Some(67);
        v.strip.pc = true;
        let samples = [
            (
                "3 连胜 · 存到 20 金",
                json!({"kind":"plan","round":"2-5","level":6,"mode":"push","fill":"4569"}),
            ),
            (
                "保利息，存到 20 金",
                json!({"kind":"plan","round":"2-5","level":6,"mode":"wait","fill":""}),
            ),
            (
                "存到 20 金",
                json!({"kind":"plan","round":"2-5","level":6,"mode":"check","fill":"4569"}),
            ),
            ("投资++ · 存到 80 金", json!({"kind":"bank","at":80})),
            (
                "提前升 6 级，补即战力",
                json!({"kind":"level","level":6,"rush":true,"at":40,"now":true,"fill":"4569","seek":"","when":0}),
            ),
            (
                "小 D 稳血",
                json!({"kind":"roll","id":"4558","max":3,"keep":36,"star":2,"stabilize":true}),
            ),
        ];
        let mut sheet = image::RgbaImage::from_pixel(824, 7 * 108, image::Rgba([29, 30, 45, 255]));
        for (col, percent) in [80, 100].into_iter().enumerate() {
            v.zoom = glass::Zoom::percent(percent);
            for (row, (title, raw)) in samples.iter().enumerate() {
                v.plan.step = (*title).into();
                v.plan.tactics.pace = Some(serde_json::from_value(raw.clone())?);
                let cap = Caption::new(&v, 2560, 22).unwrap();
                let mut c = Canvas::new(cap.width, cap.height)?;
                cap.paint(&mut c, &v, &mut art, false);
                let expected = raw["fill"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or(raw["id"].as_str());
                assert!(art.spots.iter().map(|s| s.id.as_str()).eq(expected));
                image::imageops::overlay(
                    &mut sheet,
                    &c.image(),
                    (col * 412 + 6) as i64,
                    (row * 108) as i64,
                );
            }
        }
        let mut c = Canvas::new(824, 108)?;
        for (x, label, cue) in [
            (130., "上场 3", BoardCue::Deploy),
            (412., "补位", BoardCue::Position),
            (694., "上场 9", BoardCue::Deploy),
        ] {
            let hint = Hint {
                label: label.into(),
                cue: Some(cue),
                key: true,
                ..Default::default()
            };
            paint_hint(&mut c, x, 68., 22., 2560, &hint, None);
        }
        image::imageops::overlay(&mut sheet, &c.image(), 0, 6 * 108);
        sheet.save(root.join(".work/temp/hud-round-decisions.png"))?;
        let mut details = image::RgbaImage::from_pixel(824, 1440, image::Rgba([29, 30, 45, 255]));
        let mut offset = 0;
        v.set_detailed(true);
        v.plan.round = "2-3".into();
        v.plan.heading = "5 级过渡 · 留意凯尔、约里克".into();
        v.plan.brief.phase = "本地判断".into();
        for (row, index) in [0, 3].into_iter().enumerate() {
            v.plan.tactics.pace = Some(serde_json::from_value(samples[index].1.clone())?);
            if row == 0 {
                v.plan.step = samples[index].0.into();
                v.plan.brief.scene = "5 级 · 94 血 · 17 金".into();
                v.plan.brief.why = "已经连胜 3 场，但刚看过的 3 家里有 2 家前排更强。约里克在备战席，升 6 后能直接上场。".into();
                v.plan.brief.compare = "现在买经验还升不了级，先把钱留到野怪回合结束。".into();
                v.plan.brief.next = "2-5 算一次余额。升完能留 20 金就补约里克，否则先不升。".into();
            } else {
                v.plan.step = samples[index].0.into();
                v.plan.brief.scene = "5 级 · 68 血 · 67 金".into();
                v.plan.brief.why =
                    "上轮掉了 12 血，先把备战席的两星前排换上去，不花钱也能补强。".into();
                v.plan.brief.compare = "投资++ 还差 13 金。现在升级会推迟攒够 80 金的时间。".into();
                v.plan.brief.next = "攒到 80 金后，再用超出的部分考虑升级。".into();
            }
            for (col, above) in [false, true].into_iter().enumerate() {
                v.zoom = glass::Zoom::default();
                let cap = Caption::new(&v, 2560, 22).unwrap();
                let mut c = Canvas::new(cap.width, cap.height)?;
                cap.paint(&mut c, &v, &mut art, above);
                let image = c.image();
                let divider = if above { image.height() - 99 } else { 99 };
                assert!(!image
                    .enumerate_pixels()
                    .any(|(x, y, p)| (70..image.width() - 18).contains(&x)
                        && y.abs_diff(divider) < 4
                        && p[1] > 160));
                image::imageops::overlay(
                    &mut details,
                    &image,
                    (col * 412 + 6) as i64,
                    i64::from(offset),
                );
                if above {
                    offset += image.height() + 6;
                }
            }
        }
        image::imageops::crop_imm(&details, 0, 0, 824, offset)
            .to_image()
            .save(root.join(".work/temp/hud-round-details.png"))?;
        Ok(())
    }

    // Draw on the existing fixtures, using real layered windows parked outside the desktop.
    #[test]
    #[ignore = "requires .work reference images"]
    fn preview_hud_2k() -> anyhow::Result<()> {
        let work = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work");
        for (pc, source) in [(true, "sim"), (false, "board_ingame")] {
            let mut img = image::open(work.join(format!("full-{source}.png")))?.to_rgba8();
            let mut view = View {
                width: 2560,
                height: 1440,
                ..Default::default()
            };
            view.strip.pc = pc;
            view.strip.gold = Some(if pc { 52 } else { 103 });
            view.plan.title = if pc { "五杀摇滚" } else { "黑玫瑰" }.into();
            view.plan.heading = format!("已锁定 · {}", view.plan.title);
            view.plan.round = if pc { "4-2" } else { "3-6" }.into();
            view.plan.ai = if pc {
                "先补两星前排，别掉利息"
            } else {
                "先拿沃里克，下回合升 6 补前排"
            }
            .into();
            view.plan.hints.push(Hint {
                x: 261,
                y: 717,
                label: "上场".into(),
                key: true,
                cue: None,
            });
            for (i, price) in [(1, if pc { 4 } else { 2 }), (2, if pc { 2 } else { 3 })] {
                let id = i.to_string();
                view.strip.ids[i] = Some(id.clone());
                view.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id,
                    price,
                    priority: i < 2,
                });
            }
            let mut hud = Windows::default();
            let origin = POINT {
                x: -30000,
                y: -30000,
            };
            hud.at(&view, origin, 2560, 1440)?;
            for layer in [&hud.top, &hud.field, &hud.shop] {
                let mut rect = RECT::default();
                unsafe { GetWindowRect(layer.hwnd, &mut rect)? };
                image::imageops::overlay(
                    &mut img,
                    layer.pixels.as_ref().unwrap(),
                    (rect.left - origin.x) as i64,
                    (rect.top - origin.y) as i64,
                );
            }
            view.plan.ai.clear();
            hud.at(&view, origin, 2560, 1440)?;
            assert!(unsafe { IsWindowVisible(hud.top.hwnd) }.as_bool());
            view.plan.heading.clear();
            hud.at(&view, origin, 2560, 1440)?;
            assert!(unsafe { IsWindowVisible(hud.top.hwnd) }.as_bool());
            view.plan.title.clear();
            hud.at(&view, origin, 2560, 1440)?;
            assert!(!unsafe { IsWindowVisible(hud.top.hwnd) }.as_bool());
            assert!(unsafe { IsWindowVisible(hud.shop.hwnd) }.as_bool());
            hud.hide();
            img.save(work.join(format!("hud-preview-{source}.png")))?;
        }
        Ok(())
    }

    #[test]
    fn shop_markers_are_centered_and_independent_of_gold() -> anyhow::Result<()> {
        let mut v = View::default();
        v.strip.ids[1] = Some("4".into());
        v.plan.targets.push(Target {
            recruit: false,
            name: String::new(),
            id: "4".into(),
            price: 4,
            priority: true,
        });
        for pc in [true, false] {
            v.strip.pc = pc;
            let mut reference = None;
            for gold in [Some(1), Some(52), None, Some(62)] {
                v.strip.gold = gold;
                let list = marks(&v);
                let x = (2560 * list[0].center / 1000 - 512) as i32;
                let mut c = Canvas::new(1792, shop_height(22))?;
                paint_shop(&mut c, 2560, 22., &list);
                let img = c.image();
                let mut lit = img
                    .enumerate_pixels()
                    .filter(|(_, _, p)| p.0[0] > 140 && p.0[3] > 150)
                    .map(|(x, _, _)| x as i32);
                let first = lit.next().expect("visible marker");
                let (min, max) = lit.fold((first, first), |(lo, hi), x| (lo.min(x), hi.max(x)));
                assert!(((min + max) / 2 - x).abs() <= 2);
                assert!(max - min < 90);
                assert_eq!(&img, reference.get_or_insert_with(|| img.clone()));
            }
        }
        Ok(())
    }

    #[test]
    fn primary_badge_is_distinct_without_color() -> anyhow::Result<()> {
        for f in [13, 17, 22, 32] {
            let mut v = View::default();
            v.strip.pc = true;
            v.plan.step = "先补前排".into();
            v.plan.round = "4-2".into();
            let width = Caption::new(&v, 2560, f).unwrap().width;
            v.plan.round.clear();
            assert_eq!(width, Caption::new(&v, 2560, f).unwrap().width);
            v.strip.gold = Some(62);
            v.strip.ids[2] = Some("1".into());
            v.plan.targets.push(Target {
                recruit: false,
                name: String::new(),
                id: "1".into(),
                price: 1,
                priority: false,
            });
            let mut spans = Vec::new();
            for priority in [false, true] {
                v.plan.targets[0].priority = priority;
                let mut c = Canvas::new(1792, shop_height(f))?;
                let list = marks(&v);
                paint_shop(&mut c, 2560, f as f32, &list);
                let img = c.image();
                let mut xs = img
                    .enumerate_pixels()
                    .filter(|(_, _, p)| p[3] > 180)
                    .map(|(x, _, _)| x);
                let x = xs.next().unwrap();
                let (l, r) = xs.fold((x, x), |(a, b), x| (a.min(x), b.max(x)));
                spans.push(r - l);
                assert!(img.rows().next().unwrap().all(|p| p[3] < 125));
                v.strip.gold = Some(63);
                assert_eq!(marks(&v), list);
            }
            assert!(spans[1] > 2 * spans[0]);
        }
        Ok(())
    }

    #[test]
    fn duplicate_markers_survive_gold_changes_but_not_combat() {
        let mut v = View::default();
        v.strip.ids[1] = Some("4".into());
        v.strip.ids[4] = Some("4".into());
        v.plan.targets.push(Target {
            recruit: false,
            name: String::new(),
            id: "4".into(),
            price: 4,
            priority: true,
        });
        v.strip.gold = Some(52);
        assert_eq!(marks(&v).len(), 2);
        let list = marks(&v);
        assert_ne!(list[0].center, list[1].center);
        for gold in [Some(1), None, Some(57)] {
            v.strip.gold = gold;
            assert_eq!(marks(&v), list);
        }
        v.combat = true;
        assert!(marks(&v).is_empty());
    }
}
