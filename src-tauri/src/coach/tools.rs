use super::formation::{Layout, CELLS, NAMES};
use crate::{board_mark::BoardMark, data::list, knowledge, smeech, synergy};
use anyhow::{ensure, Context, Result};
use rig_agent::tool::{DynamicTool, ToolOutput};
use rig_core::message::ToolName;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
mod datatft;
mod markers;
mod plans;
mod rationale;
mod recovery;
mod tempo;
mod traits;

#[derive(Deserialize)]
struct Candidate {
    id: String,
    score: f64,
    rivals: u8,
    needs: u8,
}

#[derive(Deserialize)]
struct Mission {
    #[serde(flatten)]
    row: crate::reader::missions::Reading,
    #[serde(default)]
    stale: bool,
    #[serde(default)]
    seen: bool,
}

#[derive(Deserialize)]
struct Turn {
    round: String,
    level: u8,
    gold: Option<u16>,
    hp: Option<u16>,
}
#[derive(Deserialize)]
struct Change {
    kind: String,
    id: String,
    star: u8,
}

#[derive(Deserialize, Default)]
struct Timing {
    id: String,
    max: u16,
    keep: u16,
    level: bool,
    #[serde(default)]
    saving: Option<u16>,
    #[serde(default)]
    hold: bool,
    #[serde(default)]
    rush: bool,
    #[serde(default)]
    stabilize: bool,
    // ID of the confirmed carry whose price must also be reserved. This
    // belongs to the roll option only, even when another option is selected.
    pair_reserve: Option<String>,
    #[serde(default)]
    fill: String,
    #[serde(default)]
    fill_formation: Option<Layout>,
    #[serde(default)]
    checkpoint: Option<tempo::Checkpoint>,
}

#[derive(Deserialize)]
struct TraitPlan {
    goal: String,
    tracked: bool,
    board: Vec<String>,
}

struct Projection<'a> {
    before: BTreeMap<&'a str, u8>,
    after: BTreeMap<&'a str, u8>,
    bench: Vec<&'a str>,
    missing: Vec<&'a str>,
    removed: Vec<&'a str>,
    progress: Option<(u8, u8)>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Adapt {
    target: u8,
    focus: String,
    seek: String,
    front: String,
    support: String,
    gear: Vec<String>,
    seen: u16,
    contested: bool,
}

