//! Both detectors cross this boundary. Only the local detector may supply bare IDs.
use crate::{
    coach::formation::{Layout, CELLS, NAMES},
    data::{list, valid_id},
    synergy,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type Names<'a> = BTreeMap<&'a str, &'a str>;
type Warnings = BTreeSet<&'static str>;

pub(super) struct Catalog<'a> {
    db: &'a Value,
    heroes: Names<'a>,
    items: Names<'a>,
}

fn names(rows: &Value) -> Names<'_> {
    let mut names = Names::new();
    let mut seen = BTreeSet::new();
    for row in list(rows) {
        let Some(id) = row["id"].as_str().filter(|s| valid_id(s)) else {
            continue;
        };
        if !seen.insert(id) {
            names.remove(id);
            continue;
        }
        if let Some(name) = row["name"].as_str().filter(|s| {
            !s.trim().is_empty()
                && s.chars().count() <= 48
                && !s.chars().any(char::is_control)
                && !s.contains("://")
        }) {
            names.insert(id, name);
        }
    }
    names
}

fn identify(names: &Names, v: &Value, vision: bool) -> Option<String> {
    let key = if vision {
        let [id, name] = v.as_array()?.as_slice() else {
            return None;
        };
        let id = id.as_str()?;
        if *names.get(id)? != name.as_str()? {
            return None;
        }
        id
    } else {
        let id = v.as_str()?;
        names.get(id)?;
        id
    };
    Some(key.to_owned())
}

fn number(v: &Value, bounds: std::ops::RangeInclusive<u8>) -> Option<u8> {
    u8::try_from(v.as_u64()?)
        .ok()
        .filter(|n| bounds.contains(n))
}

