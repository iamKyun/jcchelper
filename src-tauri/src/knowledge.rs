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

struct Fact {
    comp: String,
    kind: &'static str,
    title: String,
    body: String,
    url: String,
    // Fixed source dates are content. Local refresh dates are not.
    published: Option<&'static str>,
}

// Generate the public rows once at startup or after a library change. A
// same-patch refresh can change the sample, roles or equipment without
// changing any guide. Live lookups never walk the library.
fn facts(lib: &V) -> Result<Vec<Fact>> {
    let set = lib["set"].as_u64().context("无赛季")?;
    let v = s(&lib["version"]);
    ensure!(
        !v.is_empty()
            && list(&lib["comps"])
                .iter()
                .any(|c| valid_comp_id(s(&c["compId"]))),
        "缺少有效的阵容资料"
    );
    let mut rows = Vec::new();
    let mut insert = |id: &str, kind, title: &str, body: &str, url: &str, published| {
        rows.push(Fact {
            comp: id.to_owned(),
            kind,
            title: title.to_owned(),
            body: body.to_owned(),
            url: url.to_owned(),
            published,
        });
    };
    for &(key, title, body) in strategy::RULES {
        insert(key, strategy::SOURCE, title, body, "", Some(""));
    }
    for g in guides::GUIDES.iter().filter(|g| g.units.is_empty()) {
        insert("", guides::SOURCE, &g.title(), g.note, g.url, Some(g.date));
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
            None,
        );
        if let Some((title, body)) = guide_entry(lib, c) {
            insert(id, GUIDE_SOURCE, &title, &body, &url, None);
        }
        if let Some(note) = routes::plan(lib, c) {
            insert(
                id,
                routes::SOURCE,
                &format!("{name} · 阵容运营"),
                &note,
                &url,
                None,
            );
        }
        if let Some(note) = transition(lib, c) {
            insert(
                id,
                "本地推算",
                &format!("{name} · 过渡与留牌"),
                &note,
                &url,
                None,
            );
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
                        None,
                    );
                }
            }
        }
        for g in guides::GUIDES
            .iter()
            .filter(|g| !g.units.is_empty() && g.fits(lib, c))
        {
            insert(id, guides::SOURCE, &g.title(), g.note, g.url, Some(g.date));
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
                    Some("2026-12-07"),
                );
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
            Some("2026-12-03"),
        );
        insert(
            "",
            "赛季机制",
            "S19 · 棱彩任务",
            "通过对应强化开启任务，达成额外要求才能领取棱彩奖励。仅凑齐羁绊不等于完成任务。",
            SEASON,
            Some("2026-12-03"),
        );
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
                    None,
                );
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
                    Some("19.2d"),
                );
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
                None,
            );
        }
    }
    Ok(rows)
}

// library.json and SQLite commit separately. Compare the effective output,
// including order and extra rows, even when both files advertise the same patch.
fn matches(db: &Connection, version: &str, expected: &[Fact]) -> Result<bool> {
    let revision: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if revision != REVISION {
        return Ok(false);
    }
    let mut query =
        db.prepare("SELECT version,comp,kind,heading,body,url,stamp FROM facts ORDER BY rowid")?;
    let mut rows = query.query([])?;
    for fact in expected {
        let Some(row) = rows.next()? else {
            return Ok(false);
        };
        for (i, text) in [
            version,
            &fact.comp,
            fact.kind,
            &fact.title,
            &fact.body,
            &fact.url,
        ]
        .into_iter()
        .enumerate()
        {
            if row.get_ref(i)?.as_str().ok() != Some(text) {
                return Ok(false);
            }
        }
        let Ok(date) = row.get_ref(6)?.as_str() else {
            return Ok(false);
        };
        if fact.published.is_some_and(|published| date != published) {
            return Ok(false);
        }
    }
    Ok(rows.next()?.is_none())
}

