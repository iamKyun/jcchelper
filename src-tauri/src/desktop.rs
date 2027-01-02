use crate::{
    data, low_priority,
    worker::{self, Task},
    Shared, StateRef,
};
use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, RwLock,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub fn post(app: &AppHandle, kind: &str, data: impl serde::Serialize) {
    let _ = app.emit_to("main", "buddy-message", json!({"type":kind,"data":data}));
}
// Only read the two optional, local import files. Never enumerate the profile.
fn roster_import(dir: &std::path::Path, file_name: &str) -> Option<Value> {
    use std::io::Read;
    let file = std::fs::File::open(dir.parent()?.join("profile").join(file_name)).ok()?;
    let mut bytes = Vec::new();
    file.take(32_769).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 32_768 {
        return None;
    }
    let row: Value = serde_json::from_slice(&bytes).ok()?;
    Some(row)
}
fn read(app: &AppHandle, mode: &str) {
    let state = app.state::<StateRef>();
    let live = mode == "start";
    let epoch = state.epoch.fetch_add(1, Ordering::SeqCst) + 1;
    let old = state.live.swap(live, Ordering::SeqCst);
    if !live {
        state.log.gap("paused");
    }
    if old != live {
        crate::sound::stop_recognition_effect();
        post(app, "live", live);
    }
    state.hud.reset();
    let _ = state.tx.send(if mode == "stop" {
        Task::Stop
    } else {
        Task::Read { epoch, force: true }
    });
}
struct ArtworkQueue(mpsc::SyncSender<()>);

// A diagram edit replaces the library Arc but leaves its image catalogue valid.
fn same_catalog(a: &Value, b: &Value) -> bool {
    ["provider", "set", "version", "catalogAsset"]
        .iter()
        .all(|key| a[*key] == b[*key])
}

fn complete_art(app: &AppHandle, state: &Shared) {
    let db = state.lib.read().unwrap().clone();
    let current = || same_catalog(&db, &state.lib.read().unwrap());
    let show = |names: &[&str], detail: &str| {
        post(
            app,
            "art",
            json!({"set":db["set"],"version":db["version"],"catalogAsset":db["catalogAsset"],
                "names":names,"detail":detail}),
        );
    };
    let result = data::icons(&state.dir, &db, current, |done, total, names| {
        if current() {
            show(names, &format!("阵容已可用，后台补充图标 {done}/{total}"));
        }
    });
    let active = state.lib.read().unwrap().clone();
    if !same_catalog(&db, &active) {
        return;
    }
    show(&[], "");
    let Ok(result) = result else {
        post(app, "toast", "图标缓存暂不可用，稍后可在「数据」重新同步");
        return;
    };
    if result.added > 0 {
        let tables = crate::reader::Artwork::load(&active, &state.dir.join("img"));
        let _ = state.tx.send(Task::Artwork(active, tables));
    }
    if result.missing > 0 {
        post(
            app,
            "toast",
            format!("还有 {} 张图标待补齐，下次启动时继续", result.missing),
        );
    }
}

fn publish_library(app: &AppHandle, state: &StateRef, db: &Arc<Value>) {
    post(app, "library", db.as_ref());
    let (app, state, db) = (app.clone(), state.clone(), db.clone());
    thread::spawn(move || {
        low_priority();
        let models = state.dir.parent().unwrap_or(&state.dir).join("models");
        let status = crate::reader::vision::builtin::status(&models, &db);
        let current = state.lib.read().unwrap();
        // A diagram update can replace the Arc without changing either roster.
        if Arc::ptr_eq(&current, &db)
            || (current["set"] == db["set"]
                && current["version"] == db["version"]
                && current["heroes"] == db["heroes"]
                && current["hex"] == db["hex"])
        {
            post(&app, "visionStatus", status);
        }
    });
}