// Deliberately exclude image crops, vectors, nicknames, window and profile data.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Board {
    version: String,
    round: String,
    seconds_left: Option<u8>,
    gold: Option<u16>,
    level: Option<u8>,
    hp: Option<u16>,
    xp: Option<[u16; 2]>,
    units: Vec<String>,
    pieces: Vec<(String, bool, Option<u8>)>,
    unnamed_stars: Vec<u8>,
    field_count: Option<usize>,
    bench_count: Option<usize>,
    protected_ids: Vec<String>,
    shop: Vec<String>,
    traits: BTreeMap<String, u8>,
    items: Vec<String>,
    augments: Vec<String>,
    investment_group: bool,
    streak: Option<i16>,
    streak_manual: bool,
    scouts: Vec<tempo::Scout>,
    prior_turns: Vec<tempo::Prior>,
    choices: Vec<String>,
    confirmed: Vec<String>,
    readings: Vec<Mission>,
    progress: BTreeMap<String, String>,
    lock: String,
    lineup: Vec<String>,
    smeech: Vec<String>,
    trait_plan: Option<TraitPlan>,
    sequence: Vec<(String, Option<String>)>,
    deployment: Option<(String, Option<String>)>,
    recovery: Option<recovery::Recovery>,
    marks: Vec<BoardMark>,
    occupied: Vec<(u8, u8)>,
    pressure_side: i8,
    timing: Option<Timing>,
    plans: Option<plans::Choices>,
    shop_complete: bool,
    level_held: bool,
    swap: String,
    buyable: Vec<String>,
    transition: Vec<String>,
    formation: Option<Layout>,
    goal: String,
    candidates: Vec<Candidate>,
    local: String,
    tactics: String,
    strategies: Vec<String>,
    adapt: Option<Adapt>,
    history: Vec<Turn>,
    events: Vec<Change>,
}
impl Board {
    // Rebuild from this season's trusted names only. Never pass a share title or code to a tool.
    fn imported(&self, db: &Value) -> Result<Option<Value>> {
        if self.lock != "imported" {
            ensure!(self.lineup.is_empty(), "自选阵容未锁定");
            return Ok(None);
        }
        ensure!(
            (1..=CELLS).contains(&self.lineup.len())
                && self.candidates.first().is_some_and(|c| c.id == self.lock),
            "请核对自选阵容"
        );
        let mut heroes = Vec::new();
        for (i, id) in self.lineup.iter().enumerate() {
            ensure!(!self.lineup[..i].contains(id), "自选阵容弈子重复");
            let h = list(&db["heroes"])
                .iter()
                .find(|h| h["id"] == *id)
                .context("本赛季未找到弈子")?;
            heroes.push(json!({"heroId":id,"heroName":h["name"],"price":h["price"],"isCarry":i==0,"isCore":i==0,"heroType":0}));
        }
        Ok(Some(
            json!({"compId":"imported","name":format!("{} · 自选",text(&heroes[0]["heroName"])),"heroes":heroes}),
        ))
    }
}
struct Snapshot {
    imported: Option<Value>,
    official: super::official::Catalog,
    dir: PathBuf,
    db: Arc<Value>,
    b: Board,
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn clip(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

impl Snapshot {
    fn by_id(&self, table: &str, id: &str) -> &Value {
        if table == "comps" && id == "imported" {
            return self.imported.as_ref().unwrap_or(&Value::Null);
        }
        let key = if table == "comps" { "compId" } else { "id" };
        list(&self.db[table])
            .iter()
            .find(|v| v[key] == id)
            .unwrap_or(&Value::Null)
    }
    fn name(&self, id: &str) -> &str {
        text(&self.by_id("heroes", id)["name"])
    }
    fn shop_card(&self, name: &str) -> Option<&Value> {
        let mut matches = self
            .b
            .shop
            .iter()
            .map(|id| self.by_id("heroes", id))
            .filter(|h| !name.is_empty() && h["name"] == name);
        let card = matches.next()?;
        matches
            .all(|other| other["id"] == card["id"])
            .then_some(card)
    }
    fn target_comp(&self) -> &Value {
        let id = if self.b.lock.is_empty() {
            self.b.candidates.first().map_or("", |r| r.id.as_str())
        } else {
            &self.b.lock
        };
        self.by_id("comps", id)
    }
    fn missing_augment(&self) -> bool {
        // A share code can lock a conditional comp before its augment is
        // chosen. Neither a candidate slot nor a client score proves a pick.
        list(&self.target_comp()["conditions"]).iter().any(|r| {
            let id = text(&r["value"]);
            r["type"] == "hex"
                && (id.is_empty()
                    || text(&self.db["hex"][id]).trim().is_empty()
                    || !self.b.augments.iter().any(|a| a == id))
        })
    }
    fn mission(&self, id: &str) -> Option<&Mission> {
        if self.db["set"] != 19 {
            return None;
        }
        let mut rows = self.b.readings.iter().filter(|m| m.row.id == id);
        let m = rows.next()?;
        (rows.next().is_none()
            && m.row.valid_for(self.by_id("heroes", id))
            && (!m.seen || m.row.done)
            && !(m.stale && m.row.done))
            .then_some(m)
    }
    fn available(&self, id: &str) -> bool {
        self.b
            .units
            .iter()
            .chain(&self.b.shop)
            .chain(&self.b.confirmed)
            .any(|v| v == id)
            || self.mission(id).is_some_and(|m| m.row.done)
    }
    fn exclusive(&self, id: &str) -> bool {
        crate::season_rules::opposite_form(&self.db, id).is_some_and(|other| self.available(other))
    }
    fn pending(&self, id: &str) -> bool {
        self.db["set"] == 19
            && !self.available(id)
            && !text(&self.by_id("heroes", id)["unlock"]).is_empty()
    }
    // The named 9-unit PC plan is a temporary board, separate from the locked
    // target. Verify the roster, season, identities and breakpoints locally.
    fn smeech_active(&self) -> bool {
        !self.b.smeech.is_empty()
    }
    fn nine_goal(&self) -> bool {
        let Some(plan) = &self.b.trait_plan else {
            return false;
        };
        let hero = self.by_id("heroes", "7552");
        plan.goal == "7552"
            && self.db["set"] == 19
            && hero["name"] == "史密奇"
            && text(&hero["unlock"]).starts_with("9级起;激活9个及以上的非单人羁绊")
            && (plan.tracked
                || self.smeech_active()
                || list(&self.target_comp()["heroes"]).iter().any(|u| {
                    u["heroId"] == "7552" && u["heroType"].as_u64().unwrap_or_default() == 0
                }))
    }
    fn solving(&self) -> bool {
        self.nine_goal()
            && self.b.level.is_some_and(|n| (9..=10).contains(&n))
            && !self.available("7552")
    }
    fn waiting_for_nine(&self) -> bool {
        self.mission("7552")
            .is_some_and(|m| !m.stale && m.row.current == Some(9))
            || list(&self.db["traits"])
                .iter()
                .filter(|t| {
                    let tiers = text(&t["numList"]);
                    let min = tiers.split('|').next().and_then(|n| n.parse::<u8>().ok());
                    min.is_some_and(|n| {
                        n > 0
                            && (n > 1 || tiers.contains('|'))
                            && self.b.traits.get(text(&t["name"])).is_some_and(|v| *v >= n)
                    })
                })
                .take(9)
                .count()
                == 9
    }
    fn verified_field(&self) -> Option<BTreeMap<&str, u8>> {
        let b = &self.b;
        let mut field = BTreeMap::new();
        for (id, _, star) in b.pieces.iter().filter(|p| !p.1) {
            let n @ 1..=3 = (*star)? else { return None };
            if !b.units.contains(id)
                || self.name(id).is_empty()
                || self.exclusive(id)
                || field.insert(id.as_str(), n).is_some()
            {
                return None;
            }
        }
        (!field.is_empty()
            && field.len() <= usize::from(b.level?)
            && b.field_count.is_none_or(|n| n == field.len()))
        .then_some(field)
    }
    // Only IDs cross the boundary. Reconstruct the source of every candidate
    // from the same board as the action, including the stars of K/DA members.
    fn projection(&self) -> Option<Projection<'_>> {
        let b = &self.b;
        let plan = b.trait_plan.as_ref()?;
        let level = b.level?;
        if self.db["set"] != 19
            || !(1..=10).contains(&level)
            || plan.board.is_empty()
            || b.choices.iter().any(|x| !x.is_empty())
            || b.pieces.iter().filter(|p| p.1).count() > 9
        {
            return None;
        }
        let goal = &plan.goal;
        let rule = text(&self.by_id("heroes", goal)["unlock"]);
        let by_stars = rule.contains("独特星级总数");
        let nine = goal == "7552";
        if !goal.is_empty()
            && (!self.pending(goal)
                || self.exclusive(goal)
                || nine && (!self.nine_goal() || self.waiting_for_nine())
                || !nine && !(by_stars || rule.contains("个不同的")))
        {
            return None;
        }
        let minimum = rule
            .split_once("级起;")
            .and_then(|(s, _)| s.parse::<u8>().ok())
            .unwrap_or(1);
        let capacity = usize::from(level.max(minimum).min(10));
        let field = self.verified_field()?;
        if plan.board.len() < field.len() || plan.board.len() > capacity {
            return None;
        }
        let mut trial = BTreeMap::new();
        let mut missing = Vec::new();
        let mut bench = Vec::new();
        for id in &plan.board {
            if id == goal
                || self.name(id).is_empty()
                || self.exclusive(id)
                || trial.contains_key(id.as_str())
            {
                return None;
            }
            let star = if let Some(n) = field.get(id.as_str()) {
                *n
            } else if b.units.contains(id) {
                let mut copies = b.pieces.iter().filter(|p| p.0 == *id);
                let (_, true, Some(n @ 1..=3)) = copies.next()? else {
                    return None;
                };
                if copies.next().is_some() {
                    return None;
                }
                bench.push(id.as_str());
                *n
            } else {
                if self.pending(id)
                    || b.pieces.iter().any(|p| p.0 == *id)
                    || self.price(id).is_none()
                {
                    return None;
                }
                missing.push(id.as_str());
                1
            };
            trial.insert(id.as_str(), star);
        }
        if missing.len() > 2 || missing.is_empty() && bench.is_empty() {
            return None;
        }
        let mut removed = Vec::new();
        for (&id, &star) in &field {
            if trial.contains_key(id) {
                continue;
            }
            if star >= 3
                || b.protected_ids.iter().any(|k| k == id)
                || trial.len() != capacity
                || b.pieces.iter().any(|p| p.1 && p.0 == id)
                || list(&self.target_comp()["heroes"]).iter().any(|u| {
                    u["heroId"] == id
                        && (u["isCore"] == true
                            || u["isCarry"] == true
                            || u["isSubCarry"] == true
                            || nine && matches!(id, "5564" | "5567"))
                })
            {
                return None;
            }
            removed.push(id);
        }
        let before = synergy::active(&self.db, &field)?;
        let after = synergy::active(&self.db, &trial)?;
        let progress = if nine {
            if before.len() >= 9 || after.len() <= before.len() {
                return None;
            }
            // A card cannot be sold as the missing link when this same
            // projection already reaches nine without it.
            if let [id] = missing.as_slice() {
                trial.remove(id);
                if synergy::active(&self.db, &trial)?.len() >= 9 {
                    return None;
                }
            }
            Some((before.len() as u8, after.len() as u8))
        } else if !goal.is_empty() {
            let tally = |board: &BTreeMap<&str, u8>| {
                board
                    .iter()
                    .filter_map(|(id, n)| {
                        list(&self.by_id("heroes", id)["traits"])
                            .iter()
                            .any(|tag| rule.contains(&format!("【{}】", text(tag))))
                            .then_some(if by_stars { *n } else { 1 })
                    })
                    .sum::<u8>()
            };
            let values = (tally(&field), tally(&trial));
            if values.1 <= values.0 {
                return None;
            }
            Some(values)
        } else {
            None
        };
        if let Some((now, _)) = progress {
            if self.mission(goal).is_some_and(|m| {
                !m.stale && (m.row.current != Some(u32::from(now)) || m.row.current == m.row.total)
            }) {
                return None;
            }
        }
        Some(Projection {
            before,
            after,
            bench,
            missing,
            removed,
            progress,
        })
    }
    fn trait_facts(&self) -> Option<Value> {
        let plan = self.b.trait_plan.as_ref()?;
        let Some(p) = self.projection() else {
            if !self.solving() {
                return None;
            }
            let current = self
                .verified_field()
                .and_then(|field| synergy::active(&self.db, &field));
            let panel = self
                .mission("7552")
                .filter(|m| !m.stale)
                .and_then(|m| m.row.current);
            return Some(
                json!({"任务":"史密奇","条件":self.by_id("heroes","7552")["unlock"],
                "场上估计":current,"当前任务栏":panel,
                "限制":"本轮没有核对通过的补羁绊路径，先保留场上阵容。满进度等结算，不要按参考名单拆阵或买挂件。"}),
            );
        };
        let names = |ids: &[&str]| ids.iter().map(|id| self.name(id)).collect::<Vec<_>>();
        let (seen, unseen): (Vec<_>, Vec<_>) = p
            .missing
            .into_iter()
            .partition(|id| self.b.shop.iter().any(|s| s == id));
        let changes = |a: &BTreeMap<&str, u8>, b: &BTreeMap<&str, u8>| {
            a.iter()
                .filter(|(k, n)| b.get(*k).is_none_or(|old| old < n))
                .map(|(k, n)| format!("{n}{k}"))
                .collect::<Vec<_>>()
        };
        Some(
            json!({"任务":self.name(&plan.goal),"条件":self.by_id("heroes",&plan.goal)["unlock"],
            "场上估计":p.before,"试算新增或升档":changes(&p.after,&p.before),"试算失去或降档前":changes(&p.before,&p.after),
            "任务估算_当前和试算":p.progress,"备战席":names(&p.bench),"试算换下":names(&p.removed),
            "商店未持有":names(&seen),"尚未见牌":names(&unseen),
            "限制":"只解释补什么羁绊。不能直接照试算买牌或换人。仅使用可拿名单和已核对换人，满进度等结算。"}),
        )
    }
    fn remix(&self) -> bool {
        self.imported.is_some()
            && self.b.lineup.len() == 8
            && smeech::matches(&self.db, &self.b.lineup, &self.b.smeech)
    }
    fn remix_recruit(&self, id: &str) -> bool {
        let b = &self.b;
        let Some(level) = b.level else { return false };
        if self.available("7552") {
            return id == "7552" && !b.units.iter().any(|s| s == id)
                || b.lineup.iter().any(|s| s == id)
                || level == 10
                    && b.shop.iter().any(|k| k == id)
                    && !b.units.iter().any(|k| k == id)
                    && b.pieces.iter().filter(|p| p.1).count() < 9
                    && smeech::flex(&self.db, &b.pieces, &b.units, id, 1);
        }
        if level >= 9
            && self
                .mission("7552")
                .is_some_and(|m| !m.stale && m.row.current == Some(9))
        {
            return false;
        }
        let staging = level >= 9
            || level >= 7
                && b.round
                    .split('-')
                    .next()
                    .and_then(|s| s.parse::<u8>().ok())
                    .is_some_and(|stage| stage >= 4);
        if smeech::member(&smeech::CORE, id) {
            return staging;
        }
        if level < 3
            || b.units.iter().any(|s| s == id) && !(level <= 8 && self.merge_star(id) == Some(2))
        {
            return false;
        }
        if smeech::member(&smeech::SEA, id) {
            return level <= 8;
        }
        smeech::member(&smeech::TEMP, id)
            && (staging
                || matches!(id, "1550" | "2550" | "2555" | "1562" | "2558")
                || id == "3552" && level >= 6
                || id == "3554" && level >= 7
                || id == "2553" && level >= 8)
    }
    // A deploy action is an advisory for one observed pair. It cannot
    // manufacture a card, select a shop slot, sell a unit, or change the lock.
    fn deployment(&self) -> Option<String> {
        let b = &self.b;
        if b.choices.iter().any(|s| !s.is_empty()) {
            return None;
        }
        let (add, remove) = b.deployment.as_ref()?;
        let level = b.level?;
        let ready = self.available("7552");
        let held = |id: &str, bench: bool| {
            let mut seen = b.pieces.iter().filter(|(key, _, _)| key == id);
            let (_, slot, star) = seen.next()?;
            (seen.next().is_none()
                && *slot == bench
                && b.units.iter().any(|u| u == id)
                && !self.name(id).is_empty()
                && (1..=4).contains(&(*star)?))
            .then_some((*star)?)
        };
        let add_star = held(add, true)?;
        if b.recovery.is_some() {
            return self.return_move(add_star);
        }
        if self.solving() {
            let p = self.projection()?;
            if b.sequence.first() != b.deployment.as_ref()
                || !p.missing.is_empty()
                || p.after.len() < 9
                || p.bench.len() != b.sequence.len()
            {
                return None;
            }
            return smeech::checked_move(
                &self.db,
                level,
                false,
                &b.pieces,
                &b.units,
                &b.sequence,
                Some(&b.trait_plan.as_ref()?.board),
            );
        }
        if !self.smeech_active() {
            let team = list(&self.target_comp()["heroes"]);
            let member = |id: &str| {
                team.iter()
                    .find(|u| u["heroId"] == id && u["heroType"].as_u64().unwrap_or(0) == 0)
            };
            let field = b.pieces.iter().filter(|p| !p.1).count();
            let target = member(add).is_some();
            if field == 0
                || field > usize::from(level)
                || add_star > 3
                || self.exclusive(add)
                || (!target && !self.transition_member(add))
                || b.pieces.iter().any(|p| !p.1 && !matches!(p.2, Some(1..=3)))
            {
                return None;
            }
            if let Some(out) = remove {
                let star = held(out, false)?;
                if field != usize::from(level)
                    || star > 2
                    || star > add_star
                    || member(out).is_some_and(|u| {
                        !target
                            || u["isCarry"] == true
                            || u["isCore"] == true
                            || u["isSubCarry"] == true
                    })
                {
                    return None;
                }
                return Some(format!("下{}，上{}", self.name(out), self.name(add)));
            }
            return (field < usize::from(level)).then(|| format!("有空位上{}", self.name(add)));
        }
        if self.remix() {
            if b.sequence.first() != b.deployment.as_ref()
                || b.sequence.len() > 10
                || !ready
                    && level >= 9
                    && self
                        .mission("7552")
                        .is_some_and(|m| !m.stale && m.row.current == Some(9))
            {
                return None;
            }
            return smeech::checked_move(
                &self.db,
                level,
                ready,
                &b.pieces,
                &b.units,
                &b.sequence,
                None,
            );
        }
        if ready {
            if add != "7552" && !b.lineup.contains(add) {
                return None;
            }
        } else if !b.smeech.contains(add) && !(level >= 9 && b.lineup.contains(add)) {
            return None;
        }
        if !ready
            && level >= 9
            && self
                .mission("7552")
                .is_some_and(|m| !m.stale && m.row.current == Some(9))
        {
            return None;
        }
        let incoming = self.name(add);
        if let Some(out) = remove {
            let out_star = held(out, false)?;
            if out_star > 2 || matches!(out.as_str(), "5564" | "5567") {
                return None;
            }
            if ready {
                if !b.smeech.contains(out)
                    || b.lineup.contains(out)
                    || (add_star < out_star && self.by_id("heroes", add)["price"].as_u64()? < 5)
                {
                    return None;
                }
            } else if level < 9 && !(level == 8 && add == "4561" && out == "1563") {
                return None;
            }
            return Some(format!("下{}，上{incoming}", self.name(out)));
        }
        (b.pieces.iter().filter(|(_, bench, _)| !*bench).count() < usize::from(level))
            .then(|| format!("有空位上{incoming}"))
    }
    fn smeech_plan(&self) -> Option<Value> {
        if !self.smeech_active() {
            return None;
        }
        const CORE: [&str; 9] = [
            "4569", "3566", "3558", "2556", "4554", "1551", "5565", "5567", "5564",
        ];
        const SETUP: [(&str, &str); 8] = [
            ("1550", "伊莉丝"),
            ("2550", "安妮"),
            ("2555", "俄洛伊"),
            ("3552", "布隆"),
            ("4561", "梅尔"),
            ("1562", "芸阿娜"),
            ("2558", "卢锡安"),
            ("3554", "巴德"),
        ];
        let b = &self.b;
        let h = self.by_id("heroes", "7552");
        let remix = self.remix();
        if !remix
            && (self.imported.is_none()
                || self.db["set"] != 19
                || h["name"] != "史密奇"
                || !text(&h["unlock"]).starts_with("9级起;激活9个及以上的非单人羁绊")
                || b.lineup.len() != 9
                || !b.lineup.iter().all(|id| CORE.contains(&id.as_str()))
                || b.smeech.len() != 9
                || !SETUP
                    .iter()
                    .zip(&b.smeech)
                    .all(|((key, name), id)| id == key && self.name(id) == *name)
                || !matches!(
                    b.smeech[8].as_str(),
                    "3558" | "2553" | "1553" | "1559" | "1557" | "1561" | "3561"
                ))
        {
            return None;
        }
        let mut setup = synergy::Field::new();
        let mut group = Vec::new();
        for id in &b.smeech {
            let card = self.by_id("heroes", id);
            let name = card["name"].as_str()?;
            let status = if !b.units.contains(id) {
                "未见持有"
            } else if b.pieces.iter().any(|(i, bench, _)| i == id && !bench) {
                "场上"
            } else {
                "已持有，核对位置"
            };
            group.push((name, status));
            // The reference lineup is a one-star trial, never a claim about
            // the stars of the player's observed pieces.
            setup.insert(id.as_str(), 1);
        }
        let traits = synergy::active(&self.db, &setup)?
            .into_keys()
            .collect::<Vec<_>>();
        if traits.len() < 9 {
            return None;
        }
        let panel = self
            .mission("7552")
            .filter(|m| !m.seen && !m.stale)
            .map(|m| json!([m.row.current, m.row.total]));
        if self.solving() {
            return Some(json!({"任务":"史密奇","条件":h["unlock"],"费用":h["price"],
                "当前任务栏":panel,"已确认可用":false,"已核对换人":self.deployment(),
                "步骤":"以本局羁绊试算为准，先用备战席，换一次后重新核对。凑齐后等结算，确认解锁再换回成型牌。"}));
        }
        let step = if self.available("7552") {
            "确认可用，停止留临时挂件，换回目标，预留买牌钱"
        } else if b.level.is_none_or(|l| l < 9) {
            "先稳血攒钱上9，沿途留任务牌，不提前拆战力"
        } else {
            "核对9个非单人羁绊，同场打一轮等结算。任务栏优先，未确认前不搜史密奇、不拆任务牌"
        };
        if remix {
            let opener = if b.units.iter().any(|id| id == "2551") {
                "已持有艾希，核对上场和装备，配芸阿娜开海之歌与离子火花。"
            } else if b.shop.iter().any(|id| id == "2551") {
                "艾希已解锁，本轮商店有牌，核对预算和备战席再拿。"
            } else if self.available("2551") {
                "艾希已解锁，持有情况未确认。按当前来牌过渡，无需再做艾希任务。"
            } else {
                "芸阿娜先接输出装，雷克顿或塔里克带两件装备核对艾希任务。艾希到手开海之歌与离子火花。"
            };
            return Some(
                json!({"任务":"史密奇","条件":h["unlock"],"费用":h["price"],"临时九人":group,
                "凑齐后预计羁绊":traits,"当前任务栏":panel,"已确认可用":self.available("7552"),"步骤":step,
                "已核对换人":self.deployment(),
                "过渡":format!("{opener}保血过渡到四阶段。只留可合星和本套需要的牌，不追三星。"),
                "换阵":"九级按实际位置试算够九个非单人羁绊的最少换人。解锁阵只作参考，优先用手牌。只执行已核对的第一对，读盘后重算，满进度等结算。确认解锁后史密奇配八张体系牌，十级保留这九人，在实际来牌中比较星级、新开羁绊和羁绊升档。未买到不算持有。",
                "成型搭配":"加里奥与史密奇开爵士乐，努努和威朗普与加里奥开主唱，蒙多医生与蕾欧娜开经纪人。优先保住两星前排和接装人。",
                "装备":"艾希过渡可用已有的海妖之怒、水银，伊莉丝托管石像鬼石板甲或冕卫。鬼索先给艾希或芸阿娜，能卸装时转崔斯特，无尽转泽丽。"}),
            );
        }
        Some(
            json!({"任务":"史密奇","条件":h["unlock"],"费用":h["price"],"临时九人":group,
            "凑齐后预计羁绊":traits,"当前任务栏":panel,"已确认可用":self.available("7552"),"步骤":step,
                "已核对换人":self.deployment(),
                "节奏参考":"S19 相关九五攻略，3-2升6，3-5升7，4-2升8，4-5至5-1看钱血升9。低血先稳，优先经验经济，其次补装备。",
                "过渡推算":"六级安妮、伊莉丝、俄洛伊、布隆、芸阿娜、吉格斯。七级补巴德，八级梅尔替吉格斯，再补卢锡安。九级上奎桑提补心之钢，伊泽瑞尔可兼开安可。",
                "成型推算":"解锁后逐对接替，贾克斯接俄洛伊，盖伦接布隆。崔斯特接卢锡安，泽丽接芸阿娜。纳尔接巴德，约里克、佛耶戈、蔚依次接伊莉丝、安妮、梅尔。史密奇可先与巴德过渡，九人齐后留到十级配佛耶戈。",
                "装备":"崔斯特鬼索、虚空之杖、珠光护手，泽丽朔极之矛、无尽、轻语。先确认星级与装备再下人，不建议卖牌。"}),
        )
    }
    // All conditions and effects are re-read from the matching local dataset.
    // The display estimate alone can never grant an unlock.
    fn season(&self) -> Value {
        if self.db["set"] != 19 {
            return Value::Null;
        }
        let c = self.target_comp();
        let goals = list(&c["heroes"])
            .iter()
            .filter_map(|u| {
                let id = u["heroId"].as_str()?;
                let h = self.by_id("heroes", id);
                let rule = h["unlock"].as_str()?;
                let mission = self.mission(id);
                let status = if self.b.units.iter().any(|x| x == id) {
                    "已持有"
                } else if self.b.shop.iter().any(|x| x == id) {
                    "在商店，尚未持有"
                } else if self.exclusive(id) {
                    "另一形态已出现，互斥"
                } else if let Some(m) = mission.filter(|m| m.row.done) {
                    if m.seen { "本局曾出现，未持有" } else { "任务栏已解锁" }
                } else if self.available(id) {
                    "玩家确认已解锁"
                } else {
                    "解锁未确认"
                };
                let observed = self.b.progress.get(id).map(|s| clip(s, 64));
                let panel = mission.filter(|m| !m.seen).map(|m| json!({
                    "当前":m.row.current, "目标":m.row.total, "上次读数":m.stale, "明确解锁":m.row.done
                }));
                Some(
                    json!({"弈子":h["name"],"主力":u["isCarry"],"条件":clip(rule,100),
                        "状态":status,"任务栏":panel,"当前估计":observed,"需战斗登场":h["deploy"]}),
                )
            })
            .collect::<Vec<_>>();
        let mut traits = list(&c["traits"]).iter().collect::<Vec<_>>();
        traits.sort_by_key(|row| {
            let n = text(&row["name"]);
            (
                !self.b.traits.contains_key(n),
                !matches!(
                    n,
                    "合奏"
                        | "心之钢"
                        | "K/DA"
                        | "真实伤害"
                        | "高能流行"
                        | "海之歌"
                        | "离子火花"
                        | "一只怪乐团"
                        | "音乐总监"
                        | "五杀乐队"
                ),
            )
        });
        let rules = traits
            .into_iter()
            .filter_map(|row| {
                let t = list(&self.db["traits"])
                    .iter()
                    .find(|x| x["name"] == row["name"])?;
                let rule = t["rule"].as_str()?;
                Some(json!({"羁绊":t["name"],"机制":clip(rule,115)}))
            })
            .take(3)
            .collect::<Vec<_>>();
        let tour = |ids: &[String]| {
            ids.iter()
                .filter_map(|id| {
                    let item = self.by_id("augments", id);
                    let rule = text(&item["descText"]);
                    rule.contains("棱彩任务")
                        .then(|| json!({"强化":item["name"],"任务":clip(rule,155)}))
                })
                .take(3)
                .collect::<Vec<_>>()
        };
        let extra = self
            .b
            .readings
            .iter()
            .filter(|r| !r.seen && !r.stale && self.b.lock.is_empty())
            .filter(|r| !list(&c["heroes"]).iter().any(|u| u["heroId"] == r.row.id))
            .filter_map(|r| self.mission(&r.row.id))
            .take(1)
            .map(|m| {
                let h = self.by_id("heroes", &m.row.id);
                json!({"弈子":h["name"],"条件":clip(text(&h["unlock"]),100),"当前":m.row.current,
                    "目标":m.row.total,"明确解锁":m.row.done})
            })
            .collect::<Vec<_>>();
        json!({"规则":"任务完成后下次刷新商店出现，留出买牌费用。优先依据任务栏，进度满不等于已解锁。上次读数和棋盘估算仅作参考，不能猜累计值。其他任务只作提醒，不代表想换阵。棱彩任务需选择相应强化。",
            "其他可见任务":extra,
            "目标":c["name"],"解锁任务":goals,"羁绊":rules,"已选棱彩任务":tour(&self.b.augments),"候选未选":tour(&self.b.choices)})
    }
    fn state(&self) -> Value {
        let b = &self.b;
        let shop: Vec<_> = b
            .shop
            .iter()
            .filter_map(|id| {
                let hero = self.by_id("heroes", id);
                Some((hero["name"].as_str()?, hero["price"].as_u64()?))
            })
            .collect();
        let held: Vec<_> = b
            .units
            .iter()
            .map(|id| self.name(id))
            .filter(|name| !name.is_empty())
            .collect();
        let pieces: Vec<_> = b
            .pieces
            .iter()
            .filter(|(id, _, _)| b.units.contains(id))
            .map(|(id, bench, stars)| (self.name(id), if *bench { "备战" } else { "场上" }, stars))
            .collect();
        let offers: Vec<_> = b
            .choices
            .iter()
            .enumerate()
            .filter_map(|(i, id)| Some((i + 1, self.db["hex"][id].as_str()?)))
            .collect();
        let items: Vec<_> = b
            .items
            .iter()
            .filter_map(|id| self.by_id("items", id)["name"].as_str())
            .collect();
        let targets: Vec<_> = self.shop_targets().map(|id| self.name(id)).collect();
        let comparisons: Vec<_> = self.shop_targets().filter_map(|id| {
            let gold = b.gold?;
            let left = gold.checked_sub(self.price(id)?)?;
            Some(json!({"弈子":self.name(id),"买后":left,"少息":self.funds().interest(gold)-self.funds().interest(left),
                "可合星":self.merge_hint(id),"保留预算升级还差":self.level_cost().and_then(|cost|self.level_threshold(gold,cost)).map(|at|at.saturating_sub(left))}))
        }).collect();
        let chosen: Vec<_> = b
            .augments
            .iter()
            .filter_map(|id| self.db["hex"][id].as_str())
            .collect();
        let traits: BTreeMap<_, _> = b
            .traits
            .iter()
            .filter(|(k, _)| {
                list(&self.db["traits"])
                    .iter()
                    .any(|t| t["name"] == k.as_str())
            })
            .collect();
        let locked = self.by_id("comps", &b.lock);
        let goal: Vec<_> = list(&self.target_comp()["heroes"])
            .iter()
            .filter(|h| h["heroType"].as_u64().unwrap_or_default() == 0)
            .filter_map(|h| h["heroName"].as_str())
            .take(CELLS)
            .collect();
        json!({"本阶段棋盘":self.formation_facts(),"棋盘标记":self.marker_facts(),"羁绊试算":self.trait_facts(),"史密奇专项":self.smeech_plan(),"已核对换人":self.deployment(),"版本":b.version,"回合":clip(&b.round,10),"备战剩余秒数":b.seconds_left.filter(|s|*s<=90),"等级":b.level,"金币":b.gold,"血量":b.hp,"经验":b.xp,
            "局势":self.tempo_facts(),"图鉴核对":self.catalog_facts(),"赛季机制":self.season(),"持有":held,"已确认位置":pieces,"羁绊":traits,"商店和费用":shop,"阵容与过渡可拿":targets,"装备":items,"已选强化":chosen,
            "各单买一张试算":comparisons,"三选一":offers,"锁定":locked["name"],"目标弈子":goal,"偏好":clip(&b.goal,10),"本地建议":clip(&b.local,220),"换人装备与追牌参考":clip(&b.tactics,245)})
    }
    // Start from the same version-specific fit as the UI, then compare alternate objectives.
    fn ranked(&self, goal: &str) -> Vec<&Candidate> {
        let mut rows: Vec<_> = self
            .b
            .candidates
            .iter()
            .take(5)
            .filter_map(|r| {
                let c = self.by_id("comps", &r.id);
                c["name"].as_str()?;
                let bonus = match goal {
                    "safe" => c["top4Rate"].as_f64().unwrap_or(0.) / 200.,
                    "win" => c["topRate"].as_f64().unwrap_or(0.) / 150.,
                    "uncontested" => -(r.rivals as f64) * 0.2,
                    _ => 0.,
                };
                let score = r.score + bonus + if r.id == self.b.lock { 10. } else { 0. };
                Some((score, r))
            })
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        rows.into_iter().take(3).map(|(_, r)| r).collect()
    }
    fn rank(&self, goal: &str) -> Value {
        let rows = self.ranked(goal).into_iter().filter_map(|r|{
            let c=self.by_id("comps",&r.id);
            let name=c["name"].as_str()?;
            let units:Vec<_>=list(&c["heroes"]).iter().filter(|h|h["heroType"].as_u64().unwrap_or(0)==0).collect();
            let core=knowledge::routes::lead(c).map(|h|text(&h["heroName"]));
            let matched=units.iter().filter(|h|self.b.units.iter().any(|id| h["heroId"]==*id)).count();
            let buys:Vec<_>=units.iter().filter(|h|self.b.shop.iter().any(|id|h["heroId"]==*id && self.affordable(id) && self.recruit(id)))
                .map(|h|text(&h["heroName"])).collect();
            let pending=units.iter().filter(|h|self.pending(text(&h["heroId"]))).map(|h|text(&h["heroName"])).collect::<Vec<_>>();
            Some(json!({"阵容":name,"主力":core,"解锁未确认":pending,"已持有数":matched,"可买":buys,"前四率":c["top4Rate"],
                "登顶率":c["topRate"],"样本":c["sampleCount"],"记录同行":r.rivals,"还缺强化数":r.needs}))
        }).collect();
        Value::Array(rows)
    }
    fn reserve(&self, gold: u16) -> u16 {
        self.funds()
            .floor(gold, self.b.hp.is_some_and(|hp| hp <= 35))
    }
    fn price(&self, id: &str) -> Option<u16> {
        self.by_id("heroes", id)["price"]
            .as_u64()
            .filter(|p| (1..=99).contains(p))
            .map(|p| p as u16)
    }
    fn affordable(&self, id: &str) -> bool {
        self.b
            .gold
            .zip(self.price(id))
            .is_some_and(|(g, p)| self.funds().spend(g, p))
    }
    // Order by the local plan. A duplicate shelf card is another option for
    // the same purchase, never another owned copy.
    fn shop_targets(&self) -> impl Iterator<Item = &str> {
        self.b
            .buyable
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                (self.b.shop.contains(id)
                    && !self.b.buyable[..i].contains(id)
                    && self.recruit(id)
                    && self.affordable(id))
                .then_some(id.as_str())
            })
            .take(5)
    }
    fn merge(&self, id: &str) -> Option<crate::merge::Merge> {
        let b = &self.b;
        if id.is_empty() || !b.units.iter().any(|v| v == id) {
            return None;
        }
        // Anonymous badges narrow the possible outcome, never supply a
        // matching copy. A missing count or incomplete list cannot remove
        // a possible two-star from the forecast.
        let mut hidden = b.pieces.iter().filter(|p| p.2.is_none()).count();
        for (bench, count) in [(false, b.field_count), (true, b.bench_count)] {
            if let Some(n) = count {
                hidden = hidden.saturating_add(
                    n.saturating_sub(b.pieces.iter().filter(|p| p.1 == bench).count()),
                );
            }
        }
        if b.unnamed_stars.len() == hidden {
            hidden = b
                .unnamed_stars
                .iter()
                .filter(|&&star| !matches!(star, 1 | 3))
                .count();
        }
        crate::merge::Merge::predict(b.pieces.iter().filter(|p| p.0 == id).map(|p| p.2), hidden)
    }
    fn merge_star(&self, id: &str) -> Option<u8> {
        self.merge(id)?.exact()
    }
    fn merge_hint(&self, id: &str) -> Value {
        match self.merge(id) {
            Some(crate::merge::Merge::Pending) => json!("可合星，买后核对最终星级"),
            known => json!(known.and_then(crate::merge::Merge::exact)),
        }
    }
    fn priority_price(&self) -> Option<u16> {
        let carry = Self::carry_id(self.target_comp());
        self.shop_targets()
            .filter(|id| {
                Some(*id) == carry
                    || self.b.formation.as_ref().and_then(|f| f.carry.as_deref()) == Some(*id)
                    || self.merge(id).is_some()
            })
            .filter_map(|id| self.price(id))
            .max()
    }
    // The local plan can narrow the spend window, never raise the cash limit.
    fn roll_plan(&self, gold: u16) -> Option<(u16, u16)> {
        self.roll_plan_for(gold, self.b.timing.as_ref())
    }
    fn roll_plan_for(&self, gold: u16, timing: Option<&Timing>) -> Option<(u16, u16)> {
        let carry = Self::carry_id(self.target_comp())?;
        let mut price = self.price(carry)?;
        let mut limit = u16::MAX;
        let mut floor = self.reserve(gold);
        if let Some(t) = timing {
            let target = list(&self.target_comp()["heroes"])
                .iter()
                .any(|u| u["heroId"] == t.id && u["heroType"].as_u64().unwrap_or(0) == 0);
            if t.max == 0
                || t.hold
                || t.rush
                || t.level
                || !target
                || self.pending(&t.id)
                || self.exclusive(&t.id)
                || self.b.shop.contains(&t.id)
                || self.pending(carry)
            {
                return Some((0, 0));
            }
            price = price.max(self.price(&t.id)?);
            if t.pair_reserve.is_some() {
                floor = self.pair_roll_floor(gold, t, carry, price)?;
            } else if t.stabilize {
                if !self.danger()
                    || self.merge_star(&t.id) != Some(2)
                    || self
                        .b
                        .level
                        .is_none_or(|l| u16::from(l) < self.price(&t.id).unwrap_or(99) + 2)
                {
                    return Some((0, 0));
                }
                floor = self.funds().pressure_floor(gold);
            }
            limit = t
                .max
                .min(if t.stabilize || self.b.hp.is_some_and(|h| h <= 35) {
                    3
                } else {
                    5
                });
        }
        let keep = (floor + price).max(timing.map_or(0, |t| t.keep));
        let max = if self.priority_price().is_some()
            || self.solving()
            || self.smeech_active() && !self.available("7552")
        {
            0
        } else {
            limit.min(gold.saturating_sub(keep) / 2)
        };
        Some((max, keep))
    }
    fn can_level(&self) -> bool {
        self.b.timing.as_ref().is_none_or(|t| {
            t.level
                && !t.hold
                && (!t.rush || self.rush_allowed())
                && t.max == 0
                && self.b.gold.zip(self.level_cost()).is_some_and(|(g, cost)| {
                    self.level_threshold(g, cost).is_some_and(|at| g >= at)
                })
        })
    }
    fn level_threshold(&self, gold: u16, cost: u16) -> Option<u16> {
        if self.remix()
            && !self.available("7552")
            && self.b.level == Some(8)
            && self.b.hp.is_some_and(|hp| hp > 35)
            && self
                .b
                .round
                .split('-')
                .next()
                .and_then(|s| s.parse::<u8>().ok())
                .is_some_and(|s| s >= 4)
        {
            let reserve = smeech::reserve(&self.db, |id| self.b.units.iter().any(|k| k == id))?;
            return cost.checked_add(self.funds().protect.max(reserve));
        }
        if self.rush_allowed() {
            return cost.checked_add(self.funds().pressure_floor(gold));
        }
        Some(
            self.funds()
                .threshold(gold, cost, self.b.hp.is_some_and(|h| h <= 35)),
        )
    }
    fn level_cost(&self) -> Option<u16> {
        // A short-lived level fallback cannot attest to the current XP bar.
        if self.b.level_held {
            return None;
        }
        let [now, end] = self.b.xp?;
        self.funds().level_cost(now, end)
    }
    fn saving_target(&self) -> Option<u16> {
        let b = &self.b;
        let timing = b.timing.as_ref()?;
        let at = timing.saving?;
        let level = b.level?;
        if !(1..=9).contains(&level)
            || !(level + 1..=10).contains(&b.adapt.as_ref()?.target)
            || timing.level
            || timing.max != 0
            || !timing.id.is_empty()
            || b.deployment.is_some()
            || b.choices.iter().any(|id| !id.is_empty())
            || self.solving()
            || self.smeech_active() && !self.available("7552")
            || self.shop_targets().next().is_some()
        {
            return None;
        }
        self.funds()
            .saving(b.gold?, self.level_cost()?, b.hp.is_some_and(|h| h <= 35))
            .filter(|n| *n == at)
    }
    // Only the selected build at this exact level can extend the shopping list.
    // Re-read the roster and sample count from this version of the library.
    // A personal board is a plan for this population, not a DataTFT sample
    // or an observation. Require exact IDs, coordinates, and eligibility.
    fn validate_formation(&self) -> Result<()> {
        let b = &self.b;
        let Some(ref layout) = b.formation else {
            return Ok(());
        };
        layout.validate(&self.db, false)?;
        let level = b.level.context("请核对当前人口")?;
        ensure!(
            self.imported.is_some()
                && level <= 10
                && layout.level <= level
                && !layout.slots.is_empty()
                && layout.slots.len() <= usize::from(level)
                && layout.slots.len() == b.transition.len()
                && layout
                    .slots
                    .iter()
                    .zip(&b.transition)
                    .all(|(p, id)| p.0 == *id
                        && !self.pending(id)
                        && !self.exclusive(id)
                        && (layout.index != 2 || b.lineup.contains(id))),
            "阶段站位与当前局势不符"
        );
        Ok(())
    }

    fn formation_facts(&self) -> Option<Value> {
        let f = self.b.formation.as_ref()?;
        let target = f
            .slots
            .iter()
            .map(|(id, row, col, star, items)| {
                let gear = items
                    .iter()
                    .map(|i| &self.by_id("items", i)["name"])
                    .collect::<Vec<_>>();
                json!([self.name(id), row, col, star, gear])
            })
            .collect::<Vec<_>>();
        Some(
            json!({"阶段":NAMES[f.index],"启用等级":f.level,"主C":f.carry.as_ref().map(|id|self.name(id)),
            "规划_弈子排列目标星级装备":target,"性质":"玩家编排，仅作目标，实战以核对结果为准"}),
        )
    }

    fn transition_member(&self, id: &str) -> bool {
        self.b.transition.iter().any(|s| s == id)
            && (self.b.formation.is_some() || self.transition().is_some())
    }

    fn transition(&self) -> Option<&Value> {
        let b = &self.b;
        let level = b.level?;
        if self.smeech_active()
            || b.transition.is_empty()
            || b.transition.len() > usize::from(level)
        {
            return None;
        }
        let stage = list(&self.target_comp()["steps"])
            .iter()
            .find(|s| s["peopleNum"] == level)?;
        list(&stage["builds"]).iter().find(|build| {
            let units = list(&build["heroes"]);
            build["sampleCount"].as_u64().is_some_and(|n| n > 0)
                && units.len() == b.transition.len()
                && units
                    .iter()
                    .zip(&b.transition)
                    .enumerate()
                    .all(|(i, (u, id))| {
                        u["heroType"].as_u64().unwrap_or(0) == 0
                            && u["heroBaseId"] == *id
                            && !b.transition[..i].contains(id)
                            && !self.name(id).is_empty()
                            && !self.exclusive(id)
                            && !self.pending(id)
                    })
        })
    }
    fn bench_full(&self) -> bool {
        let b = &self.b;
        b.bench_count
            .unwrap_or_default()
            .max(b.pieces.iter().filter(|p| p.1).count())
            >= 9
    }
    fn recruit(&self, id: &str) -> bool {
        let b = &self.b;
        let full = self.bench_full();
        if !b.buyable.iter().any(|v| v == id)
            || self.exclusive(id)
            || full && self.merge(id).is_none()
        {
            return false;
        }
        if self.solving() {
            if self.waiting_for_nine() || !b.sequence.is_empty() || !b.shop.iter().any(|v| v == id)
            {
                return false;
            }
            if list(&self.target_comp()["heroes"])
                .iter()
                .any(|u| u["heroId"] == id && u["heroType"].as_u64().unwrap_or_default() == 0)
            {
                return true;
            }
            // A single visible purchase must finish the projected group.
            // Two-card possibilities and a missing bench slot are watch-only.
            return !full
                && self.affordable(id)
                && self
                    .projection()
                    .is_some_and(|p| p.missing == [id] && p.after.len() >= 9);
        }
        if self.remix() {
            return self.remix_recruit(id);
        }
        if self.smeech_active() {
            // A proposed ninth-slot substitute alone cannot justify banking a card on stage 2.
            if b.smeech.get(8).is_some_and(|last| last == id)
                && id != "3558"
                && !(b.level.is_some_and(|lv| lv >= 9)
                    || b.level == Some(8)
                        && b.smeech
                            .iter()
                            .take(8)
                            .filter(|key| b.units.contains(key))
                            .count()
                            >= 7)
            {
                return false;
            }
            let need = if self.available("7552") {
                id == "7552"
            } else {
                let early = id == "1563"
                    && self.name(id) == "吉格斯"
                    && matches!(b.level, Some(4..=7))
                    && !b.units.iter().any(|i| i == "4561");
                (early || b.smeech.iter().any(|i| i == id)) && !b.units.iter().any(|i| i == id)
            };
            if need {
                return true;
            }
        }
        list(&self.target_comp()["heroes"])
            .iter()
            .any(|u| u["heroId"] == id && u["heroType"].as_u64().unwrap_or(0) == 0)
            || (self.transition_member(id)
                && (!b.units.iter().any(|v| v == id)
                    || b.formation.as_ref().is_some_and(|f| {
                        f.slots.iter().any(|p| {
                            p.0 == id
                                && self
                                    .merge_star(id)
                                    .is_some_and(|star| star <= if p.3 == 0 { 2 } else { p.3 })
                        })
                    })))
    }
    fn carry_id(c: &Value) -> Option<&str> {
        knowledge::routes::lead(c).and_then(|h| h["heroId"].as_str())
    }
    // A locked direction can be questioned only for the specific alternative
    // evaluated on this board. No agent action writes the player's selection.
    fn switch_option(&self) -> Option<&str> {
        let b = &self.b;
        if b.lock.is_empty() || b.swap.is_empty() || b.swap == b.lock {
            return None;
        }
        let main = b.candidates.first().filter(|v| v.id == b.lock)?;
        let id = Self::carry_id(self.target_comp())?;
        let settled = b.pieces.iter().any(|p| p.0 == id && p.2 >= Some(2));
        let urgent =
            b.hp.is_some_and(|h| h <= 35) && b.level >= Some(7) && !b.units.iter().any(|v| v == id);
        let overdue = self.name(id) == "萨勒芬妮"
            && self.pending(id)
            && b.round
                .split('-')
                .next()?
                .parse::<u8>()
                .is_ok_and(|stage| stage >= 3);
        if !self.exclusive(id) && !overdue && !urgent && (main.rivals < 2 || settled) {
            return None;
        }
        let alt = b
            .candidates
            .iter()
            .take(5)
            .find(|x| x.id == b.swap && x.needs == 0 && x.rivals == 0)?;
        let comp = self.by_id("comps", &alt.id);
        let other = Self::carry_id(comp)?;
        if id == other
            || self.pending(other)
            || (urgent && !b.units.iter().any(|v| v == other))
            || list(&comp["heroes"])
                .iter()
                .any(|u| self.exclusive(text(&u["heroId"])))
        {
            return None;
        }
        comp["name"].as_str()
    }
    // Rebuild names from this season, never accept guide text or a lineup title.
    // The observed opponent count is approximate and cannot authorize a spend.
    fn adaptation(&self) -> Option<Value> {
        let b = &self.b;
        let plan = b.adapt.as_ref()?;
        let c = self.target_comp();
        let member = |id: &str| {
            list(&c["heroes"])
                .iter()
                .any(|h| h["heroId"] == id && h["heroType"].as_u64().unwrap_or(0) == 0)
        };
        let as_name = |id: &str| {
            (!id.is_empty() && member(id))
                .then(|| self.name(id))
                .filter(|s| !s.is_empty())
        };
        let seek = as_name(&plan.seek)
            .filter(|_| !self.pending(&plan.seek) && !self.exclusive(&plan.seek));
        let chase = as_name(&plan.focus).filter(|_| {
            list(&c["heroes"])
                .iter()
                .any(|h| h["heroId"] == plan.focus && h["heroStarNum"] == 3)
                && !self.pending(&plan.focus)
                && !self.exclusive(&plan.focus)
        });
        let mut inventory = b.items.clone();
        let gear = plan
            .gear
            .iter()
            .take(3)
            .filter_map(|id| {
                if seek.is_none()
                    || !list(&c["equips"])
                        .iter()
                        .any(|e| e["heroId"] == plan.seek && e["equipId"] == *id)
                {
                    return None;
                }
                let item = self.by_id("items", id);
                let name = item["name"].as_str()?;
                if let Some(i) = inventory.iter().position(|k| k == id) {
                    inventory.remove(i);
                } else {
                    let mut pool = inventory.clone();
                    for key in ["synthesis1", "synthesis2"] {
                        let part = item[key].as_str().filter(|v| !v.is_empty() && *v != "0")?;
                        let i = pool.iter().position(|p| p == part)?;
                        pool.remove(i);
                    }
                    inventory = pool;
                }
                Some(name)
            })
            .collect::<Vec<_>>();
        let copies = seek.and_then(|_| {
            let mut cards = b.pieces.iter().filter(|p| p.0 == plan.seek).peekable();
            if cards.peek().is_none() || !b.units.contains(&plan.seek) {
                return None;
            }
            cards
                .try_fold(0u16, |n, p| {
                    Some(
                        n + match p.2? {
                            1 => 1,
                            2 => 3,
                            3 => 9,
                            _ => return None,
                        },
                    )
                })
                .filter(|n| *n <= 9)
        });
        Some(
            json!({"目标人口":(4..=10).contains(&plan.target).then_some(plan.target),
            "优先追三":chase,"前排":as_name(&plan.front),"副核":as_name(&plan.support),
            "优先补强":seek,"核对持有张数":copies,"目标适配的已有或可合装备":gear,
            "近期对手持有估计":seek.filter(|_|plan.seen>0).map(|_|plan.seen.min(99)),
            "目标有竞争":seek.map(|_|plan.contested)}),
        )
    }
    fn rounds(&self) -> Value {
        let b = &self.b;
        let c = self.target_comp();
        let carry = knowledge::routes::lead(c);
        let id = carry.map(|h| text(&h["heroId"])).unwrap_or_default();
        let gate = !id.is_empty() && self.pending(id);
        let rivals = b
            .candidates
            .iter()
            .find(|x| x.id == c["compId"])
            .map_or(0, |x| x.rivals);
        let pivot = if b.lock.is_empty() && rivals >= 2 {
            b.candidates
                .iter()
                .take(5)
                .filter(|x| x.needs == 0 && x.rivals == 0 && c["compId"] != x.id)
                .map(|x| self.by_id("comps", &x.id))
                .find(|alt| {
                    list(&alt["heroes"])
                        .iter()
                        .all(|h| !self.exclusive(text(&h["heroId"])))
                })
                .and_then(|alt| alt["name"].as_str())
        } else {
            None
        };
        let mut history: Vec<_> = b
            .history
            .iter()
            .rev()
            .filter(|t| {
                tempo::elapsed(&b.round, &t.round).is_some_and(|age| (1..=7).contains(&age))
                    && (1..=11).contains(&t.level)
            })
            .take(3)
            .map(|t| json!({"阶段":t.round,"等级":t.level,"金币":t.gold.filter(|g|*g<=999),"血量":t.hp.filter(|hp|*hp<=100)}))
            .collect();
        history.reverse();
        let changes: Vec<_> = b
            .events
            .iter()
            .take(4)
            .filter_map(|e| {
                let action = match e.kind.as_str() {
                    "buy" => "买入",
                    "sell" => "疑似卖出",
                    "upgrade" => "升星",
                    _ => return None,
                };
                Some(json!([action, self.name(&e.id), e.star.min(3)]))
            })
            .collect();
        let rules = knowledge::strategy::matched(&b.strategies);
        let rolls = b.gold.and_then(|g| self.roll_plan(g)).map(|p| p.0);
        let burst=b.timing.as_ref().and_then(|t|{
            let max=rolls.filter(|n| *n>0)?;
            Some(json!({"找":self.name(&t.id),"最多次数":max,"停手金币":b.gold?-max*2,
                "来牌可合星":self.merge_hint(&t.id),"提前停手":"本店出现目标即停，先核实购买和星级"}))
        });
        let quest = self.solving() || self.smeech_active() && !self.available("7552");
        let priority = self.priority_price().is_some();
        let saving = self.saving_target();
        let protect = self.funds().protect;
        let bank;
        let now = if b.choices.iter().any(|id| !id.is_empty()) {
            "先选强化"
        } else if b.gold.is_some_and(|g| protect > g) {
            bank = format!("先攒够投资的 {protect} 金，优先用场上和备战席补强，保留任务牌");
            &bank
        } else if quest {
            "优先按史密奇专项核对上场阵容，解锁后再换回目标"
        } else if priority {
            "本店有可拿的主力或合星牌，先比较单买和留钱，暂不刷新"
        } else if saving.is_some() {
            "先存到下一档利息，留意当前过渡牌，不刷新，经验或商店变化后重算"
        } else if gate {
            "完成解锁前不要搜主力"
        } else if burst.is_some() {
            "按本轮搜牌上限执行，来牌先停"
        } else if b.hp.is_some_and(|h| h <= 35) {
            "先用现有牌补两星稳场"
        } else if b.timing.as_ref().is_some_and(|t| t.level) && self.can_level() {
            "可升一级，确认新人口后再补位"
        } else {
            "先核对场上和备战席能否补强，等条件到位"
        };
        let stage = self.transition().map(|build| {
            let names = b
                .transition
                .iter()
                .map(|id| self.name(id))
                .collect::<Vec<_>>();
            let need = b
                .transition
                .iter()
                .filter(|id| !b.units.contains(id))
                .map(|id| self.name(id))
                .collect::<Vec<_>>();
            json!({"等级":b.level,"样本数":build["sampleCount"],"过渡名单":names,"未见持有":need})
        });
        let mut plan = json!({"本阵容运营":self.adaptation(),"教练策略":rules,"运营参考":knowledge::guides::select(&self.db,c,&b.strategies),"本轮搜牌":burst,"当前人口样本":stage,"已观测回合":history,"本轮变动":changes,"当前":now,"本轮存钱目标":saving,"下轮复核":{
            "主力":self.name(id),"任务未确认":gate,"估算升级费用":self.level_cost(),"保留主力费用后可刷新":if gate || quest || priority{Some(0)}else{rolls},
            "同行压力":rivals},"再下一轮":if rivals>=2{"同行仍多则两星停搜，复核备选"}else{"主力两星后再考虑升人口"},
            "未锁定时备选":pivot,"锁定后可建议转向":self.switch_option(),"限制":"预算只按当前金币推算，每轮重新核实，不能预支收入"});
        if let Some(guide) = self.current_guide() {
            plan[datatft::SOURCE] = guide;
        }
        plan
    }
    fn economy(&self, buy: &str) -> Value {
        let Some(gold) = self.b.gold else {
            return json!({"提示":"金币未知，无法计算预算"});
        };
        let price = if buy.is_empty() {
            0
        } else {
            let Some(p) = self
                .shop_card(buy)
                .and_then(|h| h["price"].as_u64())
                .filter(|p| *p <= 99)
            else {
                return json!({"错误":"当前商店没有该弈子或费用未知"});
            };
            p as u16
        };
        let Some(left) = gold.checked_sub(price) else {
            return json!({"错误":"金币不足"});
        };
        if price > 0 && left < self.funds().protect {
            return json!({"错误":"买后低于投资保留线","保留":self.funds().protect,"买后":left});
        }
        let level_cost = self.level_cost();
        let priority = self.priority_price();
        let pair = self.b.timing.as_ref().filter(|t| t.pair_reserve.is_some());
        // A simulated purchase is never evidence that this same exception
        // is still available on the following board.
        let rolls = self.roll_plan(gold).map(|(max, keep)| {
            if pair.is_some() && !buy.is_empty() {
                0
            } else {
                max.min(left.saturating_sub(keep) / 2)
            }
        });
        let stop = rolls.filter(|n| *n > 0).map(|n| left - n * 2);
        // Never present a zero interest floor as permission to roll to zero.
        let run = stop.zip(pair);
        let floor = run.map_or_else(|| self.reserve(gold), |(cash, _)| cash);
        let saving = buy.is_empty().then(|| self.saving_target()).flatten();
        let threshold = level_cost
            .filter(|_| saving.is_none())
            .and_then(|cost| self.level_threshold(gold, cost));
        let mut result = json!({"买入":buy,"花费":price,"剩余":left,"按上限刷新后停手金币":stop,"常规利息":self.funds().interest(left),"建议保留":floor,
          "本店优先牌预留":priority,"保留预算后最多刷新次数":rolls,
          "本轮可升级":self.b.timing.as_ref().map(|_| self.can_level() && buy.is_empty()),
          "刷新目标":self.b.timing.as_ref().filter(|_| rolls.is_some_and(|n| n>0)).map(|t| self.name(&t.id)),"升下一级预计费用":level_cost,
          "本轮存钱目标":saving,"升级目标金币":threshold,
          "升完保留建议金币还差":threshold.map(|at|at.saturating_sub(left)),
          "升级后余额":level_cost.and_then(|cost| left.checked_sub(cost)),
          "估算规则":format!("付费刷新每次2金，{}金买{}经验，当前免费次数未确认", self.funds().xp_price,self.funds().xp_per_buy)});
        if let Some(after) = run.and_then(|(cash, t)| cash.checked_sub(self.price(&t.id)?)) {
            result["低血对子"] = json!({"命中并购买后最低余额":after,
                "命中并购买后少息":self.funds().interest(gold)-self.funds().interest(after),
                "范围":"只用于本轮指定对子，见牌即停，升级仍按原保留线"});
        }
        result
    }
    fn lookup(&self, query: &str) -> Value {
        let version = &self.b.version;
        let c = self.target_comp();
        let id = text(&c["compId"]);
        let implicit = query.trim().is_empty();
        if !implicit {
            if let Some(entry) = self.catalog_lookup(query.trim()) {
                return json!([entry]);
            }
        }
        let hero = if self.imported.is_some() {
            Self::carry_id(c).map(|id| self.name(id))
        } else {
            None
        };
        let result = if !implicit {
            knowledge::search(&self.dir, version, &clip(query.trim(), 32))
        } else if let Some(name) = hero {
            knowledge::search(&self.dir, version, name)
        } else if !id.is_empty() {
            knowledge::for_comp(&self.dir, version, id)
        } else {
            return json!([]);
        };
        let Ok(found) = result else { return json!([]) };
        Value::Array(
            list(&found)
                .iter()
                .filter(|row| {
                    // External prose can only enter via the current roster and phase.
                    if row["source"] == knowledge::guides::SOURCE
                        || row["source"] == datatft::SOURCE
                    {
                        return false;
                    }
                    // The player's search index is deliberately fuzzy. In a live
                    // tool, only a roster-specific entry with the selected ID
                    // may explain the current plan. General facts and coach
                    // strategies have their own non-roster keys.
                    if !implicit
                        && matches!(
                            text(&row["source"]),
                            "DataTFT"
                                | knowledge::routes::SOURCE
                                | "本地推算"
                                | "过渡样本"
                                | "社区攻略"
                        )
                    {
                        return self.imported.is_none() && !id.is_empty() && row["id"] == id;
                    }
                    !implicit
                        || hero.is_none_or(|name| row["source"] == "弈子" && row["title"] == name)
                })
                .take(if implicit { 3 } else { 2 })
                .map(|row| {
                    let limit = if row["source"] == knowledge::routes::SOURCE {
                        320
                    } else {
                        140
                    };
                    json!({
                        "来源":row["source"],"版本":version,"日期":row["date"],
                        "标题":clip(text(&row["title"]),44),"摘要":clip(text(&row["body"]),limit)
                    })
                })
                .collect(),
        )
    }
    fn validate(&self, args: Value) -> Result<String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Action {
            action: String,
            plan: Option<String>,
            target: Option<String>,
            amount: Option<u16>,
            reason: String,
        }
        let a: Action = serde_json::from_value(args).context("动作格式有误")?;
        let reason = a.reason.trim();
        ensure!(
            !reason.is_empty()
                && reason.chars().count() <= 130
                && !reason.contains(['\n', '\r', '{', '}', '<', '>']),
            "建议说明格式有误"
        );
        let plain = reason.trim_end_matches(['。', '！', '!', '.', '…', ' ']);
        ensure!(
            !reason.contains("等赢")
                && !matches!(
                    plain,
                    "看情况" | "等来牌" | "先稳血" | "先存钱" | "等解锁后再搜主力"
                ),
            "建议说明需要具体运营动作"
        );
        let target = a.target.as_deref().unwrap_or_default().trim();
        ensure!(
            if a.action == "roll" {
                a.amount.is_some()
            } else {
                a.amount.is_none() || a.action == "buy" && a.amount == Some(1)
            },
            "请只为刷新指定次数"
        );
        let count = a.amount.unwrap_or(1);
        let b = &self.b;
        ensure!(
            b.choices.iter().all(|id| id.is_empty()) || a.action == "augment",
            "先处理强化选项"
        );
        let selected = self.plan_timing(a.plan.as_deref(), &a.action)?;
        let mut spent = 0;
        let title = match a.action.as_str() {
            "deploy" => {
                ensure!(
                    target.is_empty() && a.amount.is_none(),
                    "换人只采用工具核对结果"
                );
                self.deployment().context("当前没有可信的换人组合")?
            }
            "buy" => {
                let card = self.shop_card(target).context("商店里没有这张牌")?;
                ensure!(self.recruit(text(&card["id"])), "不在本局补牌或过渡目标内");
                let cost = self.price(text(&card["id"])).context("费用未知")?;
                ensure!(
                    count == 1 && b.gold.is_some_and(|gold| self.funds().spend(gold, cost)),
                    "买牌数量或预算不符"
                );
                spent = cost;
                format!("拿下{target} · {cost} 金")
            }
            "roll" => {
                ensure!(
                    self.priority_price().is_none(),
                    "本店有可拿的主力或合星牌，先别刷新"
                );
                ensure!(
                    !self.solving() && (!self.smeech_active() || self.available("7552")),
                    "史密奇任务未确认，先留牌核对羁绊"
                );
                for u in list(&self.target_comp()["heroes"]) {
                    let id = text(&u["heroId"]);
                    if self.pending(id) {
                        let name = self.name(id);
                        let other = list(&self.target_comp()["heroes"]).iter().any(|h| {
                            let key = text(&h["heroId"]);
                            let n = self.name(key);
                            !n.is_empty() && !self.pending(key) && reason.contains(n)
                        });
                        ensure!(
                            !reason.contains(name) && (u["isCarry"] != true || other),
                            "{name} 解锁未确认，先核对任务"
                        );
                    }
                }
                let gold = b.gold.context("金币未知")?;
                let timing = selected.or(b.timing.as_ref());
                let (max, _) = self
                    .roll_plan_for(gold, timing)
                    .context("刷新目标或费用未知")?;
                ensure!(
                    target.is_empty() && count > 0 && count <= max,
                    "刷新超出预算"
                );
                spent = count * 2;
                if let Some(t) = timing {
                    format!(
                        "最多 D {count} 次找{} · {} 金停",
                        self.name(&t.id),
                        gold - spent
                    )
                } else {
                    format!("最多刷新 {count} 次 · 留 {} 金", gold - spent)
                }
            }
            "level" => {
                let lvl = b.level.context("等级未知")?;
                let cost = self.level_cost().context("无法确认升级费用")?;
                let keep = self.priority_price().unwrap_or(0);
                ensure!(
                    (1..10).contains(&lvl)
                        && selected.map_or_else(|| self.can_level(), |t| t.level)
                        && count == 1
                        && target.is_empty()
                        && b.gold
                            .is_some_and(|gold| self.funds().spend(gold, cost + keep)),
                    "升级条件不符"
                );
                spent = cost;
                format!("升到 {} 级 · 约 {cost} 金", lvl + 1)
            }
            "pivot" => {
                ensure!(
                    count == 1
                        && (b.lock.is_empty() || self.switch_option() == Some(target))
                        && !target.is_empty()
                        && b.candidates.iter().skip(1).any(|r| {
                            let c = self.by_id("comps", &r.id);
                            r.needs == 0
                                && c["name"] == target
                                && !list(&c["heroes"])
                                    .iter()
                                    .any(|u| self.exclusive(text(&u["heroId"])))
                        }),
                    "转型目标不可用"
                );
                format!("考虑转向{target}")
            }
            "augment" => {
                let slot = self
                    .choice_slot(target)
                    .context("强化不在候选中或名称有歧义")?;
                format!("选第 {slot} 项 · {target}")
            }
            "hold" => {
                ensure!(
                    target.is_empty() && a.amount.unwrap_or(0) == 0,
                    "留钱动作不应指定目标"
                );
                "先留钱，不刷新".to_owned()
            }
            _ => anyhow::bail!("未知动作"),
        };
        // Keep the hold and its explanation consistent even above the reserve
        // when a full upgrade would still dip below it.
        let wallet = self.funds();
        if a.action == "hold" && wallet.protect > 0 {
            let reserve = wallet.protect;
            let Some(gold) = b.gold.filter(|g| *g >= reserve) else {
                return Ok(format!(
                    "{title}\n投资先攒到 {reserve} 金，优先用现有牌补强，结算后复核余额。"
                ));
            };
            if let Some(cost) = self.level_cost().filter(|&cost| !wallet.spend(gold, cost)) {
                let gap = reserve + cost - gold;
                return Ok(format!(
                    "{title}\n升级要 {cost} 金，守住投资的 {reserve} 金还差 {gap} 金，等经验变化后重算。"
                ));
            }
        }
        let reason = self.checked_reason(&a.action, spent, reason);
        Ok(format!("{title}\n{reason}"))
    }
}

