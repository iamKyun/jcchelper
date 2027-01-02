//! The tactical layer only accepts validated IDs and bounded decisions.
#[cfg(test)]
use super::Target;
use super::{BoardCue, Hint, Plan, Strip, Value};
use crate::board_mark::BoardMark;
use crate::coach::economy::Funds;
use crate::{data::valid_id, reader::Frame};
use serde::Deserialize;

// A local, conditional preview. It never authorizes a deployment or a Rig mark.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NextFill {
    pub id: String,
    pub level: u16,
    slot: usize,
    star: u8,
    row: Option<u8>,
    col: Option<u8>,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub gain: String,
    #[serde(skip)]
    pub cost: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Landing {
    id: String,
    slot: usize,
    star: u8,
    row: u8,
    col: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Board {
    pub(super) round: Option<String>,
    pub(super) level: Option<u16>,
    held_level: bool,
    closing: bool,
    last_second: bool,
    // A recovered position can still reserve a cell but cannot justify
    // spending the first tier of interest to chase a pair.
    pair_frame: bool,
    xp: Option<[u16; 2]>,
    low: bool,
    hp: Option<u16>,
    streak: Option<i16>,
    picked: Vec<String>,
    augment_icons: Vec<Vec<String>>,
    pub(super) field: Vec<(String, u8)>,
    pub(super) bench: Vec<(String, usize, u8)>,
    pub(super) owned: Vec<String>,
    pub(super) missions: Vec<crate::reader::missions::Reading>,
    pub(super) traits: std::collections::BTreeMap<String, u8>,
    items: Vec<String>,
    pub(super) choices: bool,
    // A reroll can replace just one card. Keep unreadable slots too.
    choice_ids: Vec<String>,
    choice_centers: Option<[u16; 3]>,
}
pub(super) fn anchors(frame: &Frame) -> Vec<(String, i32, i32)> {
    let mut anchors: Vec<_> = frame
        .pieces
        .iter()
        .filter_map(|p| {
            // An unknown piece still occupies space. It may prevent a
            // placement but cannot be the target of an item or swap.
            let id = p
                .name
                .as_deref()
                .filter(|_| !p.overlap && p.confidence >= 82)
                .unwrap_or_default();
            let x = i32::from(p.x);
            let y = i32::from(p.y) + 109;
            ((215..=795).contains(&x) && (335..=790).contains(&y))
                .then(|| (id.to_owned(), x, y.min(763)))
        })
        .collect();
    anchors.sort_unstable();
    anchors
}

impl Board {
    // A round OCR wobble must not discard a real watch list. Require a
    // simultaneous level drop into the opening curve, never a borrowed level.
    pub(super) fn restarted(&self, frame: &Frame) -> bool {
        let stage = |round: Option<&str>| match round?.as_bytes() {
            [n @ b'1'..=b'9', b'-', b'1'..=b'7'] => Some(*n - b'0'),
            _ => None,
        };
        let (Some(previous), Some(current)) =
            (stage(self.round.as_deref()), stage(frame.round.as_deref()))
        else {
            return false;
        };
        let shifted =
            previous >= 2 && current == 1 || previous >= 4 && frame.round.as_deref() == Some("2-1");
        shifted
            && frame.matched
            && !frame.draft
            && !frame.scout
            && !frame.replay
            && !frame.finished
            && frame.lineup_page.is_none()
            && frame.season_mismatch.is_none()
            && !self.held_level
            && !frame.economy.level_held
            && matches!((self.level, frame.economy.level),
                (Some(old @ 2..=11), Some(new @ 1..=4)) if new < old)
    }

    pub fn read(f: &Frame) -> Self {
        let mut board = Self {
            round: f.round.clone(),
            level: f.economy.level,
            held_level: f.economy.level_held,
            closing: f.economy.timer.is_some_and(|t| t < 5),
            last_second: f.economy.timer.is_some_and(|t| t < 2),
            pair_frame: matches!(f.economy.hp, Some(1..=35))
                && matches!(f.economy.timer, Some(9..=90))
                && f.shop_complete == Some(true)
                && f.pieces
                    .iter()
                    .all(|p| p.direct_bar() && p.slot.is_none_or(|slot| slot < 9)),
            xp: f.economy.xp,
            low: f.economy.hp.is_some_and(|hp| hp <= 35),
            hp: f.economy.hp,
            streak: f.streak,
            picked: f.picked.clone(),
            augment_icons: f.augment_icons.clone(),
            missions: f.missions.clone(),
            traits: f.traits.clone(),
            owned: f.units.clone(),
            items: f.items.clone(),
            choices: !f.choices.is_empty() || f.draft || f.combat,
            choice_ids: f.choices.clone(),
            choice_centers: f.choice_centers.filter(|_| !f.draft && !f.combat),
            ..Self::default()
        };
        // Ignore pixel jitter, recognition vectors and ordinary ticks. A duplicate
        // location cannot supply either end of an arrow.
        for p in &f.pieces {
            let unique = f
                .pieces
                .iter()
                .filter(|q| match p.slot {
                    Some(_) => p.slot == q.slot,
                    None => q.slot.is_none() && p.x == q.x && p.y == q.y,
                })
                .count()
                == 1;
            let id = p
                .name
                .as_ref()
                .filter(|id| {
                    unique
                        && !p.overlap
                        && p.confidence >= 82
                        && (1..=3).contains(&p.star)
                        && f.units.contains(id)
                        && valid_id(id)
                })
                .cloned()
                .unwrap_or_default();
            if let Some(slot) = p.slot {
                if slot < 9 {
                    board.bench.push((id, slot + 1, p.star));
                }
            } else {
                board.field.push((id, p.star));
            }
        }
        board.field.sort_unstable();
        board.owned.sort_unstable();
        board.bench.sort_unstable();
        board.items.sort_unstable();
        board
    }
    // The WebView nominates a carry ID, never a price or permission to buy.
    // Only a full, current board can justify risking one tier of interest.
    pub(super) fn checked_pair(
        &self,
        raw: &Value,
        plan: &Plan,
        strip: &Strip,
        db: &Value,
    ) -> Option<u16> {
        let pace = &raw["hud"]["pace"];
        let carry = pace["pairReserve"].as_str()?;
        let id = pace["id"].as_str()?;
        let level = self.level?;
        let price = |key: &str| {
            let hero = crate::synergy::hero(db, key)?;
            let mut matches = plan.targets.iter().filter(|t| t.id == key);
            let t = matches.next()?;
            (valid_id(key)
                && matches.next().is_none()
                && (1..=5).contains(&t.price)
                && hero["price"] == t.price
                && !t.name.is_empty()
                && hero["name"] == t.name)
                .then_some(t.price)
        };
        let target = price(id)?;
        let reserve = target.max(price(carry)?);
        if !self.pair_frame
            || self.held_level
            || self.choices
            || db["set"] != plan.season
            || !crate::season_rules::supports_plans(db)
            || self.round.as_deref() != Some(&plan.round)
            || !matches!(plan.round.as_bytes(), [b'1'..=b'9', b'-', b'1'..=b'7'])
            || !(target + 2..=10).contains(&level)
            || raw["manual"] != false
            || raw["rollHold"] != false
            || raw["rollScope"]
                .as_str()
                .is_none_or(|s| s.is_empty() || s.len() > 2048)
            || plan.transfer
            || raw["rolling"] == true
            || [
                "shopHero",
                "missionId",
                "unlock",
                "mark",
                "deployCell",
                "nextFill",
            ]
            .iter()
            .any(|key| !raw[*key].is_null())
            || !raw["hud"]["change"].is_null()
            || !crate::data::list(&raw["hud"]["gear"]).is_empty()
            || plan
                .hints
                .iter()
                .any(|h| matches!(h.label.as_str(), "上场" | "解锁"))
            || pace["kind"] != "roll"
            || pace["star"] != 2
            || pace["stabilize"] == true
            || self.missions.iter().any(|m| !m.done)
            || self
                .picked
                .iter()
                .chain(self.augment_icons.iter().flatten())
                .any(|id| Funds::pair_risk(db, id))
            || !strip.fully_read()
            || strip.ids.iter().flatten().any(|key| {
                key == id
                    || key == carry
                    || self.merge(key).is_some()
                    || plan
                        .targets
                        .iter()
                        .any(|t| t.id == *key && (t.priority || t.recruit))
                    || crate::synergy::hero(db, key).is_none_or(|h| {
                        !matches!(h["price"].as_u64(), Some(1..=5))
                            || h["name"].as_str().is_none_or(str::is_empty)
                    })
            })
        {
            return None;
        }
        let field = self.field.iter().map(|p| &p.0);
        let all = field.clone().chain(self.bench.iter().map(|p| &p.0));
        if self.field.len() != usize::from(level)
            || self.bench.len() > 9
            || self.field.windows(2).any(|w| w[0].0 == w[1].0)
            || all
                .clone()
                .any(|key| crate::synergy::name(db, key).is_none())
            || self
                .owned
                .iter()
                .any(|key| !all.clone().any(|known| key == known))
            || !self.field.iter().filter(|p| p.0 == id).map(|p| p.1).eq([1])
            || !self.bench.iter().filter(|p| p.0 == id).map(|p| p.2).eq([1])
        {
            return None;
        }
        Some(reserve)
    }

    // Unknown slots still occupy the bench. Only two independently read
    // one-stars can make room immediately when buying with a full bench.
    pub(super) fn can_buy(&self, id: &str) -> bool {
        self.bench.len() < 9 || self.bench.len() == 9 && self.merge(id).is_some()
    }

    pub(super) fn merge(&self, id: &str) -> Option<crate::merge::Merge> {
        if id.is_empty() {
            return None;
        }
        let slots = self
            .field
            .iter()
            .map(|p| (&p.0, p.1))
            .chain(self.bench.iter().map(|p| (&p.0, p.2)));
        let hidden = slots
            .clone()
            .filter(|(name, star)| name.is_empty() && !matches!(star, 1 | 3))
            .count();
        crate::merge::Merge::predict(
            slots.filter_map(|(name, star)| (name == id).then_some(Some(star))),
            hidden,
        )
    }
    pub(super) fn merge_star(&self, id: &str) -> Option<u8> {
        self.merge(id)?.exact()
    }

    fn anchor(anchors: &[(String, i32, i32)], id: &str) -> Option<(i32, i32)> {
        let mut found = anchors.iter().filter(|p| p.0 == id);
        let (_, x, y) = found.next()?;
        found.next().is_none().then_some((*x, *y))
    }

    pub(super) fn after_buy(&self, anchors: &[(String, i32, i32)], id: &str) -> Option<Hint> {
        if !self.deployed(id) || self.bench.iter().any(|p| p.0 == id) {
            return None;
        }
        let (x, y) = Self::anchor(anchors, id)?;
        Some(Hint {
            x,
            y,
            label: "买后换下".into(),
            key: true,
            cue: Some(BoardCue::AfterBuy),
        })
    }

    pub(super) fn next_fill(&self, plan: &Plan, raw: &Value, db: &Value) -> Option<NextFill> {
        if !raw.is_object()
            || self.choices
            || self.closing
            || self.held_level
            || self.round.as_deref() != Some(&plan.round)
            || plan.round.is_empty()
            || db["set"] != plan.season
        {
            return None;
        }
        let mut fill: NextFill = serde_json::from_value(raw.clone()).ok()?;
        let level = self.level?;
        if !(1..=9).contains(&level)
            || fill.level != level + 1
            || self.field.len() != usize::from(level)
            || self
                .field
                .iter()
                .any(|(id, star)| !valid_id(id) || !(1..=3).contains(star))
            || !(1..=9).contains(&fill.slot)
            || !(1..=3).contains(&fill.star)
            || self.benched(&fill.id) != Some(fill.slot)
            || !self
                .bench
                .iter()
                .any(|(id, slot, star)| id == &fill.id && *slot == fill.slot && *star == fill.star)
        {
            return None;
        }
        fill.name = crate::synergy::name(db, &fill.id)?.to_owned();
        fill.cost = self
            .xp
            .and_then(|[have, end]| plan.funds.level_cost(have, end));
        fill.gain = self.fill_gain(&fill, db).unwrap_or_default();
        Some(fill)
    }

    fn fill_gain(&self, fill: &NextFill, db: &Value) -> Option<String> {
        let mut field = crate::synergy::Field::new();
        for (id, star) in &self.field {
            let current = field.entry(id.as_str()).or_insert(*star);
            *current = (*current).max(*star);
        }
        let (name, level) =
            crate::synergy::fill_gain(db, field, &fill.id, fill.star, &self.traits)?.strongest;
        Some(format!("{level} {name}"))
    }

    // The projected bench card is text only. Paint a landing only from a new
    // deploy decision, using the current level, slot, star and occupied cells.
    pub(super) fn mark_landing(
        &self,
        plan: &mut Plan,
        anchors: &[(String, i32, i32)],
        raw: &Value,
        db: &Value,
    ) {
        let Some(change) = &plan.tactics.change else {
            return;
        };
        let Ok(next) = serde_json::from_value::<Landing>(raw.clone()) else {
            return;
        };
        if self.choices
            || self.last_second
            || self.held_level
            || self.field.is_empty()
            || self.round.as_deref() != Some(&plan.round)
            || plan.round.is_empty()
            || db["set"] != plan.season
            || !change.off.is_empty()
            || next.id != change.add
            || next.slot != change.slot
            || self.benched(&next.id) != Some(next.slot)
            || !(1..=9).contains(&next.slot)
            || !(1..=3).contains(&next.star)
            || !self
                .bench
                .iter()
                .any(|(id, slot, star)| id == &next.id && *slot == next.slot && *star == next.star)
            || crate::synergy::name(db, &next.id).is_none()
            || !self.level.is_some_and(|level| {
                (1..=10).contains(&level) && self.field.len() < usize::from(level)
            })
            || self.field.iter().any(|(id, _)| !valid_id(id))
            || plan.board_mark.as_ref().is_some_and(
                |mark| !matches!(mark, BoardMark::Deploy{id,off} if id==&next.id && off.is_empty()),
            )
            || plan.focus.offer.is_some()
            || plan.progress.is_some()
            || plan.next_fill.is_some()
        {
            return;
        }
        let Some((x, y)) = Self::anchor(anchors, &next.id).filter(|(_, y)| *y >= 700) else {
            return;
        };
        // All occupied field positions must be visible before an empty cell
        // can be inferred. A missing/occupied cell still allows the bench cue.
        let cell =
            BoardMark::cell(next.row, next.col).filter(|cell| self.empty_cell(anchors, *cell));
        plan.hints.retain(|hint| {
            let overlaps = |(u, v)| hint.x.abs_diff(u) < 52 && hint.y.abs_diff(v) < 35;
            !overlaps((x, y)) && !cell.is_some_and(overlaps)
        });
        plan.hints.push(Hint {
            x,
            y,
            label: format!("上场 {}", next.slot),
            key: true,
            cue: Some(BoardCue::Deploy),
        });
        if let Some((x, y)) = cell {
            plan.hints.push(Hint {
                x,
                y,
                label: "补位".into(),
                key: true,
                cue: Some(BoardCue::Position),
            });
        }
    }

    fn empty_cell(&self, anchors: &[(String, i32, i32)], landing: (i32, i32)) -> bool {
        let mut used = Vec::with_capacity(self.field.len());
        for (_, x, y) in anchors.iter().filter(|p| p.2 < 700) {
            let cell = (1..=4)
                .flat_map(|r| (1..=7).filter_map(move |c| BoardMark::cell(r, c)))
                .find(|(u, v)| x.abs_diff(*u) <= 24 && y.abs_diff(*v) <= 24);
            let Some(cell) = cell else { return false };
            if cell == landing || used.contains(&cell) {
                return false;
            }
            used.push(cell);
        }
        used.len() == self.field.len()
    }

    pub fn annotate(
        &self,
        plan: &mut Plan,
        anchors: &[(String, i32, i32)],
        raw: &Value,
        name: String,
        db: &Value,
        approved: bool,
    ) {
        if self.round.as_deref() != Some(&plan.round) || plan.round.is_empty() || self.last_second {
            return;
        }
        let Some(marker) = BoardMark::checked(raw) else {
            return;
        };
        if let BoardMark::Augment { id, slot } = &marker {
            let Some(centers) = self.choice_centers else {
                return;
            };
            let Some(title) = db["hex"][id].as_str().filter(|s| !s.is_empty()) else {
                return;
            };
            let index = usize::from(*slot - 1);
            if !approved
                || !self.choices
                || self.choice_ids.len() != 3
                || self.choice_ids[index] != *id
                || self
                    .choice_ids
                    .iter()
                    .filter(|k| {
                        !k.is_empty() && db["hex"][*k].as_str().is_some_and(|s| !s.is_empty())
                    })
                    .count()
                    < 2
                || self
                    .choice_ids
                    .iter()
                    .filter(|k| db["hex"][*k] == title)
                    .count()
                    != 1
                || db["set"] != plan.season
                || plan.season == 0
                || plan.ai != format!("选第 {slot} 项 · {title}")
            {
                return;
            }
            plan.hints.clear();
            plan.hints.push(Hint {
                x: i32::from(centers[index]),
                y: 295,
                label: "推荐".into(),
                key: true,
                cue: Some(BoardCue::Augment),
            });
            plan.board_mark = Some(marker);
            return;
        }
        if self.choices || name.is_empty() {
            return;
        }
        // Only the native Rig receipt can authorize a reworded hold.
        if matches!(
            &marker,
            BoardMark::Position { .. } | BoardMark::Equip { .. } | BoardMark::Bench { .. }
        ) && !approved
            && plan.ai != "先留钱，不刷新"
            && !plan.ai.starts_with("留钱 · 看")
        {
            return;
        }
        let unique = |id: &str| self.deployed(id) && !self.bench.iter().any(|p| p.0 == id);
        let anchor = |id: &str| Self::anchor(anchors, id);
        let mut cues = Vec::new();
        let mut add = |(x, y), label: String, cue| {
            cues.push(Hint {
                x,
                y,
                label,
                key: true,
                cue: Some(cue),
            })
        };
        match marker.clone() {
            BoardMark::Shop { .. } | BoardMark::Augment { .. } => return,
            BoardMark::Bench { id } => {
                let Some(slot) = self.benched(&id) else {
                    return;
                };
                if !approved
                    || db["set"] != plan.season
                    || plan.season == 0
                    || crate::synergy::name(db, &id) != Some(name.as_str())
                    || plan.tactics.change.is_some()
                    || plan.focus.offer.is_some()
                    || plan.progress.is_some()
                    || plan.cue.is_some()
                    || plan.transfer
                {
                    return;
                }
                let Some(at) = anchor(&id).filter(|(_, y)| *y >= 700) else {
                    return;
                };
                if plan.hints.iter().any(|h| {
                    h.x.abs_diff(at.0) < 45
                        && h.y >= 700
                        && matches!(h.label.as_str(), "上场" | "可卖" | "解锁")
                }) {
                    return;
                }
                add(at, format!("留 {slot}"), BoardCue::Keep);
            }
            BoardMark::Position { id, row, col } => {
                let Some(cell) = BoardMark::cell(row, col) else {
                    return;
                };
                if !unique(&id) || plan.tactics.change.as_ref().is_some_and(|m| m.off == id) {
                    return;
                }
                if anchors
                    .iter()
                    .any(|(_, x, y)| x.abs_diff(cell.0) <= 24 && y.abs_diff(cell.1) <= 24)
                {
                    return;
                }
                // A model placement takes the place of the local carry pointer.
                plan.hints.retain(|hint| hint.y >= 700);
                add(cell, name, BoardCue::Position);
                if let Some(from) = anchor(&id).filter(|(_, y)| *y < 700) {
                    add(from, "移".into(), BoardCue::Origin);
                }
            }
            BoardMark::Equip { id, item } => {
                if !unique(&id)
                    || !self.items.contains(&item)
                    || !plan.tactics.gear.iter().any(|g| {
                        g.to == id && g.item == item && matches!(g.mode, Mode::Give | Mode::Loan)
                    })
                {
                    return;
                }
                let Some(at) = anchor(&id) else {
                    return;
                };
                add(at, "给装".into(), BoardCue::Equip(item));
            }
            BoardMark::Deploy { id, off } => {
                let Some(m) = plan.tactics.change.as_ref() else {
                    return;
                };
                if db["set"] != plan.season
                    || m.add != id
                    || m.off != off
                    || self.benched(&id) != Some(m.slot)
                {
                    return;
                }
                let Some(incoming) = crate::synergy::name(db, &id) else {
                    return;
                };
                let outgoing = if off.is_empty() {
                    ""
                } else {
                    let Some(outgoing) = crate::synergy::name(db, &off) else {
                        return;
                    };
                    if self.level.map(usize::from) != Some(self.field.len()) {
                        return;
                    }
                    outgoing
                };
                let title = if off.is_empty() {
                    format!("有空位上{incoming}")
                } else {
                    format!("下{outgoing}，上{incoming}")
                };
                if plan.ai != title || name != incoming {
                    return;
                }
                let Some(at) = anchor(&id) else {
                    return;
                };
                let back = matches!(
                    &plan.cue,
                    Some(super::mission::Cue::Move { back: true, .. })
                );
                if !off.is_empty() {
                    let Some(out) = anchor(&off).filter(|_| unique(&off)) else {
                        return;
                    };
                    add(out, "换下".into(), BoardCue::Deploy);
                }
                let verb = if back { "换回" } else { "上场" };
                add(at, format!("{verb} {}", m.slot), BoardCue::Deploy);
                plan.cue = Some(super::mission::Cue::Move {
                    add: incoming.into(),
                    off: outgoing.into(),
                    back,
                });
                plan.hints.clear();
                plan.tactics.pace = None;
            }
        }
        plan.hints.retain(|h| {
            !cues
                .iter()
                .any(|p| p.x.abs_diff(h.x) < 52 && p.y.abs_diff(h.y) < 35)
        });
        plan.hints.extend(cues);
        plan.board_mark = Some(marker);
    }
    fn deployed(&self, id: &str) -> bool {
        valid_id(id) && self.field.iter().filter(|p| p.0 == id).count() == 1
    }
    pub(super) fn benched(&self, id: &str) -> Option<usize> {
        let mut seen = self.bench.iter().filter(|p| p.0 == id);
        let slot = seen.next()?.1;
        (valid_id(id) && seen.next().is_none() && !self.field.iter().any(|p| p.0 == id))
            .then_some(slot)
    }
}

#[derive(Clone, PartialEq, Debug, Deserialize, serde::Serialize)]
pub(super) struct Change {
    pub add: String,
    pub off: String,
    pub slot: usize,
}
#[derive(Clone, Copy, PartialEq, Debug, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    Give,
    After,
    Loan,
    Save,
}
#[derive(Clone, PartialEq, Debug, Deserialize, serde::Serialize)]
pub(super) struct Gear {
    pub item: String,
    pub to: String,
    pub mode: Mode,
}
#[derive(Clone, Copy, PartialEq, Debug, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Outlook {
    Wait,
    Push,
    Check,
}