// First launch and an ordinary refresh can finish in either order. Queue
// index work separately from the reader lock and never publish a stale result.
fn publish_knowledge(app: &AppHandle, state: &StateRef) {
    static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    let db = state.lib.read().unwrap().clone();
    if db.is_null() {
        return;
    }
    let result = crate::knowledge::summary(&state.dir, &db);
    let current = state.lib.read().unwrap().clone();
    // A check that only advanced timestamps does not enqueue another writer.
    if !Arc::ptr_eq(&current, &db) && !data::same_library(&db, &current) {
        return;
    }
    match result {
        Ok(info) => post(app, "knowledge", info),
        Err(_) => post(app, "toast", "知识库暂时无法更新，阵容库仍可用"),
    }
}

fn install_library(app: &AppHandle, state: &StateRef, db: Arc<Value>) {
    let prior = state.lib.read().unwrap().clone();
    let delta = data::library_change(&prior, &db);
    if matches!(delta, data::LibraryChange::Replace) {
        crate::coach::cancel_poster();
    }
    *state.lib.write().unwrap() = db.clone();
    let stamp = || {
        json!({
            "provider":db["provider"],"set":db["set"],"version":db["version"],
            "catalogAsset":db["catalogAsset"],"updated":db["updated"],"asOf":db["asOf"]
        })
    };
    match delta {
        data::LibraryChange::Checked => {
            post(app, "libraryChecked", stamp());
            return;
        }
        data::LibraryChange::Guides(rows) => {
            let mut patch = stamp();
            patch["baseUpdated"] = prior["updated"].clone();
            patch["changes"] = json!(rows);
            post(app, "libraryGuides", patch);
        }
        data::LibraryChange::Replace => {
            let _ = state.tx.send(Task::Library);
            publish_library(app, state, &db);
            #[cfg(not(feature = "smoke"))]
            worker::startup_preview(app, state);
        }
    }
    post(app, "progress", "更新攻略与对局知识库…");
    publish_knowledge(app, state);
}

// Each owner of the data lock posts a final empty progress event. A request
// racing the first event must never leave the WebView in a busy state.
fn sync(app: AppHandle) {
    let state = app.state::<StateRef>().inner().clone();
    if state.busy.swap(true, Ordering::SeqCst) {
        post(&app, "toast", "正在更新资料，请稍后重试");
        return;
    }
    thread::spawn(move || {
        low_priority();
        let old = state.lib.read().unwrap().clone();
        let mut started_art = false;
        let result = data::sync(
            &state.dir,
            &old,
            |s| post(&app, "progress", s),
            |ranking| {
                install_library(&app, &state, Arc::new(ranking.clone()));
                started_art = app.state::<ArtworkQueue>().0.try_send(()).is_ok();
            },
        );
        match result {
            Ok(db) => {
                let note = data::sync_summary(&db, data::same_library(&old, &db));
                install_library(&app, &state, Arc::new(db));
                // A throttled optional detail does not invalidate the list.
                // Publish its cooldown after ready() clears prior errors.
                if let Some(until) = data::retry_at(&state.dir) {
                    post(&app, "syncIssue", json!({"retryAt":until,"silent":true}));
                }
                post(&app, "toast", note);
                if !started_art {
                    let _ = app.state::<ArtworkQueue>().0.try_send(());
                }
            }
            Err(e) => {
                post(
                    &app,
                    "syncIssue",
                    json!({"message":e.to_string(), "retryAt":data::retry_at(&state.dir)}),
                );
            }
        }
        state.busy.store(false, Ordering::SeqCst);
        post(&app, "progress", "");
    });
}
fn fetch_strategy(app: AppHandle, id: String, version: String, set: u64, guide_only: bool) {
    let part = if guide_only {
        "运营攻略"
    } else {
        "攻略站位"
    };
    let state = app.state::<StateRef>().inner().clone();
    if state.busy.swap(true, Ordering::SeqCst) {
        post(&app, "toast", "正在同步资料，请稍后重试");
        return;
    }
    post(&app, "progress", format!("加载{part}…"));
    thread::spawn(move || {
        low_priority();
        let active = state.lib.read().unwrap().clone();
        let result = (|| -> Result<Value> {
            anyhow::ensure!(
                active["set"] == set && active["version"] == version,
                "赛季资料已变化"
            );
            let item = data::detail(&state.dir, &active, &id, guide_only)?;
            let mut fresh = active.as_ref().clone();
            let team = fresh["comps"]
                .as_array_mut()
                .and_then(|items| items.iter_mut().find(|e| e["compId"] == id))
                .context("阵容已更新")?;
            *team = item.clone();
            // The same busy owner excludes both other writers. Do not
            // block the reader while validating or writing the full cache.
            anyhow::ensure!(
                Arc::ptr_eq(&state.lib.read().unwrap(), &active) && data::valid(&fresh),
                "阵容已更新，请重试"
            );
            data::atomic(
                &state.dir.join("library.json"),
                &serde_json::to_vec(&fresh)?,
            )?;
            let db = Arc::new(fresh);
            *state.lib.write().unwrap() = db.clone();
            data::save_guide_cache(&state.dir, &db);
            // A prose-only update cannot affect the reader. Preserve its
            // tracking, the live board and the player's current drag.
            if !guide_only {
                let _ = state.tx.send(Task::Library);
            }
            Ok(item)
        })();
        match result {
            Ok(comp) => {
                post(
                    &app,
                    "strategyDetail",
                    json!({"comp":comp,"set":set,"version":version,"guideOnly":guide_only}),
                );
                publish_knowledge(&app, &state);
            }
            Err(e) => {
                if let Some(until) = data::retry_at(&state.dir) {
                    post(
                        &app,
                        "syncIssue",
                        json!({"retryAt":until,"scope":if guide_only { "guide" } else { "diagram" }}),
                    );
                } else {
                    post(&app, "toast", format!("加载{part}失败 · {e}"));
                }
            }
        }
        state.busy.store(false, Ordering::SeqCst);
        post(&app, "progress", "");
    });
}

