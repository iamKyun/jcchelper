use crate::data::{list, valid_comp_id};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value as V};
use std::{path::Path, time::Duration};

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn open(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("knowledge.sqlite3"))?;
    db.busy_timeout(Duration::from_secs(4))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS facts(version TEXT,comp TEXT,kind TEXT,heading TEXT,body TEXT,url TEXT,stamp TEXT);
      CREATE INDEX IF NOT EXISTS scope ON facts(version,comp);")?;
    Ok(db)
}

pub(crate) mod guides;
pub(crate) mod routes;
pub(crate) mod strategy;
const REVISION: i64 = 11;
pub(crate) const GUIDE_SOURCE: &str = "DataTFT 攻略";
const SEASON: &str = "https://weibo.com/ttarticle/p/show?id=2309405371782596264153";
const STARTERS: &str = "https://post.smzdm.com/p/az8zx6p5/";
const VAYNE: &str = "https://shouyou.3dmgame.com/gl/645250.html";

pub fn reference_allowed(url: &str) -> bool {
    crate::data::allowed_url(url)
        || matches!(url, SEASON | STARTERS | VAYNE)
        || guides::GUIDES.iter().any(|g| g.url == url)
}

fn transition(lib: &V, c: &V) -> Option<String> {
    let stage = list(&c["steps"])
        .iter()
        .filter(|s| {
            matches!(s["peopleNum"].as_u64(), Some(4 | 5)) && !list(&s["builds"]).is_empty()
        })
        .min_by_key(|s| s["peopleNum"].as_u64())?;
    let build = list(&stage["builds"])
        .iter()
        .filter(|b| {
            b["sampleCount"].as_u64().unwrap_or_default() > 0 && !list(&b["heroes"]).is_empty()
        })
        .max_by_key(|b| b["sampleCount"].as_u64())?;
    let mut keep = vec![];
    let mut start = vec![];
    for h in list(&build["heroes"]) {
        let id = &h["heroBaseId"];
        let hero = list(&lib["heroes"]).iter().find(|x| x["id"] == *id)?;
        let name = hero["name"].as_str()?;
        start.push(name);
        if list(&c["heroes"]).iter().any(|u| u["heroId"] == *id) {
            keep.push(name);
        }
    }
    let mut note = format!(
        "{} 人口可用{}过渡（{} 局样本）。",
        stage["peopleNum"],
        start.join("、"),
        build["sampleCount"]
    );
    if !keep.is_empty() {
        note.push_str(&format!("{}能留到成型。", keep.join("、")));
    }
    let chase = list(&c["heroes"])
        .iter()
        .filter(|u| {
            u["heroStarNum"] == 3
                && u["price"].as_u64().is_some_and(|p| p <= 3)
                && (u["isCore"] == true || u["isCarry"] == true)
        })
        .filter_map(|u| u["heroName"].as_str())
        .collect::<Vec<_>>();
    if !chase.is_empty() {
        note.push_str(&format!("来牌顺再追三星{}。", chase.join("、")));
    }
    Some(note)
}

// Public commentary has its own read-only group. The coach selects its
// stage from the checked library, never from arbitrary index matches.
fn guide_entry(lib: &V, c: &V) -> Option<(String, String)> {
    let guide = crate::data::strategy_guide(lib, c)?;
    let body = [
        ("core", "核心思路"),
        ("open", "开局条件"),
        ("early", "前期"),
        ("mid", "中期"),
        ("late", "后期"),
    ]
    .into_iter()
    .filter_map(|(key, label)| {
        let text = s(&guide[key]);
        (!text.is_empty()).then(|| format!("{label}　{text}"))
    })
    .collect::<Vec<_>>()
    .join("\n");
    (!body.is_empty()).then(|| (format!("{} · {GUIDE_SOURCE}", s(&c["name"])), body))
}

