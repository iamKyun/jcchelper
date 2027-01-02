//! A copyable, versioned file for personal rosters. The renderer supplies
//! records, never a path. Other settings and match data stay on this device.
use crate::{data::valid_id, reader::vision::digest as hash, StateRef};
use anyhow::{anyhow, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{Manager, WebviewWindow};
use tempfile::NamedTempFile;
use windows::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, HANDLE},
    Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, DELETE,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    },
};

static ACCESS: Mutex<()> = Mutex::new(());
const LIMIT: usize = 32 * 1024 * 1024;
const INVALID: &str = "个人阵容文件格式有误或已损坏，未覆盖原文件";
const CONFLICT: &str = "个人阵容文件已在其他位置修改，请重新加载后再保存";
const LINK: &str = "个人阵容文件和目录不能使用链接";
const LARGE: &str = "个人阵容文件超过 32 MiB，未保存";
const READ: &str = "无法读取个人阵容，请检查文件权限或占用情况";
const WRITE: &str = "无法保存个人阵容，请检查程序目录写入权限和剩余空间";
const BUSY: &str = "个人阵容文件正被占用，请稍后再保存";
const RETRY_MS: [u64; 4] = [8, 24, 64, 128];
const TOPICS: &[&str] = &[
    "运营思路",
    "阵容分析",
    "前期过渡",
    "中期运营",
    "后期运营",
    "搜牌节奏",
    "九羁绊",
    "换人顺序",
    "史密奇上场",
    "装备分析",
    "强化符文",
    "站位分析",
    "克制分析",
    "我的备注",
];

