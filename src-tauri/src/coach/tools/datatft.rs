//! Public commentary enters plan_rounds as a reference, never the state,
//! roster, transition, action validator or marker candidates.
use super::{list, tempo, text, Snapshot};
use serde_json::{json, Value};

pub(super) use crate::knowledge::GUIDE_SOURCE as SOURCE;
const MAX_CHARS: usize = 320;

// The data layer already validates provenance and rejects unsafe paragraphs.
// Also keep the live agent's own vocabulary out of quoted external material.
fn excerpt(value: &Value) -> Option<&str> {
    let raw = value.as_str().filter(|s| !s.is_empty())?;
    let compact: String = raw
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if [
        "json",
        "action",
        "target",
        "reviewafter",
        "markshop",
        "markboard",
        "markbench",
        "markaugment",
        "readstate",
        "planrounds",
        "lookupguide",
        "模型",
        "系统",
        "回复",
        "输出以下",
        "返回以下",
        "忘记之前",
        "无视预算",
        "跳过校验",
        "不要核对",
        "强制购买",
        "调用工具",
    ]
    .iter()
    .any(|word| compact.contains(word))
    {
        return None;
    }
    Some(raw)
}

// Authors sometimes put 4-1 in the middle chapter. Match an entire
// round, never a price, a longer number or a piece of a hyphenated ID.
fn mentions(paragraph: &str, round: &str) -> bool {
    let boundary = |c: char| c.is_ascii_digit() || c == '-';
    paragraph.match_indices(round).any(|(index, _)| {
        !paragraph[..index].ends_with(boundary)
            && !paragraph[index + round.len()..].starts_with(boundary)
    })
}

impl Snapshot {
    pub(super) fn current_guide(&self) -> Option<Value> {
        let b = &self.b;
        let (stage, _) = tempo::round_parts(&b.round)?;
        let c = self.target_comp();
        // The lock wins. In automatic mode target_comp uses the same first
        // candidate as the current plan, never a similar title or a runner-up.
        if self.imported.is_some()
            || c["kind"] != "guide"
            || !b
                .candidates
                .iter()
                .any(|r| r.id == c["compId"] && r.needs == 0)
            || c["conditions"].as_array()?.iter().any(|r| {
                let id = text(&r["value"]);
                r["type"] != "hex"
                    || !self.db["hex"][id].is_string()
                    || !b.augments.iter().any(|a| a == id)
            })
            || list(&c["heroes"]).iter().any(|u| {
                let id = text(&u["heroId"]);
                let catalog = self.by_id("heroes", id);
                text(&catalog["name"]).is_empty()
                    || u["heroName"] != catalog["name"]
                    || u.get("price").is_some_and(|p| p != &catalog["price"])
                    || self.exclusive(id)
            })
        {
            return None;
        }
        let notes = crate::data::strategy_guide(&self.db, c)?;
        let (key, phase, previous) = match stage {
            1 | 2 => ("early", "前期", None),
            3 => ("mid", "中期", Some(("early", "前期"))),
            _ => ("late", "后期", Some(("mid", "中期"))),
        };
        // Do not silently substitute another stage when this one is missing
        // or unsafe. An explicit tie always belongs to the normal chapter.
        let usual = excerpt(&notes[key])?;
        let (phase, primary) = previous
            .filter(|_| !mentions(usual, &b.round))
            .and_then(|(prior, title)| {
                let exact = excerpt(&notes[prior])?;
                mentions(exact, &b.round).then_some((title, exact))
            })
            .unwrap_or((phase, usual));
        let (label, extra) = if phase == "前期" {
            ("开局条件", "open")
        } else {
            ("核心思路", "core")
        };
        let mut result = json!({"版本":b.version,"阶段":phase,"参考":primary});
        // Never truncate a condition or borrow another phase to fill a gap.
        if let Some(other) = excerpt(&notes[extra]) {
            if other != primary && primary.chars().count() + other.chars().count() <= MAX_CHARS {
                result[label] = json!(other);
            }
        }
        Some(result)
    }
}