fn near_round(now: &str, then: &str) -> bool {
    let ordinal = |round: &str| match round.as_bytes() {
        [stage @ b'1'..=b'9', b'-', turn @ b'1'..=b'7'] => Some((stage - b'1') * 7 + (turn - b'1')),
        _ => None,
    };
    ordinal(then)
        .zip(ordinal(now))
        .is_some_and(|(to, from)| (1..=3).contains(&to.saturating_sub(from)))
}

#[derive(Clone, PartialEq, Debug, Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(super) enum Pace {
    Bank {
        at: u16,
    },
    Plan {
        level: u16,
        round: String,
        mode: Outlook,
        fill: String,
    },
    Save {
        level: u16,
        at: u16,
    },
    Roll {
        id: String,
        max: u16,
        keep: u16,
        star: u8,
        #[serde(default)]
        stabilize: bool,
    },
    Level {
        level: u16,
        #[serde(default)]
        remix: bool,
        #[serde(default)]
        rush: bool,
        at: u16,
        now: bool,
        fill: String,
        seek: String,
        when: u16,
    },
    Wait {
        id: String,
        at: u16,
    },
    Later {
        id: String,
        level: u16,
    },
    Done {
        id: String,
    },
    Hold,
}

#[derive(Clone, PartialEq, Default, Debug, Deserialize, serde::Serialize)]
#[serde(default)]
pub(super) struct Tactics {
    pub change: Option<Change>,
    pub gear: Vec<Gear>,
    pub pace: Option<Pace>,
}
impl Tactics {
    pub fn checked(
        raw: &Value,
        board: &Board,
        strip: &Strip,
        plan: &Plan,
        db: &Value,
    ) -> Option<Self> {
        if board.choices || !raw.is_object() || crate::data::list(&raw["gear"]).len() > 3 {
            return None;
        }
        let mut data: Self = serde_json::from_value(raw.clone()).ok()?;
        if let Some(m) = &data.change {
            if board.benched(&m.add) != Some(m.slot)
                || if m.off.is_empty() {
                    board.held_level || board.field.len() >= usize::from(board.level?)
                } else {
                    !board.deployed(&m.off) || board.bench.iter().any(|p| p.0 == m.off)
                }
            {
                return None;
            }
        }
        // Every handoff, including a reservation, needs its own observed
        // copy. Keep the original assignment order for drawing and marks.
        let mut inventory: Vec<_> = board.items.iter().collect();
        data.gear.retain(|g| {
            if !valid_id(&g.item)
                || !valid_id(&g.to)
                || data.change.as_ref().is_some_and(|m| m.off == g.to)
            {
                return false;
            }
            let receiver = match g.mode {
                Mode::Give | Mode::Loan => board.deployed(&g.to),
                Mode::After => data.change.as_ref().is_some_and(|m| m.add == g.to),
                Mode::Save => !board.deployed(&g.to),
            };
            if !receiver {
                return false;
            }
            let Some(i) = inventory.iter().position(|held| *held == &g.item) else {
                return false;
            };
            inventory.swap_remove(i);
            true
        });
        data.pace = data.pace.filter(|p| {
            if raw["pace"].get("pairReserve").is_some() && plan.pair_reserve.is_none() {
                return false;
            }
            if board.low && matches!(p, Pace::Level { rush: false, .. }) && data.change.is_some() {
                return false;
            }
            if matches!(
                p,
                Pace::Roll { .. }
                    | Pace::Level { now: true, .. }
                    | Pace::Plan {
                        mode: Outlook::Push,
                        ..
                    }
            ) && (board.closing || board.held_level)
            {
                return false;
            }
            (!matches!(p, Pace::Plan { .. }) || board.round.as_deref() == Some(&plan.round))
                && p.with_budget(board, strip, plan, db)
        });
        (data != Self::default()).then_some(data)
    }
}
impl Pace {
    #[cfg(test)]
    fn allowed(&self, b: &Board, strip: &Strip, targets: &[Target]) -> bool {
        let plan = Plan {
            targets: targets.to_vec(),
            ..Plan::default()
        };
        self.with_budget(b, strip, &plan, &Value::Null)
    }
    fn with_budget(&self, b: &Board, strip: &Strip, plan: &Plan, db: &Value) -> bool {
        let targets = &plan.targets;
        let funds = plan.funds;
        let next_fill = plan.next_fill.as_ref();
        let pair_reserve = plan.pair_reserve;
        let Some(gold) = strip.gold else {
            return false;
        };
        if funds.protect > gold {
            return funds.protect > 0 && matches!(self, Self::Bank { at } if *at == funds.protect);
        }
        let Some(level) = b.level.filter(|l| (1..=11).contains(l)) else {
            return false;
        };
        let goal = |id: &str| {
            targets
                .iter()
                .find(|t| t.id == id && t.recruit && valid_id(id))
        };
        if strip
            .ids
            .iter()
            .flatten()
            .any(|id| goal(id).is_some_and(|t| funds.protect == 0 || funds.spend(gold, t.price)))
        {
            return false;
        }
        let matched = |id: &str| next_fill.is_some_and(|n| n.level == level + 1 && n.id == id);
        match self {
            Self::Bank { .. } => false,
            Self::Plan {
                level: next,
                round,
                mode,
                fill,
            } => {
                *next == level + 1
                    && *next <= 10
                    && b.round.as_deref().is_some_and(|now| near_round(now, round))
                    && (if *mode == Outlook::Push {
                        matched(fill)
                            && b.xp
                                .and_then(|[have, end]| funds.level_cost(have, end))
                                .is_some_and(|cost| gold >= cost + funds.pressure_floor(gold))
                    } else {
                        fill.is_empty() || *mode == Outlook::Check && matched(fill)
                    })
            }
            Self::Save { level: current, at } => {
                let Some(cost) = b.xp.and_then(|[have, end]| funds.level_cost(have, end)) else {
                    return false;
                };
                *current == level && level < 10 && funds.saving(gold, cost, b.low) == Some(*at)
            }
            Self::Roll {
                id,
                max,
                keep,
                star,
                stabilize,
            } => {
                let floor = if let Some(reserve) = pair_reserve {
                    let Some(floor) = funds.pair_floor(gold) else {
                        return false;
                    };
                    if *keep < reserve + floor {
                        return false;
                    }
                    floor
                } else if *stabilize {
                    let ones = b.field.iter().filter(|p| p.0 == *id && p.1 == 1).count()
                        + b.bench.iter().filter(|p| p.0 == *id && p.2 == 1).count();
                    if ones != 2 || *star != 2 {
                        return false;
                    }
                    funds.pressure_floor(gold)
                } else {
                    funds.floor(gold, b.low)
                };
                (1..=if b.low || *stabilize { 3 } else { 5 }).contains(max)
                    && matches!(star, 0 | 2 | 3)
                    && gold.checked_sub(2 * max) == Some(*keep)
                    && goal(id).is_some_and(|t| *keep >= floor + t.price)
            }
            Self::Level {
                level: next,
                remix,
                rush,
                at,
                now,
                fill,
                seek,
                when,
            } => {
                let Some(cost) = b.xp.and_then(|[have, end]| funds.level_cost(have, end)) else {
                    return false;
                };
                let threshold = if *rush {
                    if *remix || !*now || !matched(fill) {
                        return false;
                    }
                    cost + funds.pressure_floor(gold)
                } else if *remix {
                    if level != 8
                        || b.hp.is_none_or(|hp| hp <= 35)
                        || db["set"] != plan.season
                        || b.owned.iter().any(|id| id == "7552")
                        || b.round
                            .as_deref()
                            .and_then(|r| r.split('-').next()?.parse::<u8>().ok())
                            .is_none_or(|stage| stage < 4)
                    {
                        return false;
                    }
                    let Some(reserve) = crate::smeech::reserve(db, |id| {
                        b.field.iter().any(|p| p.0 == id) || b.bench.iter().any(|p| p.0 == id)
                    }) else {
                        return false;
                    };
                    cost + funds.protect.max(reserve)
                } else {
                    funds.threshold(gold, cost, b.low)
                };
                // A full bench-to-board projection can already prove a
                // breakpoint. Keep the normal budget and never chain a roll.
                let immediate_gain = *now
                    && !*remix
                    && seek.is_empty()
                    && *when == 0
                    && matches!(b.hp, Some(1..=35))
                    && strip.fully_read()
                    && matched(fill)
                    && next_fill.is_some_and(|n| n.cost == Some(cost) && !n.gain.is_empty());
                *next == level + 1
                    && *next <= 10
                    && (*rush || !b.low || immediate_gain)
                    && (*rush || *remix || funds.saving(gold, cost, b.low).is_none())
                    && *at == threshold
                    && *now == (gold >= *at)
                    && (fill.is_empty() || matched(fill))
                    && (seek.is_empty() && *when == 0 || when == next && goal(seek).is_some())
            }
            Self::Wait { id, at } => goal(id).is_some() && gold < *at && *at <= 999,
            Self::Later { id, level: next } => {
                goal(id).is_some() && *next == level + 1 && *next <= 10
            }
            Self::Done { id } => goal(id).is_some(),
            Self::Hold => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn level_for_unlock_checks_the_current_reward_price_and_investment() {
        let mut db: Value =
            serde_json::from_str(include_str!("../../../tests/smeech.json")).unwrap();
        let price = &mut db["heroes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|h| h["id"] == "7552")
            .unwrap()["price"];
        *price = json!(7);
        let b = Board {
            level: Some(8),
            round: Some("5-2".into()),
            xp: Some([68, 76]),
            hp: Some(54),
            ..Default::default()
        };
        let p = Plan {
            season: 19,
            ..Default::default()
        };
        let allowed = |board: &Board, plan: &Plan, at: u16, gold: u16, now: bool| {
            let strip = Strip {
                gold: Some(gold),
                ..Default::default()
            };
            let v = json!({"pace":{"kind":"level","level":9,"remix":true,"at":at,"now":now,"fill":"","seek":"","when":0}});
            Tactics::checked(&v, board, &strip, plan, &db).is_some()
        };
        assert!(!allowed(&b, &p, 33, 34, true));
        assert!(allowed(&b, &p, 35, 34, false));
        assert!(!allowed(&b, &p, 35, 34, true));
        assert!(allowed(&b, &p, 35, 35, true));
        assert!(!allowed(
            &Board {
                hp: None,
                ..b.clone()
            },
            &p,
            35,
            35,
            true
        ));
        let mut bank = p;
        bank.funds.protect = 80;
        assert!(!allowed(&b, &bank, 35, 87, true));
        assert!(allowed(&b, &bank, 88, 87, false));
        assert!(allowed(&b, &bank, 88, 88, true));
    }
    #[test]
    fn next_round_is_an_adjacent_level_and_only_a_short_look_ahead() {
        assert!(near_round("2-3", "2-5"));
        assert!(near_round("2-6", "3-2"));
        for later in ["2-3", "1-7", "2-7", "2-8", "3-2", "2-05", "2-5 升级"] {
            assert!(!near_round("2-3", later), "{later}");
        }
        let b = Board {
            level: Some(5),
            round: Some("2-3".into()),
            ..Board::default()
        };
        let strip = Strip {
            gold: Some(13),
            ..Strip::default()
        };
        let p = Plan {
            round: "2-3".into(),
            ..Plan::default()
        };
        let mut v =
            json!({"pace":{"kind":"plan","round":"2-5","level":6,"mode":"check","fill":""}});
        let allowed = |v: &Value| Tactics::checked(v, &b, &strip, &p, &Value::Null).is_some();
        assert!(allowed(&v));
        v["pace"]["level"] = json!(9);
        assert!(!allowed(&v));
        v["pace"]["level"] = json!(6);
        v["pace"]["mode"] = json!("wait");
        assert!(allowed(&v));
        v["pace"]["mode"] = json!("push");
        assert!(!allowed(&v));
        v["pace"]["fill"] = json!("4569");
        assert!(!allowed(&v), "商店目标不能冒充在手补位");
    }
    #[test]
    fn low_health_level_requires_a_live_bench_breakpoint_then_a_real_slot() {
        let mut b = Board {
            round: Some("5-2".into()),
            level: Some(8),
            hp: Some(30),
            low: true,
            xp: Some([64, 76]),
            field: (1..=8).map(|i| (i.to_string(), 1)).collect(),
            bench: vec![("9".into(), 4, 1)],
            ..Board::default()
        };
        let heroes: Vec<_> = (1..=9)
            .map(|i| {
                let traits = if i <= 6 || i == 9 {
                    vec!["五杀乐队"]
                } else {
                    vec![]
                };
                json!({"id":i.to_string(),"name":format!("弈子{i}"),"traits":traits})
            })
            .collect();
        let db = json!({"set":19,"heroes":heroes,"traits":[{"name":"五杀乐队","numList":"3|5|7"}]});
        let fill = json!({"id":"9","level":9,"slot":4,"star":1});
        let up = json!({"pace":{"kind":"level","level":9,"at":22,"now":true,"fill":"9","seek":"","when":0}});
        let strip = Strip {
            gold: Some(40),
            empty: [true; 5],
            ..Strip::default()
        };
        let allowed = |b: &Board, strip: &Strip, raw: &Value| {
            let mut p = Plan {
                round: "5-2".into(),
                season: 19,
                ..Plan::default()
            };
            p.next_fill = b.next_fill(&p, &fill, &db);
            Tactics::checked(raw, b, strip, &p, &Value::Null).is_some_and(|t| t.pace.is_some())
        };
        assert!(allowed(&b, &strip, &up));
        let mut no_gain = b.clone();
        no_gain.field[5].0 = "7".into();
        assert!(!allowed(&no_gain, &strip, &up));
        let mut swap = up.clone();
        swap["change"] = json!({"add":"9","off":"1","slot":4});
        assert!(!allowed(&b, &strip, &swap));
        for (key, value) in [
            ("at", json!(32)),
            ("level", json!(10)),
            ("rush", json!(true)),
            ("now", json!(false)),
            ("fill", json!("")),
            ("seek", json!("1")),
        ] {
            let mut bad = up.clone();
            bad["pace"][key] = value;
            assert!(!allowed(&b, &strip, &bad), "{key}");
        }
        let mut changed = strip.clone();
        changed.gold = Some(21);
        assert!(!allowed(&b, &changed, &up));
        changed.gold = Some(40);
        changed.empty[3] = false;
        assert!(!allowed(&b, &changed, &up));
        for changed in [
            Board {
                xp: None,
                ..b.clone()
            },
            Board {
                held_level: true,
                ..b.clone()
            },
            Board {
                closing: true,
                ..b.clone()
            },
            Board {
                round: Some("5-3".into()),
                ..b.clone()
            },
            Board {
                traits: [("五杀乐队".into(), 7)].into(),
                ..b.clone()
            },
            Board {
                bench: vec![("9".into(), 4, 2)],
                ..b.clone()
            },
            Board {
                bench: vec![("9".into(), 3, 1)],
                ..b.clone()
            },
            Board {
                bench: vec![],
                ..b.clone()
            },
        ] {
            assert!(!allowed(&changed, &strip, &up));
        }
        // The level projection permits neither an immediate deployment nor
        // one after a guessed ninth slot. Only a new actual level does.
        let deploy = json!({"change":{"add":"9","off":"","slot":4}});
        let can_deploy = |b: &Board| {
            Tactics::checked(&deploy, b, &strip, &Plan::default(), &Value::Null).is_some()
        };
        assert!(!can_deploy(&b));
        b.level = Some(9);
        b.held_level = true;
        assert!(!can_deploy(&b));
        b.held_level = false;
        assert!(can_deploy(&b));
        assert!(!allowed(&b, &strip, &up));
    }
    #[test]
    fn investment_stays_protected_through_full_and_emergency_spending() {
        let invest = Funds {
            protect: 80,
            ..Funds::default()
        };
        let mut b = Board {
            level: Some(5),
            xp: Some([2, 20]),
            round: Some("2-3".into()),
            field: (1..=5).map(|i| (i.to_string(), 1)).collect(),
            bench: vec![("4569".into(), 4, 2)],
            ..Board::default()
        };
        let mut p = Plan {
            round: "2-3".into(),
            season: 19,
            funds: invest,
            ..Plan::default()
        };
        let db = json!({"set":19,"heroes":[{"id":"4569","name":"替补"}]});
        p.next_fill = b.next_fill(&p, &json!({"level":6,"slot":4,"star":2,"id":"4569"}), &db);
        let allowed = |b: &Board, p: &Plan, gold, pace: Value| {
            let strip = Strip {
                gold: Some(gold),
                ..Strip::default()
            };
            Tactics::checked(&json!({"pace":pace}), b, &strip, p, &Value::Null).is_some()
        };
        let preview = json!({"kind":"plan","round":"2-5","level":6,"mode":"push","fill":"4569"});
        assert!(!allowed(&b, &p, 99, preview.clone()));
        assert!(allowed(&b, &p, 100, preview.clone()));
        b.xp = None;
        assert!(!allowed(&b, &p, 105, preview));
        b.xp = Some([2, 20]);
        let bank = json!({"kind":"bank","at":80});
        assert!(allowed(&b, &p, 79, bank.clone()));
        assert!(!allowed(&b, &p, 80, bank.clone()));
        assert!(!allowed(&b, &p, 79, json!({"kind":"bank","at":50})));
        let mut up =
            json!({"kind":"level","level":6,"at":100,"now":false,"fill":"4569","seek":"","when":0});
        assert!(!allowed(&b, &p, 79, up.clone()));
        assert!(allowed(&b, &p, 81, up.clone()));
        up["rush"] = json!(true);
        assert!(!allowed(&b, &p, 81, up.clone()));
        up["now"] = json!(true);
        b.low = true;
        assert!(!allowed(&b, &p, 99, up.clone()));
        assert!(allowed(&b, &p, 100, up.clone()));
        p.funds = Funds::default();
        assert!(!allowed(&b, &p, 79, bank));
        up["at"] = json!(40);
        assert!(allowed(&b, &p, 40, up.clone()));
        up["remix"] = json!(true);
        assert!(!allowed(&b, &p, 40, up.clone()));
        up["remix"] = json!(false);
        p.next_fill = None;
        assert!(!allowed(&b, &p, 40, up));
        b.low = false;
        p.funds.cap = 70;
        assert!(allowed(
            &b,
            &p,
            52,
            json!({"kind":"save","at":60,"level":5})
        ));
        p.funds.cap = 100;
        assert!(allowed(
            &b,
            &p,
            88,
            json!({"kind":"save","at":90,"level":5})
        ));
    }
    #[test]
    fn stabilize_only_pursues_a_verified_pair_and_reserves_the_purchase() {
        let mut b = Board {
            level: Some(6),
            field: vec![("4569".into(), 1)],
            bench: vec![("4569".into(), 4, 1)],
            ..Board::default()
        };
        let mut p = Plan {
            targets: vec![Target {
                id: "4569".into(),
                price: 4,
                recruit: true,
                ..Target::default()
            }],
            ..Plan::default()
        };
        let allowed = |b: &Board, p: &Plan, gold: u16, max: u16| {
            let strip = Strip {
                gold: Some(gold),
                ..Strip::default()
            };
            let raw = json!({"pace":{"kind":"roll","id":"4569","star":2,"stabilize":true,"max":max,"keep":gold-2*max}});
            Tactics::checked(&raw, b, &strip, p, &Value::Null).is_some()
        };
        assert!(allowed(&b, &p, 30, 3));
        assert!(!allowed(&b, &p, 29, 3));
        assert!(!allowed(&b, &p, 40, 4));
        p.funds.protect = 80;
        assert!(!allowed(&b, &p, 89, 3));
        assert!(allowed(&b, &p, 90, 3));
        b.bench[0].2 = 2;
        assert!(!allowed(&b, &p, 90, 3));
        b.bench.clear();
        assert!(!allowed(&b, &p, 90, 3));
    }
    #[test]
    fn bank_matches_the_actual_reserve_only_while_unfunded() {
        let mut p = Plan::default();
        p.funds.protect = 70;
        let allowed = |gold, at| {
            let strip = Strip {
                gold: Some(gold),
                ..Strip::default()
            };
            let raw = json!({"pace":{"kind":"bank","at":at}});
            Tactics::checked(&raw, &Board::default(), &strip, &p, &Value::Null).is_some()
        };
        assert!(allowed(69, 70));
        assert!(!allowed(69, 80));
        assert!(!allowed(70, 70));
    }
    #[test]
    fn recheck_both_positions_and_each_receivers_state() {
        let mut b = Board {
            level: Some(8),
            items: vec!["2010".into(), "2028".into(), "2028".into()],
            field: vec![("1554".into(), 1), ("4558".into(), 1)],
            bench: vec![("4569".into(), 2, 1)],
            ..Board::default()
        };
        let raw = json!({"change":{"off":"1554","add":"4569","slot":2},"gear":[
            {"item":"2010","to":"4558","mode":"give"},{"item":"2028","to":"4569","mode":"after"},
            {"item":"2028","to":"1554","mode":"give"}]});
        let checked = |b: &Board| {
            Tactics::checked(&raw, b, &Strip::default(), &Plan::default(), &Value::Null)
        };
        let t = checked(&b).unwrap();
        assert_eq!(t.gear.len(), 2);
        assert_eq!(t.change.unwrap().slot, 2);
        b.items.clear();
        let t = checked(&b).unwrap();
        assert!(t.gear.is_empty() && t.change.is_some());
        b.bench[0].1 = 3;
        assert!(checked(&b).is_none());
        b.bench[0].1 = 2;
        b.field.push(("1554".into(), 1));
        assert!(checked(&b).is_none());
        b.field.pop();
        b.choices = true;
        assert!(checked(&b).is_none());
    }
    #[test]
    fn recheck_current_interest_and_only_the_next_level() {
        let targets = [Target {
            id: "4569".into(),
            price: 4,
            recruit: true,
            ..Target::default()
        }];
        let mut b = Board {
            level: Some(5),
            xp: Some([2, 20]),
            ..Board::default()
        };
        let mut strip = Strip {
            gold: Some(0),
            ..Strip::default()
        };
        let save = Pace::Save { level: 5, at: 10 };
        let distant = Pace::Later {
            level: 9,
            id: "4569".into(),
        };
        let mut upgrade = Pace::Level {
            level: 6,
            remix: false,
            rush: false,
            at: 70,
            now: false,
            fill: String::new(),
            seek: "4569".into(),
            when: 9,
        };
        assert!(save.allowed(&b, &strip, &targets));
        assert!(!distant.allowed(&b, &strip, &targets));
        assert!(!upgrade.allowed(&b, &strip, &targets));
        strip.ids[1] = Some("4569".into());
        assert!(!save.allowed(&b, &strip, &targets));
        strip.ids[1] = None;
        for gold in 0..=55 {
            strip.gold = Some(gold);
            assert_eq!(save.allowed(&b, &strip, &targets), gold < 10);
            let next = Pace::Save {
                level: 5,
                at: gold / 10 * 10 + 10,
            };
            assert_eq!(next.allowed(&b, &strip, &targets), gold < 50);
        }
        assert!(!upgrade.allowed(&b, &strip, &targets));
        if let Pace::Level { when, .. } = &mut upgrade {
            *when = 6;
        }
        assert!(upgrade.allowed(&b, &strip, &targets));
        strip.gold = Some(0);
        assert!(!upgrade.allowed(&b, &strip, &targets));
        b.low = true;
        assert!(!save.allowed(&b, &strip, &targets));
        b.low = false;
        b.xp = Some([14, 20]);
        assert!(!save.allowed(&b, &strip, &targets));
        b.xp = None;
        assert!(!save.allowed(&b, &strip, &targets));
    }
    #[test]
    fn no_stale_or_unaffordable_pace() {
        let targets = [Target {
            id: "4558".into(),
            price: 4,
            recruit: true,
            ..Target::default()
        }];
        let mut strip = Strip {
            gold: Some(62),
            ..Strip::default()
        };
        let mut b = Board {
            level: Some(8),
            xp: Some([24, 48]),
            ..Board::default()
        };
        let roll = Pace::Roll {
            id: "4558".into(),
            max: 4,
            keep: 54,
            star: 2,
            stabilize: false,
        };
        assert!(roll.allowed(&b, &strip, &targets));
        assert!(!roll.allowed(&b, &strip, &[]));
        b.low = true;
        assert!(!roll.allowed(&b, &strip, &targets));
        b.low = false;
        strip.ids[2] = Some("4558".into());
        assert!(!roll.allowed(&b, &strip, &targets));
        strip.ids[2] = None;
        strip.gold = Some(61);
        assert!(!roll.allowed(&b, &strip, &targets));
        let up = Pace::Level {
            level: 9,
            remix: false,
            rush: false,
            at: 74,
            now: false,
            fill: String::new(),
            seek: "4558".into(),
            when: 9,
        };
        assert!(up.allowed(&b, &strip, &targets));
        b.xp = None;
        assert!(!up.allowed(&b, &strip, &targets));
        strip.gold = None;
        assert!(!roll.allowed(&b, &strip, &targets));
    }
}