fn copy(app: &AppHandle, id: Option<&str>) -> Result<()> {
    let state = app.state::<StateRef>();
    let id = id.context("当前没有可复制的推荐码")?;
    let db = state.lib.read().unwrap().clone();
    let comp = data::list(&db["comps"])
        .iter()
        .find(|c| c["compId"] == id)
        .context("未找到阵容")?;
    let code = data::code(comp)
        .context("当前没有可复制的推荐码")?
        .to_owned();
    let name = comp["name"].as_str().unwrap_or("").to_owned();
    copy_code(app, id, code, name);
    Ok(())
}
fn copy_code(app: &AppHandle, id: &str, code: String, name: String) {
    let id = id.to_owned();
    let app = app.clone();
    thread::spawn(move || {
        for _ in 0..5 {
            if let Ok(mut clip) = arboard::Clipboard::new() {
                if clip.set_text(&code).is_ok() && clip.get_text().ok().as_ref() == Some(&code) {
                    post(&app, "copied", &id);
                    post(&app, "toast", format!("已复制  {name}"));
                    return;
                }
            }
            thread::sleep(Duration::from_millis(40));
        }
        post(&app, "toast", "剪贴板正忙，请再复制一次");
    });
}
fn route(app: AppHandle, msg: Value) -> Result<()> {
    let state = app.state::<StateRef>();
    let id = msg["id"].as_str();
    let kind = msg["type"].as_str().unwrap_or("");
    match kind {
        "autoAppUpdate" => crate::app_update::set_automatic(
            &app,
            msg["enabled"].as_bool().context("缺少自动检查开关")?,
        ),
        "appUpdateState" | "checkAppUpdate" | "downloadAppUpdate" | "showAppUpdate"
        | "cancelAppUpdate" | "installAppUpdate" | "openAppRelease" => {
            crate::app_update::dispatch(&app, kind, msg.get("source"))?
        }
        "ready" => {
            crate::coach::reset_poster_session();
            post(&app, "appVersion", env!("BUDDY_APP_VERSION"));
            post(&app, "diagnostics", state.log.enabled());
            let mut rows: Vec<_> = roster_import(&state.dir, "roster-import.json")
                .into_iter()
                .collect();
            if let Some(Value::Array(batch)) = roster_import(&state.dir, "roster-imports.json") {
                rows.extend(batch.into_iter().take(16));
            }
            rows.retain(|r| r["schema"] == 1 && r["units"].is_array());
            if !rows.is_empty() {
                post(&app, "rosterImport", rows);
            }
            let lib = state.lib.read().unwrap().clone();
            if !lib.is_null() {
                publish_library(&app, &state, &lib);
                #[cfg(not(feature = "smoke"))]
                worker::startup_preview(&app, &state);
                let client = app.clone();
                let shared = state.inner().clone();
                thread::spawn(move || {
                    low_priority();
                    publish_knowledge(&client, &shared);
                });
            }
            if !cfg!(feature = "smoke") && data::stale(&lib) {
                sync(app.clone());
            } else if !lib.is_null() {
                if let Some(until) = data::retry_at(&state.dir) {
                    post(&app, "syncIssue", json!({"retryAt":until,"silent":true}));
                }
                // A previous first run may have closed mid-download. Resume only
                // missing images without hitting the ranking or guide APIs.
                #[cfg(not(feature = "smoke"))]
                if lib["provider"] == data::PROVIDER {
                    let _ = app.state::<ArtworkQueue>().0.try_send(());
                }
            }
            #[cfg(feature = "smoke")]
            crate::smoke::ready(&app);
        }
        "sync" => sync(app.clone()),
        "readPoster" | "readPosterAI" | "cancelPoster" => {
            crate::coach::dispatch_poster(&app, &state.dir, msg)?
        }
        "config" | "saveCoach" | "selectCoach" | "listCoachModels" | "testCoach"
        | "enableCoach" | "disableCoach" | "resetCoach" | "ask" | "cancelCoach" | "buildRoster"
        | "searchRoster" | "cancelBuilder" | "strategySource" => {
            crate::coach::dispatch(&app, &state.dir, &msg)?
        }
        "lookup" => {
            let db = state.lib.read().unwrap().clone();
            let q = msg["query"]
                .as_str()
                .unwrap_or("")
                .trim()
                .chars()
                .take(42)
                .collect::<String>();
            let version = db["version"].as_str().unwrap_or("");
            let source = msg["source"].as_str().unwrap_or("");
            let offset = msg["offset"].as_u64().unwrap_or(0).min(100_000) as usize;
            let rows = if q.is_empty() {
                crate::knowledge::browse(&state.dir, version, source, offset)?
            } else {
                crate::knowledge::search(&state.dir, version, &q)?
            };
            post(
                &app,
                "results",
                json!({"query":q,"rows":rows,"version":version,
                "source":source,"offset":offset,"request":msg["request"].as_u64()}),
            );
        }
        "reference" => {
            let url = msg["url"].as_str().unwrap_or("");
            if crate::knowledge::reference_allowed(url) {
                std::process::Command::new("explorer.exe")
                    .arg(url)
                    .spawn()?;
            }
        }
        "learn" | "forget" => {
            let tx = state.tx.clone();
            let db = state.lib.read().unwrap().clone();
            let root = state.dir.clone();
            let reset = kind == "forget";
            thread::spawn(move || {
                low_priority();
                let outcome =
                    crate::appearance::learn(&root, &db, if reset { None } else { Some(&msg) });
                let _ = tx.send(Task::Library);
                match outcome {
                    Ok(count) => post(&app, "learned", count),
                    Err(e) => post(&app, "toast", format!("校准未保存 · {e}")),
                }
            });
        }
        "autoStart" => {
            if !cfg!(feature = "smoke")
                && std::env::args_os().nth(1).as_deref()
                    != Some(std::ffi::OsStr::new("--preview-stdin"))
                && !state.live.load(Ordering::SeqCst)
                && state.epoch.load(Ordering::SeqCst) == 0
            {
                read(&app, "start");
            }
        }
        "start" | "stop" => read(&app, kind),
        "diagnostics" => {
            if let Some(enabled) = msg["enabled"].as_bool() {
                let result = state.log.configure(enabled);
                post(&app, "diagnostics", state.log.enabled());
                result.context("无法保存实战日志设置")?;
            }
        }
        "openLogs" => {
            let dir = state.log.directory();
            std::fs::create_dir_all(&dir).context("无法打开本机日志目录")?;
            std::process::Command::new("explorer.exe")
                .arg(dir)
                .spawn()?;
        }
        "matchPlan" if state.live.load(Ordering::SeqCst) => state.log.advice(&msg),
        "matchPlan" => {}
        "matchOutcome" => state.log.outcome(&msg),
        "overlay" => {
            if state.hud.configure(&msg) && state.live.load(Ordering::SeqCst) {
                let _ = state.tx.send(Task::RefreshOverlay);
            }
        }
        "targets" => {
            let db = state.lib.read().unwrap().clone();
            state.hud.receive_targets(&msg, &db);
        }
        "sound" | "previewSound" => {
            let preview = kind == "previewSound";
            if let Some(cue) = crate::sound::from_ui(&msg, preview) {
                crate::sound::play_ui(cue, preview);
            }
        }
        "stopSalute" => crate::sound::stop_salute(),
        "voiceCatalog" => post(&app, "voiceCatalog", crate::voice::catalog()),
        "previewVoice" => {
            if let Some(cue) = crate::voice::preview(&msg) {
                crate::sound::play_ui(cue, true);
            }
        }
        "clearSession" => {
            state.log.end("clear", None);
            state.hud.reset();
            let _ = state.tx.send(Task::Library);
            if state.live.load(Ordering::SeqCst) {
                read(&app, "start");
            }
        }
        "scanTarget" => {
            let request = msg["request"].as_u64().context("缺少阵容识别序号")?;
            if request != 0 && !cfg!(feature = "smoke") && !state.live.load(Ordering::SeqCst) {
                read(&app, "start");
            }
            state
                .tx
                .send(Task::ScanTarget(request))
                .map_err(|_| anyhow!("识别服务不可用"))?;
        }
        "archiveLineups" => {
            let _ = state.tx.send(Task::ArchiveLineups(msg["enabled"] == true));
        }
        "readLineup" => {
            state
                .tx
                .send(Task::Lineup {
                    request: msg["request"].as_u64().context("缺少导入序号")?,
                    paste: msg["paste"] == true,
                })
                .map_err(|_| anyhow!("识别服务不可用"))?;
        }
        "scout" => {
            read(&app, "stop");
            let epoch = state.epoch.load(Ordering::SeqCst);
            state
                .tx
                .send(Task::Opponent {
                    epoch,
                    request: msg["request"].as_u64().unwrap_or(0),
                    paste: msg["paste"] == true,
                })
                .map_err(|_| anyhow!("识别服务不可用"))?;
        }
        "paste" => {
            // A manual paste takes precedence over a pending startup replay.
            let _ = state
                .epoch
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst);
            let epoch = state.epoch.load(Ordering::SeqCst);
            state
                .tx
                .send(Task::Import { epoch, image: None })
                .map_err(|_| anyhow!("识别服务不可用，请重新启动金铲铲搭子"))?;
        }
        "interval" => {
            if let Some(ms @ (1000 | 2000 | 3000 | 5000)) = msg["value"].as_u64() {
                let _ = state.tx.send(Task::Interval(ms));
            }
        }
        "copy" => copy(&app, id)?,
        "copyImport" => {
            let code = msg["code"]
                .as_str()
                .and_then(data::share_text)
                .context("阵容码格式不正确")?;
            copy_code(&app, "imported", code, "本局阵容".into());
        }
        "strategyDetail" => {
            let id = id.filter(|id| data::valid_id(id)).context("阵容编号无效")?;
            fetch_strategy(
                app.clone(),
                id.to_owned(),
                msg["version"].as_str().unwrap_or("").to_owned(),
                msg["set"].as_u64().unwrap_or(0),
                msg["guideOnly"] == true,
            );
        }
        "heroSource" => {
            if id.is_some_and(data::valid_id) {
                std::process::Command::new("explorer.exe")
                    .arg(data::DATABASE_URL)
                    .spawn()?;
            }
        }
        "source" => {
            let link = match id {
                Some("smeech-rule") => "https://jcc.np5.top/tools/s19-smeech".to_owned(),
                Some("smeech-tempo") => {
                    "https://www.18183.com/gonglue/202612/7q0fe591.html".to_owned()
                }
                Some("smeech-bench") => "https://www.yxss.com/gl/159132.html".to_owned(),
                _ => data::comp_url(id.unwrap_or("")),
            };
            #[cfg(feature = "smoke")]
            post(&app, "smokeLink", &link);
            #[cfg(not(feature = "smoke"))]
            std::process::Command::new("explorer.exe")
                .arg(link)
                .spawn()?;
        }
        #[cfg(feature = "smoke")]
        "smoke" => crate::smoke::report(&app, &msg)?,
        #[cfg(feature = "smoke")]
        "smokeApi" => crate::smoke::mock_server(&app)?,
        #[cfg(feature = "smoke")]
        "smokeDecorations" => {
            let window = app.get_webview_window("main").unwrap();
            window.eval(format!(
                "document.body.dataset.decorated='{}'",
                window.is_decorated()?
            ))?;
        }
        #[cfg(feature = "smoke")]
        "smokeRestore" => {
            let window = app.get_webview_window("main").unwrap();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(230));
                let minimized = window.is_minimized().unwrap_or(false);
                let _ = window.unminimize();
                let _ = window.eval(format!("document.body.dataset.minimized='{minimized}'"));
            });
        }
        #[cfg(feature = "smoke")]
        "smokeResize" => {
            let w = app.get_webview_window("main").unwrap();
            let width = msg["width"].as_f64().unwrap_or(1336.).clamp(800., 1336.);
            w.set_size(tauri::LogicalSize::new(
                width,
                if width < 900. { 590. } else { 815. },
            ))?;
        }
        #[cfg(feature = "smoke")]
        "smokeBoard" => {
            let w = app.get_webview_window("main").unwrap();
            w.set_decorations(false)?;
            // Smoke clients use physical pixels, independently of desktop DPI.
            w.set_min_size(Some(tauri::PhysicalSize::new(640u32, 360u32)))?;
            w.set_position(tauri::PhysicalPosition::new(0, 0))?;
            let size: (u32, u32) = match msg["layout"].as_str() {
                Some("hd") => (1366, 768),
                Some("letter" | "native") => (1920, 1200),
                Some("pillar") => (2304, 1080),
                None => (2560, 1440),
                _ => return Err(anyhow!("未知的测试画面尺寸")),
            };
            w.set_size(tauri::PhysicalSize::new(size.0, size.1))?;
        }
        _ => return Err(anyhow!("未知操作")),
    }
    Ok(())
}
#[tauri::command]
fn clipboard_code(app: AppHandle, window: tauri::WebviewWindow) -> Option<String> {
    if window.label() != "main" {
        return None;
    }
    let state = app.state::<StateRef>();
    let db = state.lib.read().ok()?.clone();
    #[cfg(not(feature = "smoke"))]
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    #[cfg(feature = "smoke")]
    let text = format!(
        "分享 {} 试试",
        data::list(&db["comps"]).iter().find_map(data::code)?
    );
    let shares = data::share_texts(&text);
    if !shares.is_empty() {
        return Some(shares.join("\n"));
    }
    // A bare token can be unrelated clipboard data. Only return an existing library code.
    let token = text.trim();
    if !(8..=200).contains(&token.len()) || !token.is_ascii() {
        return None;
    }
    data::list(&db["comps"])
        .iter()
        .filter_map(data::code)
        .find(|s| s.rsplit('#').next() == Some(token))
        .map(str::to_owned)
}