// A model may suggest when to recheck changed evidence, never initiate a
// background request or postpone an urgent event. Only publish validated actions.
#[derive(serde::Serialize)]
pub(super) struct Review {
    action: String,
    after: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    marker: Option<&'static str>,
}

#[derive(Default, Clone)]
pub(super) struct Trace {
    review: Arc<Mutex<Option<Review>>>,
    names: Arc<Mutex<Vec<&'static str>>>,
    approved_mark: Arc<Mutex<Option<BoardMark>>>,
    progress: Option<Arc<dyn Fn(&'static str, Value) + Send + Sync>>,
}
impl Trace {
    pub fn observe(callback: impl Fn(&'static str, Value) + Send + Sync + 'static) -> Self {
        Self {
            progress: Some(Arc::new(callback)),
            ..Default::default()
        }
    }
    fn notify(&self, stage: &'static str, details: Value) {
        if let Some(send) = &self.progress {
            send(stage, details)
        }
    }
    pub fn take_review(&self) -> Option<Review> {
        self.review.lock().unwrap().take()
    }
    pub fn take_mark(&self) -> Option<BoardMark> {
        self.approved_mark.lock().unwrap().take()
    }
    pub fn names(&self) -> Vec<&'static str> {
        self.names.lock().unwrap().clone()
    }
    fn record(&self, name: &'static str) -> bool {
        let mut calls = self.names.lock().unwrap();
        if calls.len() >= 14 {
            return false;
        }
        calls.push(name);
        true
    }
}

fn tool(
    trace: &Trace,
    name: &'static str,
    desc: &str,
    schema: Value,
    call: impl Fn(Value) -> Value + Send + Sync + 'static,
) -> Result<DynamicTool> {
    let trace = trace.clone();
    Ok(DynamicTool::new(
        ToolName::new(name)?,
        desc,
        schema,
        move |args| {
            let result = if trace.record(name) {
                let result = call(args);
                // Report only the local result of a real calculation, never raw model arguments.
                if name == "compare_tempo" && result["守息"].is_object()
                    || name == "compare_plans" && result["方案"].is_array()
                {
                    trace.notify("tempo",json!({"next":result["当前局势"]["下个节点"]["回合"],"keep":result["当前局势"]["投资"]["保留金币"]}));
                }
                if name == "economy_plan" && result["花费"].as_u64().is_some_and(|n| n > 0) {
                    trace.notify("purchase",json!({"name":result["买入"],"cost":result["花费"],"left":result["剩余"],"interest":result["常规利息"]}));
                }
                result
            } else {
                json!({"错误":"工具调用已达上限"})
            };
            Box::pin(async move { Ok(ToolOutput::json(result)) })
        },
    ))
}

#[derive(Default)]
enum Proposal {
    #[default]
    None,
    Rejected,
    Conflict,
    Candidate(BoardMark),
}

pub(super) struct Tools {
    pub read: DynamicTool,
    pub rank: DynamicTool,
    pub money: DynamicTool,
    pub tempo: DynamicTool,
    pub plans: DynamicTool,
    pub route: DynamicTool,
    pub guide: DynamicTool,
    pub traits: DynamicTool,
    pub swap: DynamicTool,
    pub unlock: DynamicTool,
    pub check: DynamicTool,
    pub mark: DynamicTool,
    pub shop: DynamicTool,
    pub augment: DynamicTool,
    pub bench: DynamicTool,
    pending: Arc<Mutex<Proposal>>,
    snapshot: Arc<Snapshot>,
    trace: Trace,
}
impl Tools {
    pub fn new(dir: PathBuf, db: Arc<Value>, input: Value, trace: &Trace) -> Result<Self> {
        ensure!(input.to_string().len() <= 16_384, "棋盘信息过长");
        let b: Board = serde_json::from_value(input).context("棋盘格式错误")?;
        ensure!(
            !b.version.is_empty() && db["version"] == b.version,
            "阵容版本已变，请等下一帧"
        );
        let copies = crate::season_rules::field_copies(&db);
        ensure!(
            b.pieces
                .iter()
                .all(|(id, bench, _)| *bench || !copies.contains(&id.as_str()))
                && b.events.iter().all(|e| !copies.contains(&e.id.as_str())),
            "复制体位置无法确认本体，请等下一帧"
        );
        let imported = b.imported(&db)?;
        let snapshot = Snapshot {
            official: super::official::Catalog::load(&dir, &db),
            dir,
            db,
            b,
            imported,
        };
        // Stop before agent::analyze can invoke the provider. Matching
        // candidate slots are checked locally until selection is confirmed.
        ensure!(!snapshot.missing_augment(), "请先确认阵容需要的强化");
        ensure!(
            !snapshot.smeech_active() || snapshot.smeech_plan().is_some(),
            "请核对史密奇解锁方案"
        );
        snapshot.validate_formation()?;
        let state = Arc::new(snapshot);
        let s = state.clone();
        let rank = tool(
            trace,
            "rank_comps",
            "按偏好重排阵容，保留已锁定方向。",
            json!({"type":"object","properties":{"goal":{"type":"string","enum":["balance","safe","win","uncontested"]}},"additionalProperties":false}),
            move |a| s.rank(text(&a["goal"])),
        )?;
        let s = state.clone();
        let money = tool(
            trace,
            "economy_plan",
            "按当前商店模拟买一张指定牌后的利息、刷新和升级预算，省略 buy 表示不买。",
            json!({"type":"object","properties":{"buy":{"type":"string"}},"additionalProperties":false}),
            move |a| s.economy(text(&a["buy"])),
        )?;
        let s = state.clone();
        let tempo = tool(
            trace,
            "compare_tempo",
            "比较守息、升一级和限次搜对子，核对上轮计划与场面，选填 buy 模拟当前可买的一张目标牌，不能预支收入。",
            json!({"type":"object","properties":{"buy":{"type":"string","maxLength":32}},"additionalProperties":false}),
            move |a| s.compare_tempo(text(&a["buy"])),
        )?;
        let s = state.clone();
        let plans = tool(
            trace,
            "compare_plans",
            "按本轮方案编号比较留钱、升一级和限次刷新。省略 ids 查看全部。只可选择本轮可执行的方案，不提前补位或购买。",
            json!({"type":"object","properties":{"ids":{"type":"array","minItems":1,"maxItems":3,"uniqueItems":true,
                "items":{"type":"string","enum":["hold","level","roll"]}}},"additionalProperties":false}),
            move |a| s.compare_plans(a),
        )?;
        let s = state.clone();
        let route = tool(
            trace,
            "plan_rounds",
            "按近期实测、血量、同行和主力解锁重算本轮行动、下轮预算与停搜条件。",
            json!({"type":"object","properties":{},"additionalProperties":false}),
            move |_| s.rounds(),
        )?;
        let s = state.clone();
        let guide = tool(
            trace,
            "lookup_guide",
            "按当前版本查阵容、弈子解锁、羁绊、装备、强化或教练策略，例如低血稳场、升人口、停手。",
            json!({"type":"object","properties":{"query":{"type":"string","maxLength":32}},"additionalProperties":false}),
            move |a| s.lookup(text(&a["query"])),
        )?;
        let s = state.clone();
        let traits=tool(trace,"compare_traits",
            "比较备战席和本店来牌的单张补羁绊效果，列出新增、失去及升降档。可填 trait 指定羁绊全名。只作试算。",
            json!({"type":"object","properties":{"trait":{"type":"string","maxLength":32}},"additionalProperties":false}),
            move |a|s.compare_traits(a))?;
        let s = state.clone();
        let swap=tool(trace,"check_swap",
            "按弈子全名试算单次换人和任务进度。hero 是备战席或本店来牌，满员时 off 是拟换下的弈子。商店牌仅作预览，不授权换人。",
            json!({"type":"object","required":["hero"],"properties":{"hero":{"type":"string","maxLength":32},"off":{"type":"string","maxLength":32}},"additionalProperties":false}),
            move |a|s.check_swap(a))?;
        let s = state.clone();
        let unlock=tool(trace,"unlock_routes",
            "按备战席一步可达、本店能补、仍须等牌比较任务，列出换入、换下、进度和代价。可填 hero 指定目标全名。满进度未确认时仍须等结算。",
            json!({"type":"object","properties":{"hero":{"type":"string","maxLength":32}},"additionalProperties":false}),
            move |a|s.unlock_routes(a))?;
        let s = state.clone();
        let check = tool(
            trace,
            "validate_action",
            "核对动作、实际来牌、预留主力费用后的刷新预算、锁定和候选强化。",
            json!({"type":"object","required":["action","reason"],"additionalProperties":false,"properties":{
                "action":{"type":"string","enum":["buy","roll","level","hold","pivot","augment","deploy"]},
                "plan":{"type":"string","enum":["hold","level","roll"]},
                "target":{"type":["string","null"]},"amount":{"type":["integer","null"]},"reason":{"type":"string","maxLength":130}}}),
            move |a| match s.validate(a) {
                Ok(line) => json!({"valid":true,"text":line}),
                Err(e) => json!({"valid":false,"error":e.to_string()}),
            },
        )?;
        let pending = Arc::new(Mutex::new(Proposal::None));
        let marker = |kind| markers::register(kind, trace, &state, &pending);
        let mark = marker(markers::Kind::Board)?;
        let shop = marker(markers::Kind::Shop)?;
        let augment = marker(markers::Kind::Augment)?;
        let bench = marker(markers::Kind::Bench)?;
        // Bundle local observations into the same turn, including the rolling plan.
        let (r, m, k, p) = (rank.clone(), money.clone(), guide.clone(), route.clone());
        let report = trace.clone();
        let trace = trace.clone();
        let snapshot = state.clone();
        let read = DynamicTool::new(
            ToolName::new("read_state")?,
            "读取棋盘，同时获取推荐、预算和当季运营资料。",
            json!({"type":"object","properties":{},"additionalProperties":false}),
            move |_| {
                let (r, m, k, p, s) = (r.clone(), m.clone(), k.clone(), p.clone(), state.clone());
                let allowed = trace.record("read_state");
                let step = trace.clone();
                Box::pin(async move {
                    if !allowed {
                        return Ok(ToolOutput::json(json!({"错误":"停止重复读取"})));
                    }
                    let ranked = r.run(json!({})).await?;
                    let budget = m.run(json!({})).await?;
                    let plan = p.run(json!({})).await?;
                    let facts = k.run(json!({})).await?;
                    let ranks = ranked.as_json().and_then(Value::as_array);
                    let first = ranks.and_then(|rows| rows.first());
                    // Report the paragraph actually selected by the local
                    // planner. No external prose goes into the progress event.
                    let guide = plan.as_json().and_then(|selection| {
                        let phase = selection.get(datatft::SOURCE)?.get("阶段")?.as_str()?;
                        Some(json!({"id":s.target_comp()["compId"],"round":s.b.round,
                            "version":s.b.version,"phase":phase}))
                    });
                    step.notify(
                        "compared",
                        json!({
                            "count":ranks.map_or(0,Vec::len),
                            "name":first.map(|c|&c["阵容"]),
                            "compId":s.ranked("").first().map(|c|&c.id),
                            "guide":guide,
                            "matched":first.map(|c|&c["已持有数"]),
                            "contested":first.map(|c|&c["记录同行"]),
                            "reserve":budget.as_json().map(|b|&b["建议保留"]),
                            "facts":facts.as_json().and_then(Value::as_array).map_or(0,Vec::len)
                        }),
                    );
                    let mut board = s.state();
                    if let Some(menu) = s.plan_menu() {
                        board["方案"] = menu;
                    }
                    Ok(ToolOutput::json(
                        json!({"棋盘":board,"三回合规划":plan.as_json(),"阵容":ranked.as_json(),"经济":budget.as_json(),"知识库":facts.as_json()}),
                    ))
                })
            },
        );
        Ok(Self {
            read,
            rank,
            money,
            tempo,
            plans,
            route,
            guide,
            traits,
            swap,
            unlock,
            check,
            mark,
            shop,
            augment,
            bench,
            pending,
            snapshot,
            trace: report,
        })
    }
    fn take_proposal(&self) -> Proposal {
        std::mem::take(&mut *self.pending.lock().unwrap())
    }