impl<'a> Catalog<'a> {
    pub(super) fn new(db: &'a Value) -> Result<Self> {
        let heroes = names(&db["heroes"]);
        ensure!(
            db["set"].as_u64().is_some_and(|s| s > 0)
                && !heroes.is_empty()
                && db["version"].as_str().is_some_and(|s| !s.is_empty()
                    && s.len() <= 48
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))),
            "请先同步当前赛季资料"
        );
        Ok(Self {
            db,
            heroes,
            items: names(&db["items"]),
        })
    }

    pub(super) fn prompt_data(&self) -> Value {
        let mut data = json!({
            "set":self.db["set"],"version":self.db["version"],
            "heroes":self.heroes.iter().collect::<Vec<_>>(),
            "items":self.items.iter().collect::<Vec<_>>()
        });
        // Only same-name forms need this extra evidence. No descriptions,
        // personal text or real-time board fields enter the image request.
        let forms: Vec<_> = list(&self.db["heroes"])
            .iter()
            .filter_map(|h| {
                let id = h["id"].as_str()?;
                if !self.heroes.contains_key(id) || list(&h["formLabels"]).is_empty() {
                    return None;
                }
                let price = number(&h["price"], 1..=15)?;
                let traits: Vec<_> = list(&h["traits"])
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| {
                        !s.is_empty()
                            && s.chars().count() <= 16
                            && s.chars()
                                .all(|c| c.is_alphanumeric() || matches!(c, '/' | '&' | '·' | ' '))
                            && list(&self.db["traits"]).iter().any(|t| t["name"] == **s)
                    })
                    .take(5)
                    .collect();
                (!traits.is_empty()).then(|| json!([id, price, traits]))
            })
            .collect();
        if !forms.is_empty() {
            data["forms"] = json!(forms);
        }
        data
    }

    // At most two words. Reconstruct the title from this particular board's
    // catalogue entries, never copy text from the image or response verbatim.
    fn title(&self, board: &Layout, proposed: &Value) -> String {
        let mut words = BTreeSet::new();
        let safe = |s: &str| {
            !s.is_empty()
                && s.chars().count() <= 12
                && s.chars().all(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '·' | '\u{4e00}'..='\u{9fff}')
                })
        };
        for (id, ..) in &board.slots {
            let Some(card) = synergy::hero(self.db, id) else {
                continue;
            };
            for name in std::iter::once(&card["name"]).chain(list(&card["traits"])) {
                if let Some(name) = name.as_str().filter(|s| safe(s)) {
                    words.insert(name);
                }
            }
        }
        if let Some(raw) = proposed.as_str().filter(|s| s.len() <= 64) {
            let compact = raw.replace([' ', '·'], "");
            for a in &words {
                let Some(rest) = compact.strip_prefix(&a.replace('·', "")) else {
                    continue;
                };
                if rest.is_empty() {
                    return a.to_string();
                }
                if let Some(b) = words.iter().find(|b| *b != a && b.replace('·', "") == rest) {
                    return format!("{a}{b}");
                }
            }
        }
        if let Some(name) = board
            .carry
            .as_ref()
            .and_then(|id| self.heroes.get(id.as_str()))
            .filter(|s| safe(s))
        {
            format!("{} 人{name}", board.level)
        } else {
            format!("{} 人阵容", board.level)
        }
    }

    fn board(
        &self,
        board: &Value,
        index: usize,
        vision: bool,
        warnings: &mut Warnings,
    ) -> Option<Layout> {
        let level = number(&board["level"], 1..=10)?;
        let raw = board["slots"]
            .as_array()
            .filter(|slots| slots.len() <= CELLS)?;
        let mut slots = vec![];
        for v in raw {
            let cell = v
                .as_array()
                .filter(|s| (3..=5).contains(&s.len()))
                .and_then(|_| {
                    Some((
                        identify(&self.heroes, &v[0], vision)?,
                        number(&v[1], 1..=4)?,
                        number(&v[2], 1..=7)?,
                    ))
                });
            let Some((id, row, col)) = cell else {
                warnings.insert("部分弈子或站位无法核对，已跳过对应格。");
                continue;
            };
            let stars = number(&v[3], 0..=3).unwrap_or_else(|| {
                if !v[3].is_null() {
                    warnings.insert("未核实的星级已留空。");
                }
                0
            });
            let mut items = vec![];
            if let Some(ids) = v[4].as_array().filter(|items| items.len() <= 3) {
                for id in ids {
                    if let Some(item) = identify(&self.items, id, vision) {
                        items.push(item);
                    } else {
                        warnings.insert("部分装备未能核对，已跳过。");
                    }
                }
            } else if !v[4].is_null() {
                warnings.insert("部分出装格式或件数异常，已留空。");
            }
            slots.push((id, row, col, stars, items));
        }
        // Do not settle contradictory evidence by keeping whichever entry came first.
        let mut ids = BTreeSet::new();
        let mut cells = BTreeSet::new();
        let mut bad_ids = BTreeSet::new();
        let mut bad_cells = BTreeSet::new();
        for (id, r, c, ..) in &slots {
            if !ids.insert(id.clone()) {
                bad_ids.insert(id.clone());
            }
            if !cells.insert((*r, *c)) {
                bad_cells.insert((*r, *c));
            }
        }
        slots.retain(|(id, r, c, ..)| !bad_ids.contains(id) && !bad_cells.contains(&(*r, *c)));
        if !bad_ids.is_empty() || !bad_cells.is_empty() {
            warnings.insert("有重复弈子或重叠站位，冲突的格子已留空。");
        }
        if slots.is_empty() {
            return None;
        }
        if slots.len() != level as usize {
            warnings.insert("棋盘人数与启用等级不同，请核对缺牌或额外人口。");
        }
        let carry = identify(&self.heroes, &board["carry"], vision)
            .filter(|id| slots.iter().any(|s| &s.0 == id));
        if carry.is_none() && !board["carry"].is_null() {
            warnings.insert("部分主 C 无法在对应棋盘确认，已留空。");
        }
        Some(Layout {
            index,
            level,
            carry,
            slots,
        })
    }

    fn groups(
        &self,
        raw: &Value,
        range: std::ops::RangeInclusive<u8>,
        vision: bool,
        warnings: &mut Warnings,
    ) -> Vec<Value> {
        let mut result = vec![];
        if raw.is_null() {
            return result;
        }
        let warning = "部分分人口名单不完整或重复，已跳过。";
        let Some(rows) = raw.as_array().filter(|v| v.len() <= 10) else {
            warnings.insert(warning);
            return result;
        };
        for row in rows {
            let Some(pop) = number(&row["level"], range.clone()) else {
                warnings.insert(warning);
                continue;
            };
            let ids = list(&row["ids"]);
            if ids.len() != pop as usize || rows.iter().filter(|x| x["level"] == pop).count() != 1 {
                warnings.insert(warning);
                continue;
            }
            let Some(ids) = ids
                .iter()
                .map(|id| identify(&self.heroes, id, vision))
                .collect::<Option<Vec<_>>>()
                .filter(|ids| ids.iter().collect::<BTreeSet<_>>().len() == pop as usize)
            else {
                warnings.insert(warning);
                continue;
            };
            result.push(json!({"level":pop,"ids":ids}));
        }
        result
    }

    pub(super) fn check(&self, candidate: &Value, vision: bool) -> Result<Value> {
        for key in ["set", "version"] {
            ensure!(
                !vision && candidate.get(key).is_none() || candidate[key] == self.db[key],
                "赛季或版本不一致，请核对图片与当前资料"
            );
        }
        let rows = list(&candidate["boards"]);
        ensure!(
            rows.len() <= NAMES.len(),
            "攻略图包含过多棋盘，请裁剪到一套阵容"
        );
        let mut boards = vec![];
        let mut warnings = Warnings::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let index = number(&row["index"], 0..=2).context("图中棋盘的阶段不明确")? as usize;
            ensure!(seen.insert(index), "同一阶段出现多张棋盘，请裁剪到一套阵容");
            if let Some(board) = self.board(row, index, vision, &mut warnings) {
                board.validate(self.db, false)?;
                boards.push(board);
            } else {
                warnings.insert("有阶段缺少可核对的棋盘，已跳过。");
            }
        }
        // A contradictory early stage must not make the verified final
        // board uneditable. Prefer later stages and never invent a level.
        boards.sort_by_key(|board| std::cmp::Reverse(board.index));
        let mut ceiling = 11;
        boards.retain(|board| {
            if board.level >= ceiling {
                warnings.insert("过渡棋盘的启用等级与后续阶段冲突，已跳过该阶段。");
                return false;
            }
            ceiling = board.level;
            true
        });
        boards.reverse();
        let last = boards
            .last()
            .filter(|board| board.index == 2)
            .context("未读到可核对的本季成型棋盘，请选择包含完整棋盘的清晰图片")?;
        let title = self.title(last, &candidate["title"]);
        // The editor's activation level can be below the actual head count.
        // The very same full board must never reappear as a higher-population note.
        let attained = last.level.max(last.slots.len() as u8);
        let extras = self.groups(
            &candidate["extras"],
            attained + 1..=10,
            vision,
            &mut warnings,
        );
        let lower = last.level.min(last.slots.len() as u8);
        let lineups = self.groups(&candidate["lineups"], 1..=lower - 1, vision, &mut warnings);
        let raw_final = rows.iter().find(|row| row["index"] == 2);
        let incomplete = raw_final.is_none_or(|row| list(&row["slots"]).len() != last.slots.len());
        let mut result = json!({"title":title,"boards":boards,"warnings":warnings,"extras":extras,"lineups":lineups});
        if incomplete {
            result["incomplete"] = json!(true);
            // No proposed identity, equipment, or free text for a rejected
            // unit reaches the preview. Highlight only still-empty cells.
            let holes: BTreeSet<_> = raw_final
                .into_iter()
                .flat_map(|row| list(&row["slots"]))
                .filter_map(|v| Some((number(&v[1], 1..=4)?, number(&v[2], 1..=7)?)))
                .filter(|&(r, c)| !last.slots.iter().any(|s| (s.1, s.2) == (r, c)))
                .collect();
            if !holes.is_empty() {
                result["unconfirmed"] = json!(holes);
            }
        }
        Ok(result)
    }
}