#[tauri::command]
pub fn dispatch(
    app: AppHandle,
    window: tauri::WebviewWindow,
    msg: Value,
) -> std::result::Result<(), String> {
    if window.label() != "main" {
        return Err("仅限主窗口操作".into());
    }
    route(app, msg).map_err(|e| e.to_string())
}
// Match the native surface to Windows while the first WebView frame loads.
// Leaving the theme unset lets WebView2 report later system changes as well.
fn window_background() -> tauri::window::Color {
    let light = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .unwrap_or(1);
    if light == 0 {
        tauri::window::Color(19, 24, 36, 255)
    } else {
        tauri::window::Color(238, 244, 252, 255)
    }
}

// Tao sets ICON_SMALL for Tauri's window icon. Also give the taskbar its own
// large icon, so the shell need not fall back to a previously cached shortcut.
fn set_taskbar_icon(window: &tauri::WebviewWindow) -> Result<()> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{LoadIconW, SendMessageW, ICON_BIG, WM_SETICON},
        },
    };
    let hwnd = HWND(window.hwnd()?.0);
    let resource = tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID;
    unsafe {
        // Integer resource ID (MAKEINTRESOURCEW), not a string address.
        // LoadIconW returns a shared icon valid for the lifetime of the module.
        let module = HINSTANCE(GetModuleHandleW(None)?.0);
        let icon = LoadIconW(Some(module), PCWSTR(resource as usize as _))?;
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(icon.0 as _)),
        );
    }
    Ok(())
}

