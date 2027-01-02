#[cfg(test)]
use anyhow::ensure;
use anyhow::Result;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::Value as V;
use std::{collections::BTreeSet, fs, path::Path, sync::LazyLock};

mod artwork;
mod catalog;
mod datatft;
mod diagrams;
mod forms;
mod guides;
mod lineup;
pub use artwork::icons;
pub use datatft::{allowed_url, comp_url, detail, retry_at, sync, DATABASE_URL, PROVIDER};

pub fn valid_comp_id(id: &str) -> bool {
    lineup::strategy_id(id) || lineup::group_id(id)
}

// Keep guide text out of the action and sample paths. Even a caller holding
// a prior composition must resolve its identity against this exact library.
pub(crate) fn strategy_guide(db: &V, c: &V) -> Option<V> {
    if db["provider"] != PROVIDER {
        return None;
    }
    let set = db["set"].as_u64()?;
    let patch = datatft::patch_for(set, db).ok()?;
    let stamp = guides::key(set, patch, c)?;
    let mut rows = list(&db["comps"])
        .iter()
        .filter(|item| item["compId"] == c["compId"]);
    let actual = rows.next()?;
    if rows.next().is_some() || guides::key(set, patch, actual)? != stamp {
        return None;
    }
    guides::verified(actual, &stamp)
}

#[cfg(test)]
pub(crate) fn test_stamp_guide(db: &mut V, index: usize) {
    let stamp = guides::key(
        db["set"].as_u64().unwrap(),
        strval(&db["version"]),
        &db["comps"][index],
    )
    .unwrap();
    db["comps"][index]["strategyKey"] = V::String(stamp);
}

