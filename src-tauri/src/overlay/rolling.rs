//! A full board authorizes a spend window, never a future refresh or a purchase.
//! A strip can show one offer or tighten the stop. It cannot consume a roll:
//! a new shop and a gold delta are not proof that the player paid to refresh.
use super::{tactics::Pace, Brief, Plan, State, Strip, Target, Value};
use crate::coach::economy::Funds;

// This restriction outlives a partially read shop or a rejected suggestion.
// It cannot authorize purchases, even when fast reading is disabled.
pub(super) struct Limit {
    scope: String,
    round: String,
    id: String,
    keep: u16,
    stopped: bool,
}

impl Limit {
    fn matches(&self, scope: &str, round: &str, id: &str) -> bool {
        self.scope == scope && self.round == round && self.id == id
    }
}

pub(super) struct Window {
    scope: String,
    pub(super) id: String,
    price: u16,
    reserve: u16,
    keep: u16,
    star: u8,
    season: u16,
    funds: Funds,
    stopped: bool,
    pending: Option<Strip>,
}

impl Window {
    pub(super) fn can_pay(&self, target: &Target, after: u16) -> bool {
        self.pending.is_none()
            && if target.id == self.id {
                after >= self.keep.saturating_sub(self.price)
            } else {
                // Another card cannot use the cash reserved for the planned buy.
                target.priority && after >= self.keep
            }
    }

    fn observe(&mut self, before: &Strip, after: &Strip, targets: &[Target]) {
        // A missing card could be a purchase, an obscured label, a newly
        // refreshed store or an immediate merge. Never chain buys from a probe.
        if self.pending.is_none()
            && before.ids.iter().zip(&after.ids).any(|(old, new)| {
                old != new
                    && old
                        .as_ref()
                        .is_some_and(|id| targets.iter().any(|t| t.recruit && t.id == *id))
            })
        {
            self.pending = Some(before.clone());
        }
        if after.gold.is_some_and(|g| g < self.keep.saturating_add(2)) {
            self.stopped = true;
        }
    }

    fn target<'a>(&self, plan: &'a Plan) -> Option<&'a Target> {
        plan.targets
            .iter()
            .find(|t| t.id == self.id && t.price == self.price && t.recruit)
    }

    fn display(&self, plan: &mut Plan, strip: &Strip) {
        let Some(t) = self.target(plan) else { return };
        let name = t.name.clone();
        let line = self.keep;
        let phase = "商店快读".to_owned();
        let find = format!("找{name} · {line} 金停");
        if self.pending.is_some() {
            plan.pending_shop = true;
            plan.banner = format!("停手线 {line} 金");
            plan.step = "先停 D，核对持牌".into();
            plan.brief = Brief {
                phase,
                why: "商店里有牌消失了。等场上和备战席读清，再判断是否还缺这张牌。".into(),
                ..Brief::default()
            };
            return;
        }
        plan.offer_at(None, strip, Some(self));
        if let Some(offer) = &plan.focus.offer {
            let slot = offer.slots.trailing_zeros() + 1;
            if let Some((t, gold)) = plan
                .targets
                .iter()
                .find(|t| t.id == plan.focus.portrait)
                .zip(strip.gold)
                .filter(|_| offer.buy)
            {
                let left = gold - t.price;
                let merge = if self.star != 0 && t.id == self.id {
                    format!("买后再核对是否已合 {} 星。", self.star)
                } else {
                    "买后重新核对持牌和余额。".into()
                };
                plan.banner = format!("停 D · 买后余 {left} 金");
                plan.step = format!("拿第 {slot} 格{}", t.name);
                plan.brief = Brief {
                    phase,
                    why: format!("本店先拿 1 张{}，花 {} 金。{merge}", t.name, t.price),
                    next: format!("{line} 金是停 D 线，已给目标留出 {} 金。", self.reserve),
                    ..Brief::default()
                };
            } else {
                plan.banner = format!("先停 D · 停手线 {line} 金");
                plan.brief = Brief {
                    phase,
                    why: "先看本店来牌，等持牌、金币和购买条件核对后再决定。".into(),
                    ..Brief::default()
                };
            }
            return;
        }
        plan.banner = find;
        plan.step = match strip.gold {
            None => "金币待核对，先停 D".into(),
            Some(g) if self.stopped && g == line => format!("停 D · 保留 {line} 金"),
            Some(g) if self.stopped => format!("停 D · 当前 {g} 金"),
            _ if !strip.fully_read() => "商店待核对，先停 D".into(),
            _ => format!("见牌即停 · 预留 {} 金", self.reserve),
        };
        plan.brief = Brief {
            phase,
            why: if self.reserve > self.price {
                format!(
                    "停 D 线是 {line} 金，买{name}要 {} 金。按主 C 的价格预留 {} 金。",
                    self.price, self.reserve
                )
            } else {
                format!("停 D 线是 {line} 金，包含买{name}的 {} 金。", self.price)
            },
            next: "遇到目标先停手。回到完整棋盘后，再核对持牌和下一步。".into(),
            ..Brief::default()
        };
    }
}