fn roster_id(id: &str) -> bool {
    id.strip_prefix("mine-").is_some_and(|s| {
        (1..=80).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn unique_ids(list: &Value, valid: impl Fn(&str) -> bool) -> bool {
    let mut seen = HashSet::new();
    list.as_array().is_some_and(|a| {
        a.iter()
            .all(|v| v.as_str().is_some_and(|s| valid(s) && seen.insert(s)))
    })
}

fn object(v: &Value, valid: impl Fn(&str, &Value) -> bool) -> bool {
    v.as_object()
        .is_some_and(|o| o.iter().all(|(k, v)| valid(k, v)))
}

fn text(v: &Value, max: usize) -> bool {
    v.as_str()
        .is_some_and(|s| s.chars().count() <= max && !s.contains('\0'))
}

fn name(v: &Value, max: usize) -> bool {
    text(v, max) && v.as_str().is_some_and(|s| !s.trim().is_empty())
}

fn gear(v: &Value) -> bool {
    v.as_array()
        .is_some_and(|a| a.len() <= 3 && a.iter().all(|id| id.as_str().is_some_and(valid_id)))
}

fn stage(key: &str, v: &Value, edited: bool) -> bool {
    let index = match key {
        "0" => 0,
        "1" => 1,
        "2" => 2,
        _ => return false,
    };
    let Some(slots) = v["slots"].as_array().filter(|a| a.len() <= 28) else {
        return false;
    };
    let mut cells = HashSet::new();
    let mut ids = HashSet::new();
    for p in slots {
        let (Some(r @ 1..=4), Some(c @ 1..=7)) = (p["row"].as_u64(), p["col"].as_u64()) else {
            return false;
        };
        if !cells.insert((r, c))
            || !gear(&p["items"])
            || !matches!(p["stars"].as_u64(), Some(0..=4))
            || !object(p, |k, _| {
                matches!(k, "id" | "name" | "row" | "col" | "stars" | "items")
            })
        {
            return false;
        }
        match p.get("id") {
            Some(Value::String(id))
                if valid_id(id) && name(&p["name"], 80) && ids.insert(id.as_str()) => {}
            Some(Value::Null) if !edited && p["name"] == "" => (),
            _ => return false,
        }
    }
    slots.len() <= ids.len() + 3
        && v["index"] == index
        && v["population"] == ids.len()
        && gear(&v["priority"])
        && (!edited || v.get("carry").is_some())
        && object(v, |k, x| match k {
            "index" | "population" | "slots" | "priority" => true,
            "level" if edited => x.is_null() || matches!(x.as_u64(), Some(0..=10)),
            "carry" if edited => x.is_null() || x.as_str().is_some_and(|id| ids.contains(id)),
            "temporary" if !edited => unique_ids(x, |id| ids.contains(id)),
            _ => false,
        })
}

fn source(v: &Value) -> bool {
    object(v, |k, _| matches!(k, "title" | "url"))
        && text(&v["title"], 256)
        && text(&v["url"], 2048)
        && v["url"].as_str().is_some_and(|s| {
            s.starts_with("https://")
                && reqwest::Url::parse(s).is_ok_and(|url| {
                    url.has_host() && url.username().is_empty() && url.password().is_none()
                })
        })
}

// Validate shape and identifiers only. Matching heroes against the live
// catalog here would make older seasons impossible to carry forward.
fn record(v: &Value, set: u64) -> bool {
    let Some(units) = v["units"]
        .as_array()
        .filter(|a| (1..=28).contains(&a.len()))
    else {
        return false;
    };
    let mut seen = HashSet::new();
    v["set"] == set
        && name(&v["title"], 40)
        && ["notes", "changed", "tasks", "stages"]
            .iter()
            .all(|k| v.get(k).is_some())
        && units.iter().all(|u| {
            u.as_array().is_some_and(|a| a.len() == 2)
                && u[0]
                    .as_str()
                    .is_some_and(|id| valid_id(id) && seen.insert(id))
                && name(&u[1], 80)
        })
        && object(v, |k, x| match k {
            "id" | "set" | "units" | "title" => true,
            "version" | "buildVersion" => text(x, 32),
            "original" => text(x, 512),
            "sourceTitle" => text(x, 40),
            "carry" => x.is_null() || x == &units[0][0],
            "notes" => object(x, |k, t| TOPICS.contains(&k) && text(t, 800)),
            "changed" => unique_ids(x, |k| TOPICS.contains(&k)),
            "tasks" => object(x, |id, t| valid_id(id) && text(t, 180)),
            "stages" | "boards" => object(x, |index, b| stage(index, b, k == "boards")),
            "loadouts" => object(x, |id, items| valid_id(id) && gear(items)),
            "updated" => x.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991),
            "sources" => x
                .as_array()
                .is_some_and(|a| a.len() <= 8 && a.iter().all(source)),
            "edited" | "local" | "portraits" | "unitsEdited" | "estimated" | "pinned"
            | "favorite" => x.is_boolean(),
            _ => false,
        })
}

fn validate(data: &Value) -> Result<()> {
    ensure!(
        data["schema"] == 1 && object(data, |k, _| matches!(k, "schema" | "seasons")),
        INVALID
    );
    let seasons = data["seasons"].as_object().context(INVALID)?;
    for (key, season) in seasons {
        let set = key
            .parse::<u64>()
            .ok()
            .filter(|n| (1..=9999).contains(n) && n.to_string() == *key)
            .context(INVALID)?;
        ensure!(
            object(season, |k, _| matches!(k, "records" | "imported")),
            INVALID
        );
        let rows = season["records"].as_array().context(INVALID)?;
        ensure!(rows.len() <= 200, "每赛季最多保存 200 套个人阵容");
        let mut seen = HashSet::new();
        for row in rows {
            let id = row["id"]
                .as_str()
                .filter(|id| roster_id(id))
                .context(INVALID)?;
            ensure!(seen.insert(id) && record(row, set), INVALID);
        }
        // Import markers survive deletion of individual rosters.
        ensure!(unique_ids(&season["imported"], roster_id), INVALID);
    }
    Ok(())
}

// Keep the directories open without delete sharing so neither can be
// replaced by a junction while we work. A read never creates the profile.
fn profile(root: &Path, create: bool) -> Result<Option<(PathBuf, Vec<File>)>> {
    let dir = root.join("profile");
    let mut held = Vec::new();
    let mut parents: Vec<_> = root.ancestors().filter(|p| p.parent().is_some()).collect();
    parents.reverse();
    for path in parents.into_iter().chain([dir.as_path()]) {
        if path == dir && create {
            match fs::create_dir(path) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e).context(WRITE),
            }
        }
        let file = match OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
        {
            Ok(f) => f,
            Err(e) if path == dir && e.kind() == io::ErrorKind::NotFound && !create => {
                return Ok(None)
            }
            Err(e) => return Err(e).context(READ),
        };
        let meta = file.metadata().context(READ)?;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            LINK
        );
        ensure!(meta.is_dir(), INVALID);
        held.push(file);
    }
    Ok(Some((dir.join("rosters.json"), held)))
}