// A source transition is allowed for just the reviewed pair of complete
// augment tables. Runtime checks still compare each group with current names.
pub(crate) fn compatible_augment_roster(set: u64, active: &str) -> Option<&'static str> {
    let pair = &catalog::bindings(set)["visualCompatibility"];
    (pair["active"] == active)
        .then(|| pair["trained"].as_str())
        .flatten()
}
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:【阵容码】|〖阵容码〗)#[^#\r\n]{0,100}#[A-Za-z0-9+/=_-]{8,200}$").unwrap()
});
// Only return the selected share blocks, never the surrounding chat.
pub fn share_texts(text: &str) -> Vec<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new("【阵容码】|〖阵容码〗").unwrap());
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9+/=_-]+").unwrap());
    if text.len() > 12288 {
        return Vec::new();
    }
    let text = text
        .replace(['\u{200b}', '\u{feff}', '\u{2060}'], "")
        .replace('＃', "#");
    let marks: Vec<_> = MARK.find_iter(&text).collect();
    if !(1..=8).contains(&marks.len()) {
        return Vec::new();
    }
    // Reject incomplete batches instead of silently locking the only valid entry.
    let parse = |(i, mark): (usize, &regex::Match<'_>)| -> Option<String> {
        let end = marks.get(i + 1).map_or(text.len(), |m| m.start());
        let (title, tail) = text[mark.end()..end]
            .trim_start()
            .strip_prefix('#')?
            .split_once('#')?;
        let title = title.replace(['\r', '\n'], "");
        let mut rest = tail.trim_start();
        let mut token = PART.find(rest)?.as_str().to_owned();
        // Rejoin soft-wrapped lines only when they form one complete 30-digit share ID.
        let mut joined = token.clone();
        while joined.len() < 40 {
            rest = &rest[PART.find(rest)?.end()..];
            if !rest.starts_with(char::is_whitespace) {
                break;
            }
            rest = rest.trim_start();
            let Some(part) = PART.find(rest) else { break };
            joined.push_str(part.as_str());
        }
        if joined.len() == 40
            && joined != token
            && STANDARD
                .decode(&joined)
                .is_ok_and(|v| v.len() == 30 && v.iter().all(u8::is_ascii_digit))
        {
            token = joined;
        }
        let code = format!("{}#{}#{token}", mark.as_str(), title.trim());
        CODE.is_match(&code).then_some(code)
    };
    marks
        .iter()
        .enumerate()
        .map(parse)
        .collect::<Option<_>>()
        .unwrap_or_default()
}
pub fn share_text(text: &str) -> Option<String> {
    let mut codes = share_texts(text);
    if codes.len() == 1 {
        codes.pop()
    } else {
        None
    }
}
pub fn code(c: &V) -> Option<&str> {
    c["gameCode"].as_str().filter(|s| CODE.is_match(s))
}
pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 12 && s.bytes().all(|x| x.is_ascii_digit())
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn strval(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn as_id(v: &V) -> String {
    if v.is_number() {
        v.to_string()
    } else {
        strval(v).to_owned()
    }
}
pub fn stale(db: &V) -> bool {
    db["provider"] != PROVIDER
        || guides::needs_upgrade(db)
        || db.get("heroStats").is_none()
        || (db["set"] == 19 && db["traits"][0].get("rule").is_none())
        || DateTime::parse_from_rfc3339(strval(&db["updated"]))
            .map_or(true, |t| (Utc::now() - t.to_utc()).num_hours() >= 4)
}
fn valid_position(s: &str) -> bool {
    matches!(s.as_bytes(), [b'1'..=b'4', b',', b'1'..=b'7'])
}

pub(crate) fn opening(c: &V) -> Option<&[V]> {
    let grid = c["opening"].as_array()?;
    let mut ids = BTreeSet::new();
    let mut cells = BTreeSet::new();
    (c["kind"] == "guide"
        && (2..=7).contains(&grid.len())
        && grid.iter().all(|u| {
            let id = strval(&u["heroId"]);
            let cell = strval(&u["position"]);
            valid_id(id) && ids.insert(id) && valid_position(cell) && cells.insert(cell)
        }))
    .then_some(grid.as_slice())
}

fn current_team(c: &V, heroes: &BTreeSet<&str>, items: &BTreeSet<&str>, hex: &V) -> bool {
    let id = strval(&c["compId"]);
    let group = c["kind"] == "roster";
    let units = list(&c["heroes"]);
    let mut cells = BTreeSet::new();
    let mut members = BTreeSet::new();
    if group {
        if !lineup::group_id(id)
            || !c["sampleCount"].as_u64().is_some_and(|n| n > 0)
            || !c["gameCode"].is_null()
        {
            return false;
        }
    } else if c["kind"] != "guide"
        || !lineup::strategy_id(id)
        || !c["sampleCount"].is_null()
        || (!c["gameCode"].is_null() && code(c).is_none())
    {
        return false;
    }
    (2..=12).contains(&units.len())
        && units.iter().filter(|u| u["isCarry"] == true).count() == 1
        && units.iter().all(|u| {
            let id = strval(&u["heroId"]);
            let cell = strval(&u["position"]);
            heroes.contains(id)
                && members.insert(id)
                && (u["position"].is_null()
                    || (!group && valid_position(cell) && cells.insert(cell)))
        })
        && (cells.is_empty() || cells.len() == units.len())
        && list(&c["steps"]).is_empty()
        && (c["opening"].is_null()
            || c["opening"].as_array().is_some_and(Vec::is_empty)
            || opening(c)
                .is_some_and(|grid| grid.iter().all(|u| heroes.contains(strval(&u["heroId"])))))
        && list(&c["equips"]).iter().all(|e| {
            members.contains(strval(&e["heroId"])) && items.contains(strval(&e["equipId"]))
        })
        && list(&c["conditions"])
            .iter()
            .all(|r| r["type"] == "hex" && hex[strval(&r["value"])].is_string())
        && lineup::rate(&c["avgPlacement"], 8.).is_ok_and(|r| r >= 1.)
        && lineup::rate(&c["pickRate"], 8.).is_ok()
        && lineup::rate(&c["top4Rate"], 100.).is_ok()
        && lineup::rate(&c["topRate"], 100.).is_ok()
        && c["top4Rate"].as_f64() >= c["topRate"].as_f64()
}
pub fn valid(db: &V) -> bool {
    let ids = |key: &str| {
        list(&db[key])
            .iter()
            .map(|e| strval(&e["id"]))
            .collect::<BTreeSet<_>>()
    };
    let heroes = ids("heroes");
    let items = ids("items");
    let mut seen = BTreeSet::new();
    let official = db["provider"] == PROVIDER;
    // Only the isolated replay suites can read a frozen legacy fixture. A
    // production sync never uses it to complete an incomplete new snapshot.
    let fixture = cfg!(any(test, feature = "smoke")) && db.get("provider").is_none();
    (official || fixture)
        && db["set"].is_u64()
        && heroes.len() == list(&db["heroes"]).len()
        && items.len() == list(&db["items"]).len()
        && (!official
            || (db["asOf"].is_i64()
                && db["battles"].as_u64().is_some_and(|n| n > 0)
                && datatft::valid_snapshot(db)
                && forms::valid(list(&db["heroes"]))
                && items.len() > 30
                && list(&db["augments"]).len() >= 90
                && db["hex"]
                    .as_object()
                    .is_some_and(|o| o.len() == list(&db["augments"]).len())
                && list(&db["augments"]).iter().all(|a| {
                    valid_id(strval(&a["id"])) && db["hex"][strval(&a["id"])] == a["name"]
                })))
        && db["version"].is_string()
        && list(&db["heroes"]).len() > 30
        && list(&db["traits"]).len() > 10
        && !list(&db["comps"]).is_empty()
        && list(&db["comps"]).iter().all(|c| {
            valid_comp_id(strval(&c["compId"]))
                && seen.insert(strval(&c["compId"]))
                && (!official || current_team(c, &heroes, &items, &db["hex"]))
                && c["name"].is_string()
                && (c["sampleCount"].is_u64() || c["kind"] == "guide" && c["sampleCount"].is_null())
                && c["top4Rate"].is_number()
                && c["topRate"].is_number()
                && c["avgPlacement"].is_number()
                && !list(&c["heroes"]).is_empty()
                && c["heroes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|h| valid_id(strval(&h["heroId"])))
                && ["traits", "equips", "conditions", "steps", "augments"]
                    .iter()
                    .all(|k| c[*k].is_array())
        })
        && ["heroes", "items", "traits"]
            .iter()
            .all(|k| list(&db[*k]).iter().all(|i| valid_id(strval(&i["id"]))))
}
pub(crate) fn save_guide_cache(dir: &Path, db: &V) {
    guides::save(dir, db);
}

pub fn load(dir: &Path) -> Option<V> {
    let content = fs::read(dir.join("library.json")).ok()?;
    let mut db: V = serde_json::from_slice(&content).ok().filter(valid)?;
    guides::restore(dir, &mut db);
    Some(db)
}
pub fn is_icon(s: &str) -> bool {
    static PAT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[0-9]{1,3}-[hti][0-9]{1,12}\.png$").unwrap());
    PAT.is_match(s)
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("new");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn same_fields(a: &V, b: &V, ignore: &[&str]) -> bool {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return false;
    };
    a.iter()
        .all(|(k, v)| ignore.contains(&k.as_str()) || b.get(k) == Some(v))
        && b.keys()
            .all(|k| ignore.contains(&k.as_str()) || a.contains_key(k))
}

// If all non-guide fields match, preserve the active board, editor and
// selections. Only verified, additive paragraphs may use the smaller event.
#[derive(Debug, PartialEq)]
pub(crate) enum LibraryChange<'a> {
    Checked,
    Guides(Vec<&'a V>),
    Replace,
}

fn known_check_times(row: &V) -> bool {
    row.get("strategySync").is_none_or(|s| {
        s.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| {
                matches!(k.as_str(), "checked" | "failed" | "source" | "detail") && v.is_u64()
            })
        })
    })
}