impl State {
    // A watch list can outlive a spend window (e.g. fast reading is off).
    // If the old pair is no longer verifiable, retire its extra shop copies
    // until the new board is planned. This is not a purchase/merge receipt.
    pub(super) fn retire_lost_pairs(&mut self, fresh: &super::tactics::Board) {
        let Some(old) = &self.board else { return };
        if old.field == fresh.field && old.bench == fresh.bench {
            return;
        }
        let plan = &mut self.view.plan;
        let count = plan.targets.len();
        plan.targets
            .retain(|t| old.merge(&t.id).is_none() || fresh.merge(&t.id).is_some());
        if plan.targets.len() != count {
            plan.watch_ids
                .retain(|id| plan.targets.iter().any(|t| t.id == *id));
            // Free-form watch text may still mention the retired card.
            plan.watch.clear();
        }
    }

    pub(super) fn forget_roll(&mut self) {
        if self.roll.take().is_some() {
            self.view.plan.watch.clear();
            self.view.plan.watch_ids.clear();
            self.view.plan.targets.clear();
        }
    }

    pub(super) fn observe_strip(&mut self, strip: &Strip) {
        if let Some(limit) = &mut self.roll_limit {
            limit.stopped |= strip.gold.is_some_and(|g| g < limit.keep.saturating_add(2));
        }
        if let Some(run) = &mut self.roll {
            run.observe(&self.view.strip, strip, &self.view.plan.targets);
        }
    }

    pub(super) fn refresh_offer(&mut self, strip: &Strip) {
        let plan = &mut self.view.plan;
        if let Some(run) = &self.roll {
            run.display(plan, strip);
        } else {
            plan.show_offer(None, strip);
        }
    }

