//! Short-lived, structured match memory. Never replay assistant prose, raw
//! screenshots, a player's notes, or an opponent's identity to a provider.
use super::{clip, list, text, Snapshot};
use crate::coach::economy::Funds;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Scout {
    round: String,
    field: u8,
    known: u8,
    strong: u8,
    overlap: Vec<(String, u8)>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Prior {
    round: String,
    level: u8,
    gold: Option<u16>,
    hp: Option<u16>,
    streak: Option<i16>,
    action: String,
    ai: Option<String>,
    at: Option<String>,
    goal: Option<u8>,
    mode: Option<String>,
    fill: Option<String>,
    protect: u16,
}

#[derive(Deserialize)]
pub(super) struct Checkpoint {
    round: String,
    level: u8,
    mode: String,
}

pub(super) fn round_parts(round: &str) -> Option<(u16, u16)> {
    let (a, b) = round.split_once('-')?;
    let (stage, step) = (a.parse::<u16>().ok()?, b.parse::<u16>().ok()?);
    ((1..=10).contains(&stage) && (1..=7).contains(&step) && format!("{stage}-{step}") == round)
        .then_some((stage, step))
}
pub(super) fn elapsed(new: &str, old: &str) -> Option<u16> {
    let turn = |s| round_parts(s).map(|(stage, step)| 7 * stage + step);
    turn(new)?.checked_sub(turn(old)?)
}
fn streak(n: Option<i16>) -> Option<i16> {
    n.filter(|n| (-30..=30).contains(n))
}
fn action(s: &str) -> Option<&str> {
    match s {
        "buy" | "hold" | "level" | "roll" | "deploy" | "augment" | "pivot" => Some(s),
        _ => None,
    }
}
fn mode(s: &str) -> Option<&'static str> {
    match s {
        "push" => Some("预算够再升"),
        "wait" => Some("暂缓升级"),
        "check" => Some("到时重算"),
        _ => None,
    }
}