// library.json and the SQLite transaction are independent. A crash or an
// offline cache recovery can change the text without changing the patch.
// Compare the small public group exactly. No timestamps, private notes or
// network requests participate in this check.
fn guides_match(db: &Connection, lib: &V) -> Result<bool> {
    let mut q = db.prepare(
        "SELECT comp,heading,body,url FROM facts WHERE version=?1 AND kind=?2 ORDER BY rowid",
    )?;
    let mut existing = q.query(params![s(&lib["version"]), GUIDE_SOURCE])?;
    for c in list(&lib["comps"]) {
        let Some((title, body)) = guide_entry(lib, c) else {
            continue;
        };
        let Some(row) = existing.next()? else {
            return Ok(false);
        };
        let id = s(&c["compId"]);
        if row.get_ref(0)?.as_str()? != id
            || row.get_ref(1)?.as_str()? != title
            || row.get_ref(2)?.as_str()? != body
            || row.get_ref(3)?.as_str()? != crate::data::comp_url(id)
        {
            return Ok(false);
        }
    }
    Ok(existing.next()?.is_none())
}

pub fn sync(dir: &Path, lib: &V) -> Result<usize> {
    let set = lib["set"].as_u64().context("无赛季")?;
    let v = s(&lib["version"]);
    let mut db = open(dir)?;
    let tx = db.transaction()?;
    const ADD: &str = "INSERT INTO facts VALUES(?1,?2,?3,?4,?5,?6,?7)";
    let insert = |id: &str,
                  kind: &str,
                  title: &str,
                  body: &str,
                  url: &str,
                  stamp: &str|
     -> rusqlite::Result<usize> {
        tx.prepare_cached(ADD)?
            .execute(params![v, id, kind, title, body, url, stamp])
    };
    let date = s(&lib["updated"]).get(..10).unwrap_or("");
    ensure!(
        !v.is_empty()
            && list(&lib["comps"])
                .iter()
                .any(|c| valid_comp_id(s(&c["compId"]))),
        "缺少有效的阵容资料"
    );
    tx.execute("DELETE FROM facts", [])?;
    for &(key, title, body) in strategy::RULES {
        insert(key, strategy::SOURCE, title, body, "", "")?;
    }
    for g in guides::GUIDES.iter().filter(|g| g.units.is_empty()) {
        insert("", guides::SOURCE, &g.title(), g.note, g.url, g.date)?;
    }
    for c in list(&lib["comps"]) {
        let id = s(&c["compId"]);
        if !valid_comp_id(id) {
            continue;
        }
        let url = crate::data::comp_url(id);
        let name = s(&c["name"]);
        let carry = routes::lead(c);
        let main = carry.map(|h| s(&h["heroName"])).unwrap_or("未标注");
        let mut targets = vec![];
        for eq in list(&c["equips"]) {
            if carry.is_some_and(|h| eq["heroId"] == h["heroId"]) {
                if let Some(it) = list(&lib["items"])
                    .iter()
                    .find(|it| eq["equipId"] == it["id"])
                {
                    targets.push(s(&it["name"]));
                }
            }
        }
        let aug = list(&c["augments"])
            .iter()
            .filter_map(V::as_str)
            .take(4)
            .collect::<Vec<_>>();
        let mut lines = vec![format!("主力 {main}")];
        if !targets.is_empty() {
            lines.push(format!("推荐装备 {}", targets.join("、")));
        }
        if !aug.is_empty() {
            lines.push(format!("推荐强化 {}", aug.join("、")));
        }
        if let Some(count) = c["sampleCount"].as_u64() {
            lines.push(format!("统计样本 {count} 局"));
        }
        if let Some(value) = c["top4Rate"].as_f64() {
            lines.push(format!("前四率 {value}%"));
        }
        insert(
            id,
            "DataTFT",
            name,
            &format!("{}。", lines.join("。")),
            &url,
            date,
        )?;
        if let Some((title, body)) = guide_entry(lib, c) {
            insert(id, GUIDE_SOURCE, &title, &body, &url, date)?;
        }
        if let Some(note) = routes::plan(lib, c) {
            insert(
                id,
                routes::SOURCE,
                &format!("{name} · 阵容运营"),
                &note,
                &url,
                date,
            )?;
        }
        if let Some(note) = transition(lib, c) {
            insert(
                id,
                "本地推算",
                &format!("{name} · 过渡与留牌"),
                &note,
                &url,
                date,
            )?;
        }
        for stage in list(&c["steps"]) {
            let level = stage["peopleNum"].as_u64().unwrap_or(0);
            for b in list(&stage["builds"]) {
                let units = list(&b["heroes"])
                    .iter()
                    .filter_map(|h| {
                        list(&lib["heroes"])
                            .iter()
                            .find(|x| x["id"] == h["heroBaseId"])
                            .map(|x| s(&x["name"]))
                    })
                    .collect::<Vec<_>>();
                if !units.is_empty() {
                    insert(
                        id,
                        "过渡样本",
                        &format!("{name} · {level} 人口"),
                        &format!(
                            "{}。样本 {}{}。",
                            units.join("、"),
                            b["sampleCount"],
                            b["avgPlacement"]
                                .as_f64()
                                .map(|n| format!("，均排 {n:.2}"))
                                .unwrap_or_default()
                        ),
                        &url,
                        date,
                    )?;
                }
            }
        }
        for g in guides::GUIDES
            .iter()
            .filter(|g| !g.units.is_empty() && g.fits(lib, c))
        {
            insert(id, guides::SOURCE, &g.title(), g.note, g.url, g.date)?;
        }
        if set == 19 && v == "19.2d" {
            let tip=match (name,main) {
                ("爵士金克丝","金克丝")=>Some("芸阿娜可以先拿物理装。中期能稳血就先存钱，满足解锁条件后再换金克丝。"),
                ("编舞阿狸","阿狸")=>Some("先用拉克丝消化法装，坦装给蕾欧娜。八级补齐两星前排和阿狸再考虑升九。"),
                ("五杀摇滚"|"爵士天使","凯尔")=>Some("前期五杀牌多时用纳尔过渡，先做凯尔解锁任务。前排没稳住就先补质量，别急着冲九。"),
                _=>None,
            };
            if let Some(note) = tip {
                insert(
                    id,
                    "社区攻略",
                    &format!("{name} · S19 开季参考"),
                    note,
                    STARTERS,
                    "2026-12-07",
                )?;
            }
        }
    }
    if set == 19 {
        insert(
            "",
            "赛季机制",
            "S19 · 弈子解锁",
            "任务完成后，下次刷新商店会出现目标弈子。先留足买牌金币，未确认完成时避免盲搜。",
            SEASON,
            "2026-12-03",
        )?;
        insert(
            "",
            "赛季机制",
            "S19 · 棱彩任务",
            "通过对应强化开启任务，达成额外要求才能领取棱彩奖励。仅凑齐羁绊不等于完成任务。",
            SEASON,
            "2026-12-03",
        )?;
        for t in list(&lib["traits"]) {
            let rule = s(&t["rule"]);
            let tiers = s(&t["tiers"]);
            let text = if !tiers.is_empty() && tiers != rule {
                format!("{rule}  {tiers}")
            } else {
                rule.to_owned()
            }
            .replace('|', "　");
            if !text.trim().is_empty() {
                insert(
                    "",
                    "羁绊机制",
                    s(&t["name"]),
                    &text,
                    crate::data::DATABASE_URL,
                    date,
                )?;
            }
        }
    }
    for (key, kind) in [("augments", "强化"), ("items", "装备"), ("heroes", "弈子")] {
        for item in list(&lib[key]) {
            if key == "heroes" && item["corrected"] == true {
                insert(
                    "",
                    "条件补充",
                    "薇恩 · 解锁星级",
                    "7 级起，摇滚恶魔或花式射手的不同弈子合计 5 星。",
                    VAYNE,
                    "19.2d",
                )?;
            }
            let body = if key == "heroes" {
                format!(
                    "{} 费　{}　{}",
                    item["price"],
                    list(&item["traits"])
                        .iter()
                        .filter_map(V::as_str)
                        .collect::<Vec<_>>()
                        .join("、"),
                    s(&item["unlock"])
                )
            } else {
                format!("{} {}", s(&item["basicDesc"]), s(&item["descText"]))
            };
            let mut body = body.trim().to_owned();
            if key == "heroes" && !s(&item["skill"]).is_empty() {
                body.push_str(&format!(
                    "　{} · {}　{}",
                    s(&item["role"]),
                    s(&item["skill"]),
                    s(&item["skillText"])
                ));
            }
            insert(
                "",
                kind,
                s(&item["name"]),
                body.trim(),
                crate::data::DATABASE_URL,
                date,
            )?;
        }
    }
    tx.pragma_update(None, "user_version", REVISION)?;
    tx.commit()?;
    retrieval::invalidate(dir);
    let _ = db.execute_batch("PRAGMA optimize;");
    Ok(db.query_row("SELECT count(*) FROM facts", [], |r| r.get(0))?)
}
pub fn summary(dir: &Path, lib: &V) -> Result<V> {
    let version = s(&lib["version"]);
    let db = open(dir)?;
    let count = db.query_row(
        "SELECT count(1) FROM facts WHERE version=?1",
        [version],
        |r| r.get::<_, usize>(0),
    )?;
    let revision: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let count = if count == 0 || revision != REVISION || !guides_match(&db, lib)? {
        sync(dir, lib)?
    } else {
        count
    };
    let mut stmt=db.prepare("SELECT comp,kind,heading,body,url,stamp FROM facts WHERE version=?1 AND kind IN ('DataTFT','本地推算','社区攻略','教练策略','阵容运营','运营参考') ORDER BY CASE kind WHEN '社区攻略' THEN 2 WHEN '本地推算' THEN 3 WHEN '教练策略' THEN 5 ELSE 4 END, rowid")?;
    let mut records = vec![];
    for row in stmt.query_map([version],|r|Ok(json!({"id":r.get::<_,String>(0)?,"source":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"body":r.get::<_,String>(3)?,"url":r.get::<_,String>(4)?,"date":r.get::<_,String>(5)?})))?{records.push(row?);}
    for row in &mut records {
        guides::attach(row);
    }
    let mut counts = std::collections::BTreeMap::new();
    let mut groups =
        db.prepare("SELECT kind,count(*) FROM facts WHERE version=?1 GROUP BY kind")?;
    for row in groups.query_map([version], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, usize>(1)?))
    })? {
        let (name, size) = row?;
        counts.insert(name, size);
    }
    Ok(json!({"version":version,"count":count,"counts":counts,"entries":records}))
}