fn compatible_guide(old: &V, next: &V, db: &V) -> bool {
    let Some(set) = db["set"].as_u64() else {
        return false;
    };
    let Some(key) = guides::key(set, strval(&db["version"]), next) else {
        return false;
    };
    if db["provider"] != PROVIDER
        || next["strategyKey"] != key
        || old.get("strategyKey").is_some_and(|k| k != &key)
        || old["strategySync"]["detail"].as_u64().unwrap_or(0)
            > next["strategySync"]["detail"].as_u64().unwrap_or(0)
    {
        return false;
    }
    // A checked guide with no public text can acquire its cache key. This
    // change alone is not a new guide and needs no UI notification.
    if old.get("strategyGuide").is_none() && next.get("strategyGuide").is_none() {
        return true;
    }
    let Some(notes) = guides::verified(next, &key) else {
        return false;
    };
    notes == next["strategyGuide"]
        && old.get("strategyGuide").is_none_or(|previous| {
            old["strategyKey"] == key
                && previous.as_object().is_some_and(|m| {
                    m.iter().all(|(field, value)| {
                        value
                            .as_str()
                            .is_some_and(|s| s.is_empty() || !strval(&notes[field]).is_empty())
                    })
                })
        })
}

pub(crate) fn library_change<'a>(old: &V, db: &'a V) -> LibraryChange<'a> {
    use LibraryChange::*;
    let (before, after) = (list(&old["comps"]), list(&db["comps"]));
    if before.is_empty()
        || before.len() != after.len()
        || !same_fields(old, db, &["comps", "updated", "asOf", "strategyRevision"])
    {
        return Replace;
    }
    let mut changes = Vec::new();
    for (a, b) in before.iter().zip(after) {
        if !known_check_times(a) || !known_check_times(b) {
            return Replace;
        }
        if same_fields(a, b, &["strategySync"]) {
            continue;
        }
        if !same_fields(a, b, &["strategySync", "strategyGuide", "strategyKey"])
            || !compatible_guide(a, b, db)
        {
            return Replace;
        }
        if a["strategyGuide"] != b["strategyGuide"] {
            changes.push(b);
        }
    }
    if changes.is_empty() {
        Checked
    } else {
        Guides(changes)
    }
}