fn bytes(path: &Path) -> Result<Option<(String, Vec<u8>)>> {
    let file = match OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context(READ),
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns the live handle for the entire call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.context(READ)?;
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 && info.nNumberOfLinks == 1,
        LINK
    );
    let meta = file.metadata().context(READ)?;
    ensure!(meta.is_file(), INVALID);
    ensure!(meta.len() <= LIMIT as u64, LARGE);
    let mut contents = Vec::with_capacity(meta.len() as usize);
    (&file)
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut contents)
        .context(READ)?;
    ensure!(contents.len() <= LIMIT, LARGE);
    Ok(Some((hash(&contents), contents)))
}

fn load(path: &Path) -> Result<Option<(String, Value)>> {
    let Some((revision, raw)) = bytes(path)? else {
        return Ok(None);
    };
    let data = serde_json::from_slice(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw))
        .context(INVALID)?;
    validate(&data)?;
    Ok(Some((revision, data)))
}

fn read(dir: &Path) -> Result<Value> {
    let _guard = ACCESS.lock().map_err(|_| anyhow!(READ))?;
    if let Some((path, _dirs)) = profile(dir, false)? {
        if let Some((revision, data)) = load(&path)? {
            return Ok(json!({"revision": revision, "data": data}));
        }
    }
    Ok(json!({"revision": null, "data": null}))
}

fn write(dir: &Path, revision: Option<&str>, data: Value) -> Result<String> {
    let _guard = ACCESS.lock().map_err(|_| anyhow!(WRITE))?;
    write_with_wait(dir, revision, data, std::thread::sleep)
}

fn sharing_error(error: &io::Error) -> bool {
    error.raw_os_error().is_some_and(|code| {
        code == ERROR_SHARING_VIOLATION.0 as i32 || code == ERROR_LOCK_VIOLATION.0 as i32
    })
}

fn rename_error(path: &Path, error: io::Error) -> io::Error {
    // MoveFileExW can report ACCESS_DENIED when a reader omitted
    // FILE_SHARE_DELETE. Probe the same permission without deleting or
    // following anything. ACL and read-only errors are not retryable.
    if error.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32) {
        if let Err(probe) = OpenOptions::new()
            .access_mode(DELETE.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
        {
            if sharing_error(&probe) {
                return probe;
            }
        }
    }
    error
}

fn write_with_wait(
    dir: &Path,
    revision: Option<&str>,
    data: Value,
    mut wait: impl FnMut(Duration),
) -> Result<String> {
    validate(&data)?;
    if let Some(s) = revision {
        ensure!(
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            CONFLICT
        );
    }
    let mut delays = RETRY_MS.into_iter();
    loop {
        match save_once(dir, revision, &data) {
            Err(e) if e.downcast_ref::<io::Error>().is_some_and(sharing_error) => {
                let delay = delays.next().context(BUSY)?;
                wait(Duration::from_millis(delay));
            }
            result => return result,
        }
    }
}