fn refresh(dir: &Path, db: &mut Connection, lib: &V) -> Result<usize> {
    let version = s(&lib["version"]);
    let expected = facts(lib)?;
    let count = expected.len();
    if matches(db, version, &expected)? {
        return Ok(count);
    }
    let date = s(&lib["updated"]).get(..10).unwrap_or("");
    let tx = db.transaction()?;
    tx.execute("DELETE FROM facts", [])?;
    {
        let mut add = tx.prepare("INSERT INTO facts VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
        for fact in expected {
            add.execute(params![
                version,
                fact.comp,
                fact.kind,
                fact.title,
                fact.body,
                fact.url,
                fact.published.unwrap_or(date)
            ])?;
        }
    }
    ensure!(
        tx.query_row("SELECT COUNT(*) FROM facts", [], |r| r.get::<_, usize>(0))? == count,
        "知识库写入不完整"
    );
    tx.pragma_update(None, "user_version", REVISION)?;
    tx.commit()?;
    retrieval::invalidate(dir);
    let _ = db.execute_batch("PRAGMA optimize;");
    Ok(count)
}

#[cfg(test)]
pub fn sync(dir: &Path, lib: &V) -> Result<usize> {
    refresh(dir, &mut open(dir)?, lib)
}

pub fn summary(dir: &Path, lib: &V) -> Result<V> {
    let version = s(&lib["version"]);
    let mut db = open(dir)?;
    let count = refresh(dir, &mut db, lib)?;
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
        "facts {n}, DataTFT guides {}",
        head["counts"][GUIDE_SOURCE].as_u64().unwrap_or_default()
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
fn same_patch_snapshot_rechecks_facts_without_rewriting_for_timestamps() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut lib = json!({
        "set":19,"version":"19.2d","updated":"2027-01-02","provider":"datatft",
        "heroes":[{"id":"101","name":"主力"},{"id":"102","name":"前排"}],
        "items":[{"id":"201","name":"旧装备"},{"id":"202","name":"新装备"}],
        "comps":[{"compId":"71","name":"同名阵容","kind":"guide",
            "heroes":[{"heroId":"101","heroName":"主力","isCarry":true},{"heroId":"102","heroName":"前排"}],
            "sampleCount":10,"top4Rate":44.5,"equips":[{"heroId":"101","equipId":"201"}],
            "strategyGuide":{"core":"优先留前排"}}]
    });
    crate::data::test_stamp_guide(&mut lib, 0);
    let initial = summary(dir, &lib)?;
    let db = open(dir)?;
    // Fail on writes so that equality cannot accidentally hide a needless rebuild.
    db.execute_batch(
        "CREATE TRIGGER keep_facts BEFORE DELETE ON facts
                      BEGIN SELECT RAISE(ABORT, 'unexpected rewrite'); END;",
    )?;
    lib["updated"] = json!("2027-01-03");
    lib["asOf"] = json!(12345);
    lib["strategyRevision"] = json!(12345);
    lib["comps"][0]["strategySync"] = json!({"checked":12345});
    assert_eq!(summary(dir, &lib)?, initial);
    db.execute_batch("DROP TRIGGER keep_facts")?;
    let current =
        || -> Result<String> { Ok(s(&for_comp(dir, "19.2d", "71")?[0]["body"]).to_owned()) };
    assert!(current()?.contains("旧装备"));
    let old = search(dir, "19.2d", "旧装备")?;
    assert!(list(&old).iter().any(|r| r["id"] == "71"));
    // The rankings and composition ID can be unchanged while only a public
    // sample or the carry's recommended item changes.
    lib["comps"][0]["sampleCount"] = json!(11);
    assert_eq!(summary(dir, &lib)?["count"], initial["count"]);
    assert!(current()?.contains("统计样本 11 局"));
    lib["comps"][0]["top4Rate"] = json!(50.25);
    summary(dir, &lib)?;
    assert!(current()?.contains("前四率 50.25%"));
    lib["comps"][0]["equips"][0]["equipId"] = json!("202");
    summary(dir, &lib)?;
    assert!(current()?.contains("新装备") && !current()?.contains("旧装备"));
    assert!(list(&search(dir, "19.2d", "新装备")?).iter().any(|r| {
        r["id"] == "71" && r["source"] == "DataTFT" && s(&r["body"]).contains("新装备")
    }));
    assert_eq!(
        browse(dir, "19.2d", GUIDE_SOURCE, 0)?[0]["body"],
        "核心思路　优先留前排"
    );
    Ok(())
}

#[test]
fn interrupted_or_incomplete_knowledge_refresh_is_repaired_on_reopen() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut lib = json!({"set":19,"version":"19.2d","updated":"2027-01-02",
        "heroes":[{"id":"101","name":"主力","price":3}],
        "comps":[{"compId":"71","name":"旧名称","heroes":[{"heroId":"101","heroName":"主力","isCarry":true}]}]});
    let initial = summary(dir, &lib)?;
    let db = open(dir)?;
    // Simulate a crash after library.json was replaced but before the new
    // transaction finished. The last complete index must still be readable.
    lib["comps"][0]["name"] = json!("新名称");
    for action in ["RAISE(ABORT, 'interrupted')", "RAISE(IGNORE)"] {
        db.execute_batch(&format!(
            "CREATE TRIGGER interrupt BEFORE INSERT ON facts WHEN NEW.kind='弈子'
                          BEGIN SELECT {action}; END;"
        ))?;
        assert!(summary(dir, &lib).is_err());
        assert_eq!(for_comp(dir, "19.2d", "71")?[0]["title"], "旧名称");
        db.execute_batch("DROP TRIGGER interrupt")?;
    }
    let expected = summary(dir, &lib)?;
    assert_eq!(initial["count"], expected["count"]);
    assert_eq!(for_comp(dir, "19.2d", "71")?[0]["title"], "新名称");
    for sql in [
        "UPDATE facts SET body='错误内容' WHERE kind='弈子'",
        "UPDATE facts SET stamp=NULL WHERE kind='弈子'",
        "DELETE FROM facts WHERE kind='弈子'",
        "INSERT INTO facts SELECT * FROM facts WHERE kind='弈子'",
        "UPDATE facts SET stamp='过期' WHERE kind='运营参考'",
    ] {
        db.execute_batch(sql)?;
        assert_eq!(summary(dir, &lib)?, expected, "{sql}");
        let rows = browse(dir, "19.2d", "弈子", 0)?;
        assert_eq!(list(&rows).len(), 1);
        assert!(s(&rows[0]["body"]).contains("3 费"));
    }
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