    // A provider can return a final action immediately. Dispatch exactly
    // the same local Rig tool in that case, without another model turn.
    // Never repair a refused or conflicting explicit proposal.
    async fn link_action(&self, action: &str, target: &str) -> Proposal {
        if !matches!(action, "buy" | "deploy" | "augment") || self.snapshot.b.marks.is_empty() {
            return Proposal::None;
        }
        for option in self.snapshot.marker_options() {
            let hero = self.snapshot.mark_name(&option);
            let result = match option {
                BoardMark::Augment { .. } if action == "augment" && target == hero => {
                    self.augment.run(json!({"augment":hero})).await
                }
                BoardMark::Shop { .. } if action == "buy" && target == hero => {
                    self.shop.run(json!({"hero":hero})).await
                }
                BoardMark::Deploy { .. } if action == "deploy" => {
                    self.mark.run(json!({"kind":"deploy","hero":hero})).await
                }
                _ => continue,
            };
            let linked = self.take_proposal();
            return if result.is_ok() {
                linked
            } else {
                Proposal::Rejected
            };
        }
        Proposal::None
    }

    pub(super) fn has_plans(&self) -> bool {
        self.snapshot.has_plans()
    }
    pub(super) fn plans_invalid(&self) -> bool {
        let s = &self.snapshot;
        if s.b.plans.is_some() {
            return !self.has_plans();
        }
        s.b.timing.as_ref().is_some_and(|t| {
            t.pair_reserve.is_some()
                && s.b
                    .gold
                    .and_then(|g| s.roll_plan(g))
                    .is_none_or(|p| p.0 == 0)
        })
    }
    pub(super) fn compare_before_deciding(&self) -> bool {
        let s = &self.snapshot;
        let b = &s.b;
        if b.plans.is_some() {
            return self.has_plans();
        }
        if b.seconds_left.is_some_and(|n| n <= 8)
            || b.deployment.is_some()
            || b.choices.iter().any(|id| !id.is_empty())
            || b.gold.is_none()
            || b.level.is_none()
        {
            return false;
        }
        let Some(t) = &b.timing else { return false };
        t.stabilize
            || t.rush
            || (t.checkpoint.is_some() && !t.fill.is_empty())
            || (s.funds().protect > 0 && b.gold.is_some_and(|n| n >= s.funds().protect))
            || (s.danger() && (t.max > 0 || t.level))
            || s.has_due_plan()
    }
    pub async fn finish(&self, answer: &str) -> Result<String> {
        let raw = answer
            .trim()
            .trim_start_matches("\u{feff}")
            .trim_start_matches("```json")
            .trim_matches('`')
            .trim();
        // Tool calls stage a suggestion only. A rejected, cancelled or
        // conflicting final decision must never publish a board annotation.
        self.trace.take_mark();
        self.trace.take_review();
        let proposed = self.take_proposal();
        let mut args: Value =
            serde_json::from_str(raw).context("模型未返回规范动作，沿用本地建议")?;
        let after = args
            .as_object_mut()
            .and_then(|o| o.remove("reviewAfter"))
            .and_then(|v| v.as_u64())
            .filter(|n| *n <= 30)
            .map(|n| n as u8);
        let action = text(&args["action"]).to_owned();
        let target = text(&args["target"]).trim().to_owned();
        let checked = self.check.run(args).await?;
        let response = checked.as_json().context("动作校验失败")?;
        let message = response["text"]
            .as_str()
            .map(str::to_owned)
            .context("动作与当前棋盘不符，沿用本地建议")?;
        let (proposal, source) = match proposed {
            Proposal::None => (self.link_action(&action, &target).await, "linked"),
            other => (other, "model"),
        };
        let mark = match proposal {
            Proposal::Candidate(m) => (match &m {
                BoardMark::Deploy { .. } => action == "deploy",
                BoardMark::Shop { id } => action == "buy" && self.snapshot.name(id) == target,
                BoardMark::Augment { .. } => {
                    action == "augment" && self.snapshot.mark_name(&m) == target
                }
                BoardMark::Bench { .. } | BoardMark::Position { .. } | BoardMark::Equip { .. } => {
                    action == "hold"
                }
            })
            .then_some(m),
            _ => None,
        };
        let marker = mark.as_ref().map(|_| source);
        *self.trace.review.lock().unwrap() = Some(Review {
            action,
            after,
            marker,
        });
        *self.trace.approved_mark.lock().unwrap() = mark;
        Ok(message)
    }
}