    pub(super) fn reconcile_roll(&mut self, plan: &mut Plan, raw: &Value, db: &Value) {
        let previous = self.roll.take();
        let Some(scope) = raw["rollScope"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 2048)
        else {
            return;
        };
        let Some(board) = self.board.as_ref() else {
            return;
        };
        let strip = &self.view.strip;
        if self.view.combat
            || board.choices
            || plan.season == 0
            || db["set"] != plan.season
            || board.round.as_deref() != Some(&plan.round)
            || !matches!(plan.round.as_bytes(), [b'1'..=b'9', b'-', b'1'..=b'7'])
            || plan.progress.is_some()
            || plan.cue.is_some()
            || raw["rollHold"] == true
        {
            if matches!(plan.tactics.pace, Some(Pace::Roll { .. })) {
                if plan.tactics.change.is_some() {
                    // A real swap takes priority. Its independently checked
                    // deploy and gear must survive withdrawal of the roll.
                    plan.tactics.pace = None;
                } else {
                    plan.clear_actions();
                }
            }
            return;
        }
        let mut previous = previous.filter(|r| {
            r.scope == scope
                && r.season == plan.season
                && r.funds == plan.funds
                && r.target(plan).is_some()
        });
        // A probe that fills in missing lettering isn't a new full-board read.
        // Only a fresh full read may restore an obscured shop. When one of two
        // copies is still present, keep waiting for the actual bench/merge.
        if let Some(r) = previous.as_mut().filter(|_| strip.fully_read()) {
            if let Some(old) = &r.pending {
                let restored =
                    strip.gold.is_some() && old.gold == strip.gold && old.ids == strip.ids;
                let gone = !old.ids.iter().flatten().any(|id| {
                    plan.targets.iter().any(|t| t.recruit && t.id == *id)
                        && strip.ids.iter().flatten().any(|current| current == id)
                });
                if restored || gone {
                    r.pending = None;
                }
            }
        }
        let unresolved = previous.as_ref().is_some_and(|r| r.pending.is_some());
        if raw["rolling"] == true || unresolved {
            if let Some(r) = previous.filter(|_| self.fast) {
                plan.clear_actions();
                r.display(plan, strip);
                self.roll = Some(r);
            }
            return;
        }
        let Some(Pace::Roll { id, keep, star, .. }) = &plan.tactics.pace else {
            // A stable board can stop the run, but cannot move the stop lower.
            if let Some(mut r) = previous.filter(|_| self.fast) {
                if matches!(&plan.tactics.pace,Some(Pace::Done{id}) if id == &r.id)
                    && raw["rollStop"]["id"] == r.id
                    && raw["rollStop"]["keep"] == r.keep
                {
                    r.stopped = true;
                    plan.banner = format!("停手线 {} 金 · 预留 {} 金", r.keep, r.reserve);
                    self.roll = Some(r);
                } else if plan.focus.offer.is_some() && plan.focus.portrait == r.id {
                    // This is a new, checked full-board offer. Retain the window
                    // for withdrawal if either copy disappears before the next read.
                    self.roll = Some(r);
                }
            }
            return;
        };
        let verified = plan.targets.iter().find(|t| {
            t.id == *id
                && t.recruit
                && !t.name.is_empty()
                && (1..=5).contains(&t.price)
                && board.can_buy(id)
                && crate::synergy::hero(db, id)
                    .is_some_and(|hero| hero["price"] == t.price && hero["name"] == t.name)
        });
        let stale = previous
            .as_ref()
            .is_some_and(|r| r.id == *id && (r.keep > *keep || r.stopped))
            || self.roll_limit.as_ref().is_some_and(|r| {
                r.matches(scope, &plan.round, id) && (r.keep > *keep || r.stopped)
            });
        if stale
            || !strip.fully_read()
            || verified.is_none()
            || *star != 0 && board.merge_star(id) != Some(*star)
        {
            plan.clear_actions();
            if let Some(r) = previous {
                r.display(plan, strip);
                self.roll = Some(r);
            } else {
                plan.step = "先停 D，核对商店和持牌".into();
            }
            return;
        }
        let Some(t) = verified else { return };
        // Keep the actual unit price for the offer. A higher carry price
        // reserves cash only, never makes that carry an authorized buy.
        let reserve = plan.pair_reserve.unwrap_or(t.price);
        if plan.tactics.change.is_none() && plan.tactics.gear.is_empty() {
            let count = if *star > 0 { " 1 张" } else { "" };
            plan.banner = format!("找{count}{} · 预留 {reserve} 金", t.name);
        }
        self.roll_limit = Some(Limit {
            scope: scope.into(),
            round: plan.round.clone(),
            id: id.clone(),
            keep: *keep,
            stopped: false,
        });
        if self.fast {
            self.roll = Some(Window {
                scope: scope.into(),
                id: id.clone(),
                price: t.price,
                reserve,
                keep: *keep,
                star: *star,
                season: plan.season,
                funds: plan.funds,
                stopped: false,
                pending: None,
            });
        }
    }
}