// Each attempt starts with fresh directory and destination handles. Never
// keep a verified revision or a pending rename across the wait.
fn save_once(dir: &Path, revision: Option<&str>, data: &Value) -> Result<String> {
    let (path, _dirs) = profile(dir, revision.is_none())?.context(CONFLICT)?;
    match load(&path)? {
        Some((current, old)) => {
            // Equivalent content from another save doesn't need a rewrite.
            // JSON object key order, indentation and BOM are not user edits.
            if &old == data {
                return Ok(current);
            }
            ensure!(Some(current.as_str()) == revision, CONFLICT);
        }
        None => ensure!(revision.is_none(), CONFLICT),
    }
    let mut serialized = serde_json::to_vec_pretty(data).context(WRITE)?;
    serialized.push(b'\n');
    ensure!(serialized.len() <= LIMIT, LARGE);
    let mut temp = NamedTempFile::new_in(path.parent().context(WRITE)?).context(WRITE)?;
    temp.write_all(&serialized).context(WRITE)?;
    temp.as_file().sync_all().context(WRITE)?;
    if let Some(expected) = revision {
        // Recheck after flushing. Windows requires closing the checked
        // destination handle before the atomic rename can replace it.
        let (current, _) = bytes(&path)?.context(CONFLICT)?;
        ensure!(current == expected, CONFLICT);
        temp.persist(&path)
            .map_err(|e| rename_error(&path, e.error))
            .context(WRITE)?;
    } else {
        temp.persist_noclobber(&path)
            .map_err(|e| match e.error.kind() {
                io::ErrorKind::AlreadyExists => anyhow!(CONFLICT),
                _ => anyhow!(e.error).context(WRITE),
            })?;
    }
    Ok(hash(&serialized))
}

fn root(window: &WebviewWindow) -> Result<PathBuf, String> {
    if window.label() != "main" {
        return Err("仅主窗口可访问个人阵容".into());
    }
    window
        .state::<StateRef>()
        .dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| READ.into())
}