// The overview already contains the strategies. Load long, read-only sections
// only on expansion, keeping the order stable across successive pages.
pub fn browse(dir: &Path, version: &str, kind: &str, offset: usize) -> Result<V> {
    if !matches!(
        kind,
        GUIDE_SOURCE | "过渡样本" | "弈子" | "强化" | "装备" | "羁绊机制" | "赛季机制" | "条件补充"
    ) {
        return Ok(json!([]));
    }
    let db = open(dir)?;
    let mut q = db.prepare(
        "SELECT comp,heading,body,url,stamp FROM facts WHERE version=?1 AND kind=?2
         ORDER BY rowid LIMIT 16 OFFSET ?3",
    )?;
    let rows = q.query_map(params![version, kind, offset], |r| {
        Ok(json!({"id":r.get::<_,String>(0)?, "source":kind, "title":r.get::<_,String>(1)?,
            "body":r.get::<_,String>(2)?, "url":r.get::<_,String>(3)?, "date":r.get::<_,String>(4)?}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(V::Array(rows))
}
// A similar name or a higher-scoring candidate must not replace the lock.
// Use the version/comp index and leave fuzzy search to explicit queries.
pub(crate) fn for_comp(dir: &Path, version: &str, id: &str) -> Result<V> {
    let db = open(dir)?;
    let mut q=db.prepare("SELECT kind,heading,body,stamp FROM facts WHERE version=?1 AND comp=?2
        AND kind IN ('DataTFT','本地推算','社区攻略','阵容运营') ORDER BY CASE kind WHEN 'DataTFT' THEN 0 WHEN '阵容运营' THEN 1 WHEN '社区攻略' THEN 2 ELSE 3 END, rowid LIMIT 3")?;
    let rows=q.query_map([version,id],|r|Ok(json!({"source":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,"body":r.get::<_,String>(2)?,"date":r.get::<_,String>(3)?})))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(V::Array(rows))
}
#[path = "retrieval.rs"]
mod retrieval;
pub fn search(dir: &Path, v: &str, query: &str) -> Result<V> {
    retrieval::search(dir, v, query)
}
#[test]
#[ignore = "public dataset integration"]
fn generate() -> Result<()> {
    let dir = Path::new("../.work/datatft-test");
    let lib = crate::data::load(dir).unwrap();
    let n = sync(dir, &lib)?;
    let head = summary(dir, &lib)?;
    println!(
        "facts {n}, guides {}",
        list(&head["entries"])
            .iter()
            .filter(|r| r["source"] == "本地推算")
            .count()
    );
    ensure!(
        !list(&search(dir, s(&lib["version"]), "凯尔")?).is_empty(),
        "知识检索失败"
    );
    let plans = list(&head["entries"])
        .iter()
        .filter(|r| r["source"] == routes::SOURCE)
        .collect::<Vec<_>>();
    ensure!(plans.len() == list(&lib["comps"]).len(), "阵容运营缺失");
    let unique = plans
        .iter()
        .map(|r| s(&r["body"]))
        .collect::<std::collections::HashSet<_>>();
    println!(
        "{} composition plans, {} distinct",
        plans.len(),
        unique.len()
    );
    let counts = head["counts"].as_object().context("知识库缺少分类")?;
    for (kind, key) in [
        ("DataTFT", "comps"),
        ("弈子", "heroes"),
        ("强化", "augments"),
        ("装备", "items"),
    ] {
        let expected = list(&lib[key]).len();
        ensure!(
            expected > 0 && counts[kind].as_u64() == Some(expected as u64),
            "{kind} 未完整收录"
        );
    }
    ensure!(
        counts.values().filter_map(V::as_u64).sum::<u64>() == n as u64,
        "分类计数与资料数不一致"
    );
    Ok(())
}

#[test]
fn verified_guides_are_searchable_without_leaking_into_live_routes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut lib = json!({
        "provider":"datatft","set":19,"version":"19.2d","updated":"2027-01-02",
        "heroes":[{"id":"101","name":"凯尔","price":4},{"id":"102","name":"斯维因","price":2}],
        "comps":[{"compId":"71","name":"同名阵容","kind":"guide","conditions":[],
            "heroes":[{"heroId":"101","heroName":"凯尔","isCarry":true},{"heroId":"102","heroName":"斯维因"}],
            "strategyGuide":{"core":"围绕前排","open":"留意散件","early":"先做前排装","mid":"攒钱观察同行","late":"分边站位"}}]
    });
    crate::data::test_stamp_guide(&mut lib, 0);
    let mut other = lib["comps"][0].clone();
    other["compId"] = json!("72");
    lib["comps"].as_array_mut().unwrap().push(other);
    let info = summary(dir, &lib)?;
    assert_eq!(info["counts"][GUIDE_SOURCE], 1);
    assert!(!info["entries"].to_string().contains("分边站位"));
    let rows = browse(dir, "19.2d", GUIDE_SOURCE, 0)?;
    assert_eq!(list(&rows).len(), 1);
    assert_eq!(rows[0]["id"], "71");
    assert_eq!(rows[0]["url"], crate::data::comp_url("71"));
    assert_eq!(rows[0]["body"], "核心思路　围绕前排\n开局条件　留意散件\n前期　先做前排装\n中期　攒钱观察同行\n后期　分边站位");
    assert!(list(&browse(dir, "19.2d", GUIDE_SOURCE, 1)?).is_empty());
    assert!(list(&browse(dir, "19.3", GUIDE_SOURCE, 0)?).is_empty());
    assert!(list(&search(dir, "19.2d", "攒钱观察同行")?)
        .iter()
        .any(|row| row["source"] == GUIDE_SOURCE && row["id"] == "71"));
    assert!(!for_comp(dir, "19.2d", "71")?
        .to_string()
        .contains("分边站位"));
    // Same patch and same team, but the source changed after the last
    // successful SQLite write. Reopening must repair both browse and search.
    lib["comps"][0]["strategyGuide"]["mid"] = json!("稳住血量后保留经济");
    summary(dir, &lib)?;
    assert!(s(&browse(dir, "19.2d", GUIDE_SOURCE, 0)?[0]["body"]).contains("稳住血量后保留经济"));
    assert!(list(&search(dir, "19.2d", "稳住血量后保留经济")?)
        .iter()
        .any(|r| r["source"] == GUIDE_SOURCE));
    lib["comps"][0]["name"] = json!("另一种阵容");
    summary(dir, &lib)?;
    assert!(list(&browse(dir, "19.2d", GUIDE_SOURCE, 0)?).is_empty());
    assert!(!search(dir, "19.2d", "攒钱观察同行")?
        .to_string()
        .contains(GUIDE_SOURCE));
    Ok(())
}

#[test]
fn replace_same_patch_cache_offline() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("buddy-facts-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let db = open(&dir)?;
    db.execute_batch("PRAGMA user_version=8;DELETE FROM facts;
      INSERT INTO facts VALUES ('19.2d','123','版本公告','旧改动','当期削弱','','');
      INSERT INTO facts VALUES ('19.2d','','运营参考','旧版参考','待更新','https://example.org/old-guide','2026-12-01');
      INSERT INTO facts VALUES ('19.2d','123','已停用','旧攻略','旧资料','https://example.org/retired','');")?;
    drop(db);
    assert_eq!(search(&dir, "19.2d", "旧版参考")?[0]["title"], "旧版参考");
    assert!(list(&search(&dir, "19.2d", "旧攻略")?).is_empty());
    assert!(list(&search(&dir, "19.2d", "旧改动")?).is_empty());
    let mut lib = json!({"set":19,"version":"19.2d","updated":"2026-12-25","heroes":[{"id":"1","name":"凯尔","unlock":"7级"}],
        "comps":[{"compId":"123","name":"五杀摇滚","heroes":[{"heroId":"1","heroName":"凯尔","isCarry":true}],
          "steps":[{"peopleNum":4,"builds":[{"sampleCount":14,"heroes":[{"heroBaseId":"1"}]}]}]}]});
    let rows = summary(&dir, &lib)?;
    let revision: i64 = open(&dir)?.pragma_query_value(None, "user_version", |r| r.get(0))?;
    assert_eq!(revision, REVISION);
    assert_eq!(rows["counts"]["弈子"], 1);
    assert_eq!(rows["counts"]["版本公告"], V::Null);
    assert_eq!(browse(&dir, "19.2d", "弈子", 0)?[0]["title"], "凯尔");
    for (version, kind, offset) in [
        ("19.2d", "弈子", 1),
        ("19.3", "弈子", 0),
        ("19.2d", "版本公告", 0),
    ] {
        assert_eq!(browse(&dir, version, kind, offset)?, json!([]));
    }
    let general = list(&rows["entries"])
        .iter()
        .filter(|e| e["source"] == guides::SOURCE)
        .collect::<Vec<_>>();
    assert_eq!(general.len(), 12);
    for g in guides::GUIDES.iter().filter(|g| g.units.is_empty()) {
        let entry = general.iter().find(|r| r["url"] == g.url).unwrap();
        assert_eq!(entry["title"], g.title());
        assert_eq!(entry["date"], g.date);
        assert_eq!(entry["signals"], json!(g.signals));
        assert_eq!(search(&dir, "19.2d", &g.title())?[0]["url"], g.url);
    }
    assert_eq!(
        list(&rows["entries"])
            .iter()
            .filter(|e| e["source"] == strategy::SOURCE)
            .count(),
        strategy::RULES.len()
    );
    assert_eq!(for_comp(&dir, "19.2d", "123")?[1]["source"], routes::SOURCE);
    assert_eq!(search(&dir, "19.2d", "低血稳场")?[0]["id"], "stabilize");
    assert_eq!(for_comp(&dir, "19.2d", "123")?[0]["source"], "DataTFT");
    assert!(list(&for_comp(&dir, "19.2d", "999")?).is_empty());
    assert!(list(&rows["entries"])
        .iter()
        .any(|e| e["source"] == "本地推算" && s(&e["body"]).contains("14 局样本")));
    assert!(list(&rows["entries"])
        .iter()
        .any(|e| e["source"] == "社区攻略"));
    assert_eq!(
        open(&dir)?.query_row(
            "SELECT count(*) FROM facts WHERE kind='已停用'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    assert!(sync(&dir, &json!({"set":19,"version":"19.2d","comps":[]})).is_err());
    assert_eq!(summary(&dir, &lib)?, rows);
    lib["version"] = json!("19.3");
    let next = summary(&dir, &lib)?;
    assert!(!list(&next["entries"])
        .iter()
        .any(|e| e["source"] == "社区攻略"));
    assert!(list(&search(&dir, "19.2d", "凯尔")?).is_empty());
    assert!(!reference_allowed("https://example.org/retired"));
    std::fs::remove_file(dir.join("knowledge.sqlite3"))?;
    std::fs::remove_dir(dir)?;
    Ok(())
}