pub fn run(base: PathBuf) {
    let cache = base.join("data");
    let dir = cache.clone();
    let db = data::load(&cache).unwrap_or(Value::Null);
    let (tx, rx) = mpsc::channel();
    let (artwork, pending_art) = mpsc::sync_channel(1);
    let state = Arc::new(Shared {
        dir: cache,
        tx,
        lib: RwLock::new(Arc::new(db)),
        hud: crate::overlay::Hub::default(),
        log: crate::diagnostics::Log::new(&base),
        epoch: AtomicU64::new(0),
        live: AtomicBool::new(false),
        busy: AtomicBool::new(false),
        playing: AtomicBool::new(false),
    });
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let app2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(win) = app2.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            });
        }))
        .manage(state.clone())
        .manage(ArtworkQueue(artwork))
        .manage(crate::app_update::Updates::new(&base))
        .invoke_handler(tauri::generate_handler![
            dispatch,
            clipboard_code,
            crate::roster_file::read_rosters,
            crate::roster_file::write_rosters
        ])
        .register_uri_scheme_protocol("portrait", move |_, req| {
            let key = req.uri().path().trim_start_matches('/');
            let response = tauri::http::Response::builder().header("Content-Type", "image/png");
            #[cfg(feature = "smoke")]
            if key == "fixture.png" {
                return response
                    .body(std::fs::read(dir.join("fixture.png")).unwrap())
                    .unwrap();
            }
            if data::is_icon(key) {
                if let Ok(bytes) = std::fs::read(dir.join("img").join(key)) {
                    return response
                        .header("Cache-Control", "private, max-age=3600")
                        .body(bytes)
                        .unwrap();
                }
            }
            response
                .status(404)
                .header("Cache-Control", "no-store")
                .body(Vec::new())
                .unwrap()
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let work = app
                .primary_monitor()?
                .map(|m| {
                    let area = m.work_area();
                    (
                        (area.size.width as f64 / m.scale_factor() - 48.).clamp(600., 1336.),
                        (area.size.height as f64 / m.scale_factor() - 86.).clamp(500., 815.),
                    )
                })
                .unwrap_or((1336., 815.));
            let window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .initialization_script(crate::season_rules::init_script())
                    .title("金铲铲搭子 - Golden Spatula Buddy")
                    .decorations(false)
                    .shadow(true)
                    .background_color(window_background())
                    .data_directory(base.join("webview"))
                    .inner_size(work.0, work.1)
                    .min_inner_size(work.0.min(800.), work.1.min(590.))
                    .center()
                    .on_navigation(|uri| {
                        uri.host_str() == Some("tauri.localhost") || uri.scheme() == "tauri"
                    })
                    .build()?;
            window.on_window_event(|event| {
                if matches!(
                    event,
                    tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
                ) {
                    crate::coach::cancel_poster();
                }
            });
            let _ = set_taskbar_icon(&window);
            crate::overlay::load_fonts(&handle);
            state.hud.launch(state.dir.join("img"), handle.clone());
            // One writer for the icon cache. Repeated syncs queue at most one
            // pass over the latest catalogue and never wait for the image CDN.
            let art_app = handle.clone();
            thread::spawn(move || {
                low_priority();
                while pending_art.recv().is_ok() {
                    complete_art(&art_app, &art_app.state::<StateRef>());
                }
            });
            worker::launch(handle, state, rx);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("金铲铲搭子启动失败");
}