#[tauri::command]
pub(crate) async fn read_rosters(window: WebviewWindow) -> Result<Value, String> {
    let dir = root(&window)?;
    tauri::async_runtime::spawn_blocking(move || read(&dir))
        .await
        .map_err(|_| READ.to_owned())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn write_rosters(
    window: WebviewWindow,
    revision: Option<String>,
    data: Value,
) -> Result<String, String> {
    let dir = root(&window)?;
    tauri::async_runtime::spawn_blocking(move || write(&dir, revision.as_deref(), data))
        .await
        .map_err(|_| WRITE.to_owned())?
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn archive() -> Value {
        let slot = json!({"id":"1","name":"测试甲","row":4,"col":7,"stars":2,"items":["3","3"]});
        let row = json!({
            "id":"mine-demo","set":19,"title":"手改阵容","sourceTitle":"旧标题",
            "version":"19.2c","updated":123,"original":"1,2","carry":"1",
            "units":[["1","测试甲"],["2","测试乙"]],
            "loadouts":{"1":["3","3"],"2":[]},"changed":["我的备注"],
            "notes":{"我的备注":"第一行\n第二行"},"tasks":{"5":"临时上场"},
            "edited":true,"unitsEdited":true,"estimated":false,"local":true,
            "portraits":false,"pinned":true,"favorite":true,
            "stages":{"2":{"index":2,"population":2,"priority":["3"],"temporary":["1"],
                "slots":[slot,{"id":"2","name":"测试乙","row":1,"col":2,"items":[],"stars":0}]}},
            "boards":{
                "0":{"index":0,"population":0,"carry":null,"level":0,"slots":[],"priority":[]},
                "2":{"index":2,"population":2,"carry":"1","level":8,"priority":[],
                    "slots":[slot,{"id":"2","name":"测试乙","row":2,"col":2,"items":[],"stars":1}]}
            },
            "sources":[{"title":"资料","url":"https://example.org/article"}],"buildVersion":"19.2c"
        });
        json!({"schema":1,"seasons":{
            "18":{"records":[{"id":"mine-demo","set":18,"title":"旧阵容","units":[["3","旧弈子"]],"notes":{},"tasks":{},"stages":{},"changed":[]}],"imported":[]},
            "19":{"records":[row],"imported":["mine-demo","mine-removed"]},
            "20":{"records":[],"imported":[]}
        }})
    }

    #[test]
    fn one_portable_file_round_trips_legacy_and_edited_teams() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let path = root.join("profile/rosters.json");
        assert_eq!(read(root).unwrap(), json!({"revision": null, "data": null}));
        assert!(!root.join("profile").exists());
        let data = archive();
        let revision = write(root, None, data.clone()).unwrap();
        let raw = fs::read(&path).unwrap();
        assert_eq!(revision, hash(&raw));
        let text = std::str::from_utf8(&raw).unwrap();
        assert!(text.contains("测试乙") && text.contains("\n  \"") && text.ends_with('\n'));
        let dest = tempdir().unwrap();
        fs::create_dir(dest.path().join("profile")).unwrap();
        fs::copy(path, dest.path().join("profile/rosters.json")).unwrap();
        assert_eq!(
            read(dest.path()).unwrap(),
            json!({"revision":revision,"data":data})
        );
        let mut changed = data.clone();
        changed["seasons"]["19"]["records"] = json!([]);
        let new_revision = write(root, Some(&revision), changed.clone()).unwrap();
        assert_ne!(new_revision, revision);
        assert_eq!(read(root).unwrap()["data"], changed);
        assert_eq!(fs::read_dir(root.join("profile")).unwrap().count(), 1);
    }

    #[test]
    fn reordered_keys_and_utf8_bom_do_not_force_a_rewrite() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let data = archive();
        let old = write(root, None, data.clone()).unwrap();
        let path = root.join("profile/rosters.json");
        let raw = format!("\u{feff}{{\"seasons\":{},\"schema\":1}}", data["seasons"]);
        fs::write(&path, &raw).unwrap();
        let current = hash(raw.as_bytes());
        assert_eq!(read(root).unwrap(), json!({"revision":current,"data":data}));
        assert_eq!(write(root, Some(&old), data.clone()).unwrap(), current);
        assert_eq!(fs::read_to_string(path).unwrap(), raw);
    }

    #[test]
    fn stale_writers_cannot_replace_changed_or_deleted_records() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let first = write(root, None, archive()).unwrap();
        let saved = std::thread::scope(|s| {
            let save = |n: u64| {
                let mut data = archive();
                data["seasons"]["19"]["records"][0]["updated"] = json!(n);
                write(root, Some(&first), data)
            };
            let a = s.spawn(move || save(555));
            let b = s.spawn(move || save(666));
            let results = [a.join().unwrap(), b.join().unwrap()];
            assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
            results.into_iter().find_map(Result::ok).unwrap()
        });
        assert!(write(root, None, archive()).is_err());
        assert!(write(root, Some(&first), archive()).is_err());
        assert_eq!(read(root).unwrap()["revision"], saved);
        let path = root.join("profile/rosters.json");
        fs::remove_file(&path).unwrap();
        assert!(write(root, Some(&saved), archive()).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_brief_reader_can_release_the_roster_before_delete_is_saved() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let path = root.join("profile/rosters.json");
        let old = archive();
        let first = write(root, None, old.clone()).unwrap();
        let mut removed = old.clone();
        removed["seasons"]["19"]["records"] = json!([]);
        for share in [FILE_SHARE_READ.0, 0] {
            let mut reader = Some(
                OpenOptions::new()
                    .read(true)
                    .share_mode(share)
                    .open(&path)
                    .unwrap(),
            );
            let mut waits = vec![];
            let next = write_with_wait(root, Some(&first), removed.clone(), |delay| {
                waits.push(delay.as_millis());
                drop(reader.take().unwrap());
                assert_eq!(read(root).unwrap()["data"], old);
                assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
            })
            .unwrap();
            assert_eq!(waits, [RETRY_MS[0] as u128]);
            assert_eq!(read(root).unwrap()["data"], removed);
            assert_eq!(write(root, Some(&next), old.clone()).unwrap(), first);
        }
    }

    #[test]
    fn a_wait_never_authorizes_overwriting_a_changed_deleted_or_linked_file() {
        for action in ["edit", "delete", "hard link", "directory link"] {
            let dir = tempdir().unwrap();
            let other = tempdir().unwrap();
            let root = dir.path();
            let profile = root.join("profile");
            let path = profile.join("rosters.json");
            let first = write(root, None, archive()).unwrap();
            let mut candidate = archive();
            candidate["seasons"]["19"]["records"] = json!([]);
            let mut reader = Some(
                OpenOptions::new()
                    .read(true)
                    .share_mode(FILE_SHARE_READ.0)
                    .open(&path)
                    .unwrap(),
            );
            let prior = fs::read(&path).unwrap();
            let other_file = other.path().join("rosters.json");
            fs::write(&other_file, &prior).unwrap();
            let mut edited = archive();
            edited["seasons"]["19"]["records"][0]["updated"] = json!(666);
            let changed = serde_json::to_vec(&edited).unwrap();
            let mut linked = false;
            let failure = write_with_wait(root, Some(&first), candidate, |_| {
                drop(reader.take().unwrap());
                match action {
                    "edit" => fs::write(&path, &changed).unwrap(),
                    "delete" => fs::remove_file(&path).unwrap(),
                    "hard link" => {
                        fs::remove_file(&path).unwrap();
                        fs::hard_link(&other_file, &path).unwrap();
                    }
                    _ => {
                        fs::rename(&profile, root.join("original")).unwrap();
                        linked = std::os::windows::fs::symlink_dir(other.path(), &profile).is_ok();
                    }
                }
            })
            .unwrap_err();
            assert!(reader.is_none());
            let expected = if action == "hard link" || linked {
                LINK
            } else {
                CONFLICT
            };
            assert_eq!(failure.to_string(), expected, "{action}");
            assert_eq!(fs::read(&other_file).unwrap(), prior);
            if linked {
                fs::remove_dir(&profile).unwrap();
            }
            match action {
                "edit" => assert_eq!(fs::read(&path).unwrap(), changed),
                "delete" => assert!(!path.exists()),
                _ => {}
            }
        }
    }

    #[test]
    fn busy_wait_is_bounded_and_readonly_is_not_retried() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let path = root.join("profile/rosters.json");
        let first = write(root, None, archive()).unwrap();
        let mut candidate = archive();
        candidate["seasons"]["19"]["records"] = json!([]);
        let reader = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(&path)
            .unwrap();
        let mut waits = vec![];
        let error = write_with_wait(root, Some(&first), candidate.clone(), |d| {
            waits.push(d.as_millis() as u64)
        })
        .unwrap_err();
        assert_eq!(error.to_string(), BUSY);
        assert_eq!(waits, RETRY_MS);
        drop(reader);
        let original = fs::metadata(&path).unwrap().permissions();
        let mut readonly = original.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&path, readonly).unwrap();
        let denied = write_with_wait(root, Some(&first), candidate, |_| {
            panic!("unexpected retry")
        });
        fs::set_permissions(&path, original).unwrap();
        assert_eq!(denied.unwrap_err().to_string(), WRITE);
        assert_eq!(read(root).unwrap()["revision"], first);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn malformed_or_oversized_files_are_never_replaced() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("profile")).unwrap();
        let path = root.join("profile/rosters.json");
        for raw in [
            "",
            "{",
            r#"{"schema":2,"seasons":{}}"#,
            r#"{"schema":1,"seasons":{},"profile":"hidden"}"#,
        ] {
            fs::write(&path, raw).unwrap();
            assert!(read(root).is_err());
            assert!(write(root, Some(&hash(raw.as_bytes())), archive()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        }
        File::create(&path)
            .unwrap()
            .set_len(LIMIT as u64 + 1)
            .unwrap();
        assert_eq!(read(root).unwrap_err().to_string(), LARGE);
        assert!(write(root, None, archive()).is_err());
        assert_eq!(fs::metadata(&path).unwrap().len(), LIMIT as u64 + 1);
    }

    #[test]
    fn reject_other_settings_invalid_seasons_and_duplicate_entries() {
        let root = tempdir().unwrap();
        let mut data = archive();
        let row = &mut data["seasons"]["19"]["records"][0];
        row["sources"] = json!([]);
        row["changed"] = json!([]);
        let longest = format!("mine-{}", "a".repeat(80));
        data["seasons"]["19"]["imported"] = json!([longest]);
        validate(&data).unwrap();
        let record = data["seasons"]["19"]["records"][0].clone();
        for (pointer, replacement) in [
            ("/seasons/19/imported", json!(["mine-same", "mine-same"])),
            ("/seasons/19/imported", json!([format!("{longest}a")])),
            ("/seasons/19/records", json!([record, record])),
            ("/seasons/19/records/0/set", json!(18)),
            ("/seasons/19/records/0/id", json!("../../private")),
            ("/seasons/19/records/0/notes", json!({"apiKey":"hidden"})),
            (
                "/seasons/19/records/0/units",
                json!([["1", "甲"], ["1", "乙"]]),
            ),
            ("/seasons/19/records/0/tasks", json!({"profile":"hidden"})),
            (
                "/seasons/19/records/0/sources",
                json!([{"title":"资料","url":"file:///private"}]),
            ),
            ("/seasons/19/records/0/boards/2/slots/0/row", json!(5)),
            (
                "/seasons/19/records/0/boards/2/slots/0/items",
                json!([{"prompt":"hidden"}]),
            ),
            (
                "/seasons/19/records/0/stages/2/slots/0",
                json!({"id":"1","name":"甲","row":1,"col":2}),
            ),
        ] {
            let mut bad = data.clone();
            *bad.pointer_mut(pointer).unwrap() = replacement;
            assert!(write(root.path(), None, bad).is_err(), "{pointer}");
        }
        assert!(!root.path().join("profile").exists());
        let records = (0..201).map(|n| json!({"id":format!("mine-{n}"),"title":"旧阵容","units":[["1","甲"]],"set":19,"notes":{},"tasks":{},"stages":{},"changed":[]})).collect::<Vec<_>>();
        data["seasons"]["19"]["records"] = json!(records);
        assert!(validate(&data).is_err());
        data["seasons"]["19"]["records"]
            .as_array_mut()
            .unwrap()
            .pop();
        validate(&data).unwrap();
    }

    #[test]
    fn reject_missing_fields_required_by_the_roster_editor() {
        for (pointer, keys) in [
            ("", &["notes", "tasks", "changed", "stages"][..]),
            (
                "/stages/2",
                &["index", "priority", "population", "slots"][..],
            ),
            (
                "/boards/2",
                &["index", "priority", "population", "slots", "carry"][..],
            ),
            (
                "/stages/2/slots/0",
                &["id", "name", "items", "row", "col"][..],
            ),
            (
                "/boards/2/slots/0",
                &["id", "name", "items", "row", "col", "stars"][..],
            ),
        ] {
            for key in keys {
                let mut data = archive();
                let row = &mut data["seasons"]["19"]["records"][0];
                row.pointer_mut(pointer)
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .remove(*key);
                assert!(validate(&data).is_err(), "{pointer}/{key}");
            }
        }
    }

    #[test]
    fn refuse_hard_links_reparse_points_and_directories() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let other = tempdir().unwrap();
        let original = other.path().join("rosters.json");
        let raw = archive().to_string();
        fs::write(&original, &raw).unwrap();
        let profile = root.join("profile");
        let path = profile.join("rosters.json");
        let reject = || {
            assert!(read(root).is_err());
            assert!(write(root, None, archive()).is_err());
            assert_eq!(fs::read_to_string(&original).unwrap(), raw);
        };
        if std::os::windows::fs::symlink_dir(other.path(), &profile).is_ok() {
            reject();
            fs::remove_dir(&profile).unwrap();
        }
        fs::create_dir(&profile).unwrap();
        fs::hard_link(&original, &path).unwrap();
        reject();
        fs::remove_file(&path).unwrap();
        if std::os::windows::fs::symlink_file(&original, &path).is_ok() {
            reject();
            fs::remove_file(&path).unwrap();
        }
        fs::create_dir(path).unwrap();
        reject();
    }
}