pub fn same_library(old: &V, db: &V) -> bool {
    matches!(library_change(old, db), LibraryChange::Checked)
}

// Reader::Artwork depends on the season catalog, never on guide text, a
// chosen strategy or changes in the order of the ranking.
pub(crate) fn same_artwork(old: &V, db: &V) -> bool {
    old["provider"] == PROVIDER
        && [
            "provider",
            "set",
            "version",
            "catalogAsset",
            "heroes",
            "items",
            "traits",
            "hex",
            "augments",
        ]
        .iter()
        .all(|key| old[*key] == db[*key])
}

pub fn sync_summary(db: &V, same: bool) -> String {
    let rows = list(&db["comps"]);
    let caption = if same {
        "阵容榜无变化"
    } else {
        "阵容榜已更新"
    };
    format!(
        "{caption} · {} · {} 局 · 共 {} 套",
        strval(&db["version"]),
        db["battles"],
        rows.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn leaderboard_is_scoped_and_sync_feedback_tracks_same_patch_changes() {
        let row = json!({"compId":"123","name":"无分享码","sampleCount":88,"pickRate":0.42,"top4Rate":50,"topRate":10,"avgPlacement":4.5});
        assert!(valid_comp_id("123"));
        assert!(!valid_comp_id("roster-fake"));
        assert!(!valid_id(&format!("roster-{}", "3".repeat(64))));
        let db = json!({"set":19,"version":"19.2d","comps":[row],"battles":200});
        let mut next = db.clone();
        next["updated"] = json!("different");
        assert!(sync_summary(&next, same_library(&db, &next)).contains("无变化"));
        next["comps"][0]["sampleCount"] = json!(89);
        assert!(sync_summary(&next, same_library(&db, &next)).contains("已更新"));
    }
    #[test]
    fn only_known_check_times_can_skip_a_full_library_refresh() {
        let db = json!({"provider":"datatft","set":19,"version":"19.2d","battles":200,
            "heroes":[{"name":"主力"}],"catalogAsset":"same","comps":[
                {"compId":"123","strategyKey":"bound","strategyGuide":{"mid":"优先补质量"}},
                {"compId":"456","sampleCount":88}]});
        let mut checked = db.clone();
        checked["updated"] = json!("new");
        checked["asOf"] = json!(123);
        checked["strategyRevision"] = json!(456);
        checked["comps"][0]["strategySync"] =
            json!({"checked":5,"source":9,"detail":8,"failed":12});
        assert!(same_library(&db, &checked) && same_library(&checked, &db));
        assert!(!same_library(&V::Null, &db));
        for (path, value) in [
            ("/set", json!(18)),
            ("/version", json!("19.2e")),
            ("/battles", json!(201)),
            ("/catalogAsset", json!("other")),
            ("/heroes/0/name", json!("新名")),
            ("/comps/0/strategyGuide/mid", json!("先留前排对子")),
            ("/comps/0/strategyKey", json!("changed")),
            ("/comps/1/sampleCount", json!(89)),
        ] {
            let mut next = checked.clone();
            *next.pointer_mut(path).unwrap() = value;
            assert!(!same_library(&db, &next), "{path}");
        }
        checked["comps"].as_array_mut().unwrap().reverse();
        assert!(!same_library(&db, &checked));
        checked["comps"].as_array_mut().unwrap().reverse();
        checked["comps"][0]["strategySync"]["unknown"] = json!(true);
        assert!(!same_library(&db, &checked));
    }

    #[test]
    fn guide_notifications_preserve_the_editor_only_with_the_same_game_data() {
        use LibraryChange::*;
        let first = json!({"provider":PROVIDER,"set":19,"version":"19.2d","asOf":400,
            "updated":"a","catalogAsset":"catalog","heroes":[{"id":"12"}],
            "comps":[{"kind":"guide","compId":"441","name":"剑士","gameCode":"A",
                "heroes":[{"heroId":"12","isCarry":true},{"heroId":"19"}],
                "conditions":[],"steps":[]},{"kind":"roster","compId":"456"}]});
        let mut empty = first.clone();
        let key = guides::key(19, "19.2d", &first["comps"][0]).unwrap();
        empty["comps"][0]["strategyKey"] = json!(key);
        empty["comps"][0]["strategySync"] = json!({"failed":5});
        assert_eq!(library_change(&first, &empty), Checked);
        let mut next = empty.clone();
        next["updated"] = json!("b");
        next["comps"][0]["strategyGuide"] =
            json!({"core":"双主力输出","open":"","early":"","mid":"","late":"八级搜牌"});
        next["comps"][0]["strategySync"] = json!({"checked":11,"detail":10});
        assert_eq!(
            library_change(&first, &next),
            Guides(vec![&next["comps"][0]])
        );
        assert_eq!(
            library_change(&empty, &next),
            Guides(vec![&next["comps"][0]])
        );
        assert!(same_artwork(&first, &next));
        assert_eq!(library_change(&next, &first), Replace);
        assert!(!same_artwork(&V::Null, &first));
        let mut edited = next.clone();
        edited["comps"][0]["strategyGuide"]["mid"] = json!("六级稳住前排");
        assert_eq!(
            library_change(&next, &edited),
            Guides(vec![&edited["comps"][0]])
        );
        for (path, value) in [
            ("/comps/0/strategyGuide/core", json!("")),
            (
                "/comps/0/strategyGuide/mid",
                json!("https://example.invalid"),
            ),
            ("/comps/0/strategySync/detail", json!(1)),
            ("/comps/0/strategyKey", json!("unverified")),
            ("/comps/0/gameCode", json!("B")),
            ("/comps/0/conditions", json!([{"type":"hex","value":"1"}])),
            ("/comps/0/heroes/1/heroId", json!("20")),
            ("/comps/1/compId", json!("other")),
            ("/catalogAsset", json!("other")),
            ("/version", json!("19.2e")),
            ("/heroes/0/id", json!("11")),
        ] {
            let mut other = edited.clone();
            *other.pointer_mut(path).unwrap() = value;
            assert_eq!(library_change(&next, &other), Replace, "{path}");
            assert_eq!(
                same_artwork(&next, &other),
                path.starts_with("/comps"),
                "{path}"
            );
        }
    }

    #[test]
    fn check_inputs() {
        assert!(is_icon("19-h2563.png"));
        assert!(!is_icon("../19-h2563.png"));
        let share = "【阵容码】##abcdefghi";
        assert_eq!(
            share_text(&format!("分享 {share} 快去试试")).as_deref(),
            Some(share)
        );
        let token = "MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0NTY3ODkw";
        let chat = format!(
            "群聊\n【阵容码】 ＃同名\r\n阵容＃\n{}\n{}\nw\n聊点别的",
            &token[..19],
            &token[19..39]
        );
        let expected = format!("【阵容码】#同名阵容#{token}");
        assert_eq!(share_text(&chat), Some(expected.clone()));
        assert_eq!(
            share_texts(&format!("{chat}\n{share} 分享")),
            [expected, share.into()]
        );
        assert!(share_texts(&format!("{chat}【阵容码】#截断")).is_empty());
        assert_eq!(share_text(&share.repeat(2)), None);
        assert_eq!(share_text("这是其他剪贴板内容"), None);
        assert_eq!(share_text(&format!("{share}{}", "x".repeat(200))), None);
        assert!(code(&json!({"gameCode":"【阵容码】##abcdefghi"})).is_some());
        assert!(code(&json!({"gameCode":"【阵容码】#test#bad\ncode"})).is_none());
    }
    #[test]
    #[ignore = "online DataTFT integration test"]
    fn online() -> Result<()> {
        let dir = Path::new("../.work/datatft-test");
        let old = load(dir).unwrap_or(V::Null);
        let start = std::time::Instant::now();
        let next = sync(
            dir,
            &old,
            |s| println!("{s}"),
            |db| {
                assert!(valid(db));
                println!("阵容可用 · {:?}", start.elapsed());
            },
        )?;
        println!("攻略同步完成 · {:?}", start.elapsed());
        println!("{}", sync_summary(&next, same_library(&old, &next)));
        ensure!(load(dir).is_some() && next["provider"] == PROVIDER);
        println!(
            "{} codes, {} heroes",
            list(&next["comps"])
                .iter()
                .filter(|c| code(c).is_some())
                .count(),
            list(&next["heroes"]).len()
        );
        let art = icons(
            dir,
            &next,
            || true,
            |n, total, _| println!("补充图标 {n}/{total}"),
        )?;
        println!("新增 {} 张图标，待补 {} 张", art.added, art.missing);
        Ok(())
    }
}