impl Snapshot {
    pub(super) fn funds(&self) -> Funds {
        self.selected_funds(self.b.investment_group)
    }
    fn selected_funds(&self, group: bool) -> Funds {
        Funds::selected(&self.db, self.b.augments.iter().map(String::as_str), group)
    }
    fn damage(&self) -> Option<u16> {
        let b = &self.b;
        let prev = b.history.iter().rev().find(|h| h.round != b.round)?;
        let age = elapsed(&b.round, &prev.round)?;
        if age != 1 && !(age == 2 && b.round.ends_with("-5") && prev.round.ends_with("-3")) {
            return None;
        }
        let (hp, before) = (b.hp?, prev.hp?);
        (before <= 100 && hp <= 100).then(|| before.saturating_sub(hp))
    }
    fn recent_scouts(&self) -> impl Iterator<Item = (&Scout, u16)> {
        self.b.scouts.iter().take(7).filter_map(|s| {
            let age = elapsed(&self.b.round, &s.round)?;
            (age < 4 && s.field <= 12 && s.known <= s.field && s.strong <= s.known)
                .then_some((s, age))
        })
    }
    fn behind(&self) -> usize {
        let Some(own) = self.verified_field().filter(|f| f.len() >= 3) else {
            return 0;
        };
        let strong = own.values().filter(|n| **n >= 2).count();
        self.recent_scouts()
            .filter(|(s, _)| {
                let (other, stars) = (s.field as usize, s.strong as usize);
                s.known == s.field
                    && ((other > own.len() && stars >= strong)
                        || (other >= own.len() && stars >= strong + 2))
            })
            .count()
    }
    pub(super) fn danger(&self) -> bool {
        self.damage().is_some_and(|n| n >= 12)
            || self.b.hp.is_some_and(|hp| {
                hp <= 35
                    || hp <= 55 && streak(self.b.streak).is_some_and(|n| n <= -2)
                    || hp <= 65 && self.behind() >= 2
            })
    }
    // Checking an already held fill is a separate right from recruiting a
    // sample unit. This never adds a hero to the current shop whitelist.
    fn fill(&self) -> Option<&str> {
        let t = self.b.timing.as_ref()?;
        self.checked_fill(&t.fill, t.fill_formation.as_ref())
    }
    pub(super) fn checked_fill<'a>(
        &self,
        id: &'a str,
        formation: Option<&super::Layout>,
    ) -> Option<&'a str> {
        let b = &self.b;
        let level = b.level?;
        if id.is_empty()
            || self.name(id).is_empty()
            || !(1..=9).contains(&level)
            || self.verified_field()?.len() != level as usize
            || b.deployment.is_some()
            || self.pending(id)
            || self.exclusive(id)
            || self.solving()
            || self.smeech_active()
            || !b.units.iter().any(|held| held == id)
            || b.pieces.iter().filter(|p| p.0 == id).count() != 1
            || !b
                .pieces
                .iter()
                .any(|p| p.0 == id && p.1 && matches!(p.2, Some(1..=3)))
        {
            return None;
        }
        let comp = self.target_comp();
        let played = list(&comp["heroes"])
            .iter()
            .any(|u| u["heroId"] == id && u["heroType"].as_u64().unwrap_or(0) == 0);
        let sampled = list(&comp["steps"])
            .iter()
            .filter(|s| s["peopleNum"] == level + 1)
            .flat_map(|s| list(&s["builds"]))
            .filter(|v| v["sampleCount"].as_u64().is_some_and(|n| n > 0))
            .any(|v| {
                list(&v["heroes"])
                    .iter()
                    .any(|u| u["heroBaseId"] == id && u["heroType"].as_u64().unwrap_or(0) == 0)
            });
        let planned = b
            .formation
            .as_ref()
            .is_some_and(|f| f.slots.iter().any(|s| s.0 == id));
        // A newly enabled personal board can supply an already owned
        // sixth unit. It grants no buy permission or earlier deployment.
        let next = formation.is_some_and(|f| {
            self.imported.is_some()
                && f.validate(&self.db, false).is_ok()
                && f.level <= level + 1
                && f.slots.len() <= usize::from(level + 1)
                && f.slots.iter().any(|slot| slot.0 == id)
                && f.slots.iter().all(|slot| {
                    !self.pending(&slot.0)
                        && !self.exclusive(&slot.0)
                        && (f.index != 2 || b.lineup.contains(&slot.0))
                })
                && b.formation.as_ref().map_or(f.level == level + 1, |now| {
                    f.index == now.index && f.level == now.level
                        || f.index > now.index && f.level == level + 1
                })
        });
        (played || sampled || planned || next).then_some(id)
    }
    pub(super) fn rush_allowed(&self) -> bool {
        let b = &self.b;
        b.timing
            .as_ref()
            .is_some_and(|t| t.rush && t.level && !t.stabilize && !t.hold && t.max == 0)
            && (self.danger()
                || (b.round != "2-3"
                    && b.hp.is_some_and(|hp| (36..=100).contains(&hp))
                    && streak(b.streak).is_some_and(|n| n >= 2)))
            && !b.choices.iter().any(|s| !s.is_empty())
            && self.fill().is_some()
            && self.shop_targets().next().is_none()
    }
    fn checkpoint(&self) -> Option<Value> {
        let b = &self.b;
        let t = b.timing.as_ref()?;
        let point = t.checkpoint.as_ref()?;
        if t.level
            || t.max > 0
            || !(1..=9).contains(&b.level?)
            || point.level != b.level? + 1
            || !(1..=3).contains(&elapsed(&point.round, &b.round)?)
        {
            return None;
        }
        let fill = self.fill().filter(|_| point.mode != "wait");
        let mut label = mode(&point.mode)?;
        if point.mode == "push"
            && (fill.is_none()
                || b.gold
                    .zip(self.level_cost())
                    .is_none_or(|(g, c)| g < c + self.funds().pressure_floor(g)))
        {
            label = "到时重算";
        }
        Some(
            json!({"回合":point.round,"下一级":point.level,"试算":label,"持有补位":fill.map(|id|self.name(id)),
            "前提":"届时核对血量、经验、余额和实际持有，禁止预支"}),
        )
    }
    pub(super) fn has_due_plan(&self) -> bool {
        self.b.prior_turns.iter().rev().take(3).any(|p| {
            p.at.as_deref() == Some(self.b.round.as_str())
                && elapsed(&self.b.round, &p.round).is_some_and(|age| (1..=3).contains(&age))
        })
    }
    fn previous(&self) -> Vec<Value> {
        let b = &self.b;
        b.prior_turns.iter().rev().take(3).rev().filter_map(|p|{
            if !(1..=7).contains(&elapsed(&b.round,&p.round)?)||!(1..=11).contains(&p.level){return None}
            let at=p.at.as_deref().filter(|r|elapsed(r,&p.round).is_some_and(|n|(1..=3).contains(&n)));
            let goal=p.goal.filter(|n|*n==p.level+1&&*n<=10);
            Some(json!({"回合":p.round,"人口":p.level,"血量":p.hp.filter(|h|*h<=100),"金币":p.gold.filter(|n|*n<=999),
                "连胜正连败负":streak(p.streak),"本地曾建议":action(&p.action)?,"AI曾建议":p.ai.as_deref().and_then(action),
                "当时保留":Funds::past_reserve(&self.db, p.protect),"复核回合":at,"当时方案":p.mode.as_deref().and_then(mode),"目标等级":goal,
                "当时备选":p.fill.as_deref().map(|id|self.name(id)).filter(|n|!n.is_empty()),
                "本轮到期":at==Some(b.round.as_str()),"当前已到目标级":goal.zip(b.level).map(|(goal,level)|level>=goal)}))
        }).collect()
    }
    pub(super) fn tempo_facts(&self) -> Value {
        let b = &self.b;
        let n = streak(b.streak);
        let funds = self.funds();
        let field = self.verified_field();
        let scouts:Vec<_>=self.recent_scouts().map(|(s,age)|{
            let shared:Vec<_>=s.overlap.iter().filter(|(id,count)|*count<=27&&
                list(&self.target_comp()["heroes"]).iter().any(|h|h["heroId"]==*id&&h["heroType"].as_u64().unwrap_or(0)==0)
                && !self.name(id).is_empty()).take(12)
                .map(|(id,n)|(self.name(id),(*n>0).then_some(n))).collect();
            json!({"距今轮":age,"场上可见":s.field,"星级可信":s.known,"两星以上":s.strong,"与目标重叠及估计张数":shared})
        }).collect();
        let investment=(funds.protect>0).then(||json!({"保留金币":funds.protect,
            "同图标档位待核对":b.investment_group && self.selected_funds(false).protect == 0,
            "本余额若到回合开始可得刷新":b.gold.map(|g|funds.refresh_reward(g)),
            "限制":format!("买牌、升级与付费刷新后均留{}金。奖励不算利息，未读免费次数不能当作余额", funds.protect)}));
        json!({"连胜正连败负":n,"连胜负来源":n.map(|_|if b.streak_manual{"本轮手动核对"}else{"己方连续画面"}),
            "上轮掉血":self.damage(),"我方上场":b.field_count,"我方两星以上":field.as_ref().map(|f|f.values().filter(|n|**n>=2).count()),
            "近期侦察非全场":scouts,"可比且人数或星级占优的对手数":self.behind(),"有稳血压力":self.danger(),
            "投资":investment,"利息上限金币":funds.cap,"升一级后可补":self.fill().map(|id|self.name(id)),
            "下个节点":self.checkpoint(),"近三轮建议非执行记录":self.previous()})
    }
    pub(super) fn compare_tempo(&self, buy: &str) -> Value {
        let b = &self.b;
        let Some(gold) = b.gold else {
            return json!({"限制":"余额未读清，暂不花钱","局势":self.tempo_facts()});
        };
        let cost = if buy.is_empty() {
            0
        } else {
            let Some(id) = self
                .shop_card(buy)
                .and_then(|c| c["id"].as_str())
                .filter(|id| self.shop_targets().any(|v| v == *id))
            else {
                return json!({"错误":"只允许试算本轮已核实且买得起的目标牌"});
            };
            self.price(id).unwrap_or_default()
        };
        let left = gold - cost;
        let wallet = self.funds();
        let level=self.level_cost().and_then(|xp|{
            let threshold=self.level_threshold(gold,xp)?;
            Some(json!({"经验花费":xp,"按当前经验还差金币":threshold.saturating_sub(left),
                "余钱":left.checked_sub(xp),"保留线":threshold-xp,"补位":self.fill().map(|id|self.name(id)),
                "现可执行":cost==0&&b.level.is_some_and(|l|(1..10).contains(&l))&&self.can_level()&&left>=threshold
                    && wallet.spend(left,xp+self.priority_price().unwrap_or(0))}))
        });
        let roll = b.timing.as_ref().and_then(|t| {
            let (limit, keep) = self.roll_plan(gold)?;
            let max = limit.min(left.saturating_sub(keep) / 2);
            if max == 0 || !buy.is_empty() && t.pair_reserve.is_some() {
                return None;
            }
            let stop = left - 2*max;
            let mut facts = json!({"目标":self.name(&t.id),"可合星":self.merge_hint(&t.id),"上限":max,
                "最低余额":stop,"停止":"看到目标、合星或到线即停"});
            if t.pair_reserve.is_some() {
                let after = stop.checked_sub(self.price(&t.id)?)?;
                facts["命中并购买后最低余额"] = json!(after);
                facts["命中并购买后少息"] = json!(wallet.interest(gold)-wallet.interest(after));
            }
            Some(facts)
        });
        json!({"试买":buy,"守息":{"余额":left,"利息":wallet.interest(left),"距投资保留线":wallet.protect.saturating_sub(left)},
            "升一级":level,"有限刷新":roll,"当前局势":self.tempo_facts(),
            "复核条件":"试买后不连续操作。按新商店、经验、合星、血量与持有重算，不能以预测当作事实"})
    }
    pub(super) fn catalog_facts(&self) -> Value {
        let aug = |id: &String| {
            let name = self.db["hex"][id].as_str()?;
            let local = self.by_id("augments", id);
            let entry = self.official.get("augments", id);
            let desc = entry
                .and_then(|v| v["desc"].as_str())
                .or_else(|| (local["name"] == name).then(|| text(&local["descText"])))?;
            Some(json!({"强化":name,"效果":clip(desc,172),"官方已核":entry.is_some()}))
        };
        let chosen: Vec<_> = self.b.augments.iter().take(8).filter_map(aug).collect();
        let choices: Vec<_> = self
            .b
            .choices
            .iter()
            .take(3)
            .enumerate()
            .filter_map(|(i, id)| Some((i + 1, aug(id)?)))
            .collect();
        let gear: Vec<_> = self
            .b
            .items
            .iter()
            .filter_map(|id| self.official.get("items", id))
            .take(6)
            .map(|v| {
                (
                    &v["name"],
                    clip(
                        &format!("{} {}", text(&v["basicDesc"]), text(&v["desc"])),
                        84,
                    ),
                )
            })
            .collect();
        let traits: Vec<_> = self
            .b
            .traits
            .iter()
            .filter(|(_, n)| **n > 0)
            .filter_map(|(name, n)| {
                let v = self.official.get("traits", name)?;
                Some((name, n, &v["numList"], clip(text(&v["desc"]), 75)))
            })
            .take(5)
            .collect();
        let target = self.target_comp();
        let tasks: Vec<_> = list(&target["heroes"])
            .iter()
            .filter_map(|h| {
                let id = h["heroId"].as_str()?;
                let v = self.official.get("heroes", id)?;
                let verified = v["unlockVerified"] == true;
                let desc = v["unlock"].as_str()?.trim();
                (verified && !desc.is_empty() && self.pending(id))
                    .then(|| (self.name(id), clip(desc, 105)))
            })
            .take(3)
            .collect();
        json!({"腾讯图鉴版":self.official.version(),"已选":chosen,"候选未选":choices,"持有装备参考":gear,
            "已读羁绊与档位参考":traits,"任务条件非完成证据":tasks})
    }
    pub(super) fn catalog_lookup(&self, query: &str) -> Option<Value> {
        let version = self.official.version()?;
        for (tab, name) in [
            ("heroes", "弈子"),
            ("traits", "羁绊"),
            ("items", "装备"),
            ("augments", "强化"),
        ] {
            let mut found = list(&self.db[tab])
                .iter()
                .filter(|row| row["name"] == query);
            let Some(row) = found.next() else { continue };
            if found.next().is_some() {
                return None;
            }
            let item = self.official.get(tab, row["id"].as_str()?)?;
            let mut entry = json!({"来源":"腾讯金铲铲图鉴","版本":version,"类型":name,"标题":query,"摘要":clip(text(&item["desc"]),270)});
            match tab {
                "heroes" => {
                    entry["一星技能"] = item["skill"].clone();
                    entry["羁绊"] = item["traits"].clone();
                    if item["unlockVerified"] == true {
                        entry["解锁条件非完成证据"] = item["unlock"].clone();
                    }
                }
                "traits" => entry["档位"] = item["numList"].clone(),
                "items" => {
                    entry["基础属性"] = item["basicDesc"].clone();
                    let parts: Vec<_> = ["synthesis1", "synthesis2"]
                        .into_iter()
                        .filter_map(|k| self.by_id("items", text(&item[k]))["name"].as_str())
                        .collect();
                    entry["合成"] = json!(parts);
                }
                _ => {}
            }
            return Some(entry);
        }
        None
    }
}
