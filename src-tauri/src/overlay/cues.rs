//! A sound can accompany one freshly displayed, checked action. No text,
//! repaint, timer or fast shop sample can create an action on its own.
use super::{mission, tactics, State, Value, View};
use crate::{board_mark::BoardMark, sound::Cue};
use std::time::{Duration, Instant};

const GAP: Duration = Duration::from_millis(1800);

#[derive(Debug, PartialEq)]
enum Action {
    Mark(BoardMark),
    Restore(BoardMark),
    Level(u16),
    Roll(String),
    Hold,
}

impl Action {
    fn sound(&self) -> Option<Cue> {
        Some(match self {
            // These are silent pointers. Never play a buy/refresh voice for
            // an augment option or a unit which is already on the bench.
            Self::Mark(BoardMark::Augment { .. } | BoardMark::Bench { .. }) => return None,
            Self::Mark(BoardMark::Shop { .. }) => Cue::Buy,
            Self::Mark(BoardMark::Deploy { .. }) => Cue::Deploy,
            Self::Mark(BoardMark::Equip { .. }) => Cue::Equip,
            Self::Mark(BoardMark::Position { .. }) => Cue::Position,
            Self::Restore(_) => Cue::Restore,
            Self::Level(_) => Cue::Level,
            Self::Roll(_) => Cue::Roll,
            Self::Hold => Cue::Hold,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Announcement {
    Voice(usize),
    Effect(usize),
}

#[derive(Default)]
pub(super) struct Feedback {
    effects: bool,
    speak: bool,
    // Index in this round's seen actions. A repaint of the same checked
    // action must not interrupt a line that is still playing.
    announced: Option<Announcement>,
    primed: Option<u64>,
    pending: Option<Action>,
    round: String,
    seen: Vec<Action>,
    last: Option<(Instant, Cue)>,
}

impl Feedback {
    pub(super) fn configure(&mut self, effects: bool, speak: bool) {
        if (self.effects, self.speak) != (effects, speak) {
            // Turning sound on must never announce the existing panel.
            let _ = self.consume(false, Instant::now());
            if matches!(self.announced, Some(Announcement::Voice(_)) if !speak)
                || matches!(self.announced, Some(Announcement::Effect(_)) if !effects)
            {
                self.stop_action();
            }
            self.effects = effects;
            self.speak = speak;
        }
    }

    pub(super) fn stop_action(&mut self) {
        match self.announced.take() {
            Some(Announcement::Voice(_)) => crate::sound::stop_match_voice(),
            Some(Announcement::Effect(_)) => crate::sound::discard_match_effect(),
            None => {}
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.stop_action();
        self.primed = None;
        self.pending = None;
        // Keep this round's history through Alt+Tab, pauses and fast probes.
    }

    pub(super) fn prime(&mut self, serial: u64, board: &tactics::Board) {
        let round = board.round.as_deref().unwrap_or_default();
        if board.choices || !matches!(round.as_bytes(), [b'1'..=b'9', b'-', b'1'..=b'7']) {
            self.invalidate();
            return;
        }
        if self.primed != Some(serial) || self.round != round {
            self.invalidate();
        }
        if self.round != round {
            self.seen.clear();
            self.round = round.to_owned();
        }
        self.primed = Some(serial);
    }

    fn consume(&mut self, shown: bool, now: Instant) -> Option<Cue> {
        let action = self.pending.take()?;
        let cue = action.sound()?;
        // Suppressed actions expire here. Never queue a reminder for later.
        self.seen.push(action);
        if !shown {
            return None;
        }
        let sound = crate::voice::for_action(cue, self.speak, self.effects)?;
        if let Some((at, previous)) = self.last {
            // A fast roll can hit the target or stop line before the usual
            // quiet period expires. The corrected instruction takes priority.
            let stop_rolling = previous == Cue::Roll && matches!(cue, Cue::Buy | Cue::Hold);
            if !stop_rolling && now.saturating_duration_since(at) < GAP {
                return None;
            }
        }
        self.last = Some((now, cue));
        let index = self.seen.len() - 1;
        self.announced = Some(if matches!(sound, Cue::Recorded(_)) {
            Announcement::Voice(index)
        } else {
            Announcement::Effect(index)
        });
        Some(sound)
    }
}

impl State {
    pub(super) fn prepare_cue(&mut self, raw: &Value, db: &Value) {
        let action = self.checked_action(raw, db);
        if let Some(Announcement::Voice(i) | Announcement::Effect(i)) = self.cues.announced {
            if self.cues.seen.get(i) != action.as_ref() {
                self.cues.stop_action();
            }
        }
        self.cues.pending = action.filter(|a| !self.cues.seen.contains(a));
    }

    fn checked_action(&self, raw: &Value, db: &Value) -> Option<Action> {
        let p = &self.view.plan;
        if self.cues.primed != Some(self.serial)
            || self.view.combat
            || raw["rolling"] == true
            || p.round != self.cues.round
            || p.season == 0
            || db["set"] != p.season
        {
            return None;
        }
        // A rejected tool proposal must not fall through to a different cue.
        let mark = if let Some(mark) = &p.board_mark {
            Some(mark.clone())
        } else if !raw["mark"].is_null() {
            return None;
        } else if let Some(offer) = &p.focus.offer {
            let id = &p.focus.portrait;
            if !offer.buy
                || raw["shopHero"].as_str() != Some(id)
                || !p.targets.iter().any(|t| {
                    t.id == *id
                        && t.recruit
                        && crate::synergy::hero(db, id)
                            .is_some_and(|hero| hero["price"] == t.price && hero["name"] == t.name)
                })
            {
                return None;
            }
            Some(BoardMark::Shop { id: id.clone() })
        } else if !raw["shopHero"].is_null() {
            return None;
        } else if let Some(change) = &p.tactics.change {
            if crate::synergy::name(db, &change.add).is_none()
                || !change.off.is_empty()
                    && (crate::synergy::name(db, &change.off).is_none()
                        || self.board.as_ref().is_none_or(|board| {
                            board.level.map(usize::from) != Some(board.field.len())
                        }))
            {
                return None;
            }
            Some(BoardMark::Deploy {
                id: change.add.clone(),
                off: change.off.clone(),
            })
        } else {
            None
        };
        let action = if let Some(mark) = mark {
            if matches!(mark, BoardMark::Deploy { .. })
                && matches!(p.cue, Some(mission::Cue::Move { back: true, .. }))
            {
                Action::Restore(mark)
            } else {
                Action::Mark(mark)
            }
        } else {
            use tactics::Pace;
            match &p.tactics.pace {
                Some(Pace::Level {
                    level, now: true, ..
                }) => Action::Level(*level),
                Some(Pace::Roll { id, .. }) => Action::Roll(id.clone()),
                // Ordinary saving is not a request to stop an active roll.
                Some(Pace::Done { .. }) => Action::Hold,
                _ => return None,
            }
        };
        Some(action)
    }

    pub(super) fn take_cue(
        &mut self,
        serial: u64,
        view: &View,
        shown: bool,
        now: Instant,
    ) -> Option<Cue> {
        if self.cues.pending.is_none() || self.serial != serial || self.view.plan != view.plan {
            return None;
        }
        let visible = shown && self.can_show(view);
        self.cues.consume(visible, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::{
        mission_checks::{catalog, linked_scene},
        Hub,
    };
    use crate::reader::Frame;
    use serde_json::json;

    fn enabled() -> Hub {
        let hub = Hub::default();
        hub.configure(&json!({"enabled":true,"cueSounds":true}));
        hub
    }

    fn apply(hub: &Hub, frame: &Frame, plan: &mut Value) -> (u64, View) {
        let serial = hub.publish(
            (1, 2),
            (1920, 1080),
            frame.strip.clone(),
            frame.combat,
            30000,
        );
        let serial = hub.prime(serial, frame, None);
        plan["serial"] = json!(serial);
        hub.apply_targets(plan, &catalog());
        (serial, hub.state.lock().unwrap().view.clone())
    }

    // Exercise the post-presentation decision without a desktop or audio device.
    fn presented(hub: &Hub, snapshot: &(u64, View), shown: bool, at: Instant) -> Option<Cue> {
        hub.state
            .lock()
            .unwrap()
            .take_cue(snapshot.0, &snapshot.1, shown, at)
    }

    #[test]
    fn voice_and_effects_share_the_checked_action_and_never_announce_a_repaint() {
        let line = crate::voice::preview(&json!({"type":"previewVoice","cue":"buy"}));
        let now = Instant::now();
        for effects in [false, true] {
            let (f, mut plan) = linked_scene(0);
            let hub = Hub::default();
            hub.configure(&json!({"enabled":true,"speakTips":true,"cueSounds":effects}));
            let first = apply(&hub, &f, &mut plan);
            assert_eq!(
                presented(&hub, &first, true, now),
                line.or(effects.then_some(Cue::Buy))
            );
            assert_eq!(
                matches!(
                    hub.state.lock().unwrap().cues.announced,
                    Some(Announcement::Voice(_))
                ),
                line.is_some()
            );
            hub.configure(&json!({"enabled":true,"speakTips":false,"cueSounds":true}));
            assert!(!matches!(
                hub.state.lock().unwrap().cues.announced,
                Some(Announcement::Voice(_))
            ));
            let next = apply(&hub, &f, &mut plan);
            assert_eq!(presented(&hub, &next, true, now + GAP), None);
        }
        let (f, mut plan) = linked_scene(0);
        let hub = enabled();
        let view = apply(&hub, &f, &mut plan);
        hub.configure(&json!({"enabled":true,"speakTips":true,"cueSounds":true}));
        assert_eq!(presented(&hub, &view, true, now), None);
        let next = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &next, true, now + GAP), None);
    }

    #[test]
    fn only_a_still_valid_and_visible_action_can_keep_its_line() {
        for case in 0..7 {
            let (mut f, mut plan) = linked_scene(0);
            let hub = Hub::default();
            hub.configure(&json!({"enabled":true,"speakTips":true,"cueSounds":true}));
            let snapshot = apply(&hub, &f, &mut plan);
            let now = Instant::now();
            assert!(presented(&hub, &snapshot, true, now).is_some());
            // Exercise the same invalidation paths even in builds without recordings.
            hub.state.lock().unwrap().cues.announced = Some(Announcement::Voice(0));
            let same = apply(&hub, &f, &mut plan);
            assert_eq!(presented(&hub, &same, true, now + GAP), None);
            assert_eq!(
                hub.state.lock().unwrap().cues.announced,
                Some(Announcement::Voice(0))
            );
            match case {
                0 => hub.reset(),
                1 => {
                    hub.configure(&json!({"enabled":false,"speakTips":true}));
                }
                2 => {
                    hub.configure(&json!({"enabled":true,"speakTips":false}));
                }
                3 => {
                    plan["rolling"] = json!(true);
                    hub.apply_targets(&plan, &catalog());
                }
                4 => {
                    f.strip.ids.swap(1, 2);
                    hub.publish((1, 2), (1920, 1080), f.strip.clone(), false, 30000);
                }
                5 => {
                    f.scout = true;
                    hub.prime(snapshot.0, &f, None);
                }
                _ => {
                    let mut s = hub.state.lock().unwrap();
                    let publication = s.publication;
                    assert!(s.lost_surface(snapshot.0, publication, &snapshot.1));
                }
            }
            assert!(
                hub.state.lock().unwrap().cues.announced.is_none(),
                "case {case}"
            );
        }
    }

    #[test]
    fn pending_effect_follows_the_action_through_fast_reads_and_focus_changes() {
        for case in [
            "refresh",
            "background",
            "cancel",
            "mute",
            "disable",
            "pause",
        ] {
            let (mut f, mut raw) = linked_scene(0);
            let hub = enabled();
            let first = apply(&hub, &f, &mut raw);
            let at = Instant::now();
            assert_eq!(presented(&hub, &first, true, at), Some(Cue::Buy));
            let same = apply(&hub, &f, &mut raw);
            assert_eq!(presented(&hub, &same, true, at), None);
            assert_eq!(
                hub.state.lock().unwrap().cues.announced,
                Some(Announcement::Effect(0))
            );
            match case {
                "refresh" => {
                    f.strip.ids.swap(1, 2);
                    hub.publish_probe(
                        hub.focus_epoch(),
                        (1, 2),
                        (1920, 1080).into(),
                        f.strip.clone(),
                        30_000,
                        None,
                    )
                    .unwrap();
                }
                "background" => {
                    let mut state = hub.state.lock().unwrap();
                    let epoch = state.publication;
                    assert!(state.lost_surface(first.0, epoch, &first.1));
                }
                "cancel" => {
                    raw["rolling"] = json!(true);
                    hub.apply_targets(&raw, &catalog());
                }
                "mute" => {
                    hub.configure(&json!({"enabled":true,"cueSounds":false,"speakTips":true}));
                }
                "disable" => {
                    hub.configure(&json!({"enabled":false}));
                }
                _ => hub.reset(),
            }
            assert!(hub.state.lock().unwrap().cues.announced.is_none(), "{case}");
            assert_eq!(presented(&hub, &first, true, at + GAP), None, "{case}");
        }
    }

    #[test]
    fn checked_shop_deploy_restore_position_and_equipment_match_their_marks() {
        for (stage, expected) in [(0, Cue::Buy), (1, Cue::Deploy), (3, Cue::Restore)] {
            let (f, mut plan) = linked_scene(stage);
            for linked in [true, false] {
                if !linked {
                    plan["mark"] = Value::Null;
                }
                let hub = enabled();
                let snapshot = apply(&hub, &f, &mut plan);
                assert_eq!(snapshot.1.plan.board_mark.is_some(), linked);
                assert_eq!(
                    presented(&hub, &snapshot, true, Instant::now()),
                    Some(expected)
                );
            }
        }
        for (kind, expected) in [("position", Cue::Position), ("equip", Cue::Equip)] {
            let (mut f, _) = linked_scene(1);
            f.items.push("2010".into());
            let mut plan = json!({"title":"站位和装备","season":19,"round":"4-3",
                "ai":"先留钱，不刷新","markName":"吉格斯","hud":{"pace":{"kind":"hold"}}});
            plan["mark"] = if kind == "position" {
                json!({"kind":"position","id":"1563","row":1,"col":1})
            } else {
                plan["hud"]["gear"] = json!([{"item":"2010","to":"1563","mode":"give"}]);
                json!({"kind":"equip","id":"1563","item":"2010"})
            };
            let hub = enabled();
            let snapshot = apply(&hub, &f, &mut plan);
            assert_eq!(
                presented(&hub, &snapshot, true, Instant::now()),
                Some(expected)
            );
            plan["mark"]["id"] = json!("9999");
            let rejected = apply(&hub, &f, &mut plan);
            assert!(rejected.1.plan.board_mark.is_none());
            assert_eq!(presented(&hub, &rejected, true, Instant::now() + GAP), None);
        }
    }

    #[test]
    fn mute_missing_surface_stale_capture_and_quick_probes_never_replay() {
        let (mut f, mut plan) = linked_scene(0);
        let hub = Hub::default();
        hub.configure(&json!({"enabled":true}));
        let now = Instant::now();
        let original = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &original, true, now), None);
        hub.configure(&json!({"enabled":true,"cueSounds":true}));
        let same = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &same, true, now), None);

        let hub = enabled();
        let hidden = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &hidden, false, now), None);
        assert_eq!(presented(&hub, &hidden, true, now + GAP), None);
        let hub = enabled();
        let expired = apply(&hub, &f, &mut plan);
        hub.state.lock().unwrap().until = Some(now);
        assert_eq!(presented(&hub, &expired, true, now), None);

        let hub = enabled();
        let first = apply(&hub, &f, &mut plan);
        f.strip.ids.swap(1, 2);
        let next = hub.publish((1, 2), (1920, 1080), f.strip.clone(), false, 30000);
        assert_ne!(first.0, next);
        assert_eq!(presented(&hub, &first, true, now), None);
        plan["serial"] = json!(next);
        hub.apply_targets(&plan, &catalog());
        let quick = (next, hub.state.lock().unwrap().view.clone());
        assert_eq!(presented(&hub, &quick, true, now), None);
        let fresh = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &fresh, true, now), Some(Cue::Buy));
        hub.reset();
        let resumed = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &resumed, true, now + GAP), None);
    }

    #[test]
    fn a_repaint_late_reply_or_roll_cannot_repeat_a_purchase() {
        let hub = enabled();
        let (mut f, mut plan) = linked_scene(0);
        let now = Instant::now();
        let first = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &first, true, now), Some(Cue::Buy));
        assert_eq!(presented(&hub, &first, true, now + GAP), None);
        hub.configure(&json!({"enabled":true,"cueSounds":true,"detailed":true}));
        plan["mark"] = Value::Null;
        plan["heading"] = json!("同一动作切换展示方式");
        f.strip.gold = Some(41);
        let repeated = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &repeated, true, now + GAP), None);
        plan["round"] = json!("4-5");
        f.round = Some("4-5".into());
        let next = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &first, true, now + GAP), None);
        assert_eq!(presented(&hub, &next, true, now + GAP), Some(Cue::Buy));
    }

    #[test]
    fn only_a_current_owned_planning_frame_with_a_verified_buy_is_audible() {
        for case in 0..15 {
            let hub = enabled();
            let (mut f, mut plan) = linked_scene(0);
            match case {
                0 => f.matched = false,
                1 => f.replay = true,
                2 => f.scout = true,
                3 => f.combat = true,
                4 => f.finished = true,
                5 => f.season_mismatch = Some(18),
                6 => f.draft = true,
                7 => f.choices.push("强化".into()),
                8 => f.lineup_page = Some("阵容"),
                9 => f.strip.gold = Some(3),
                10 => plan["rolling"] = json!(true),
                11 => plan["round"] = json!("4-2"),
                12 => plan["targets"][0]["recruit"] = json!(false),
                13 => plan["mark"]["id"] = json!("1559"),
                _ => {
                    plan = json!({"season":19,"round":"4-3","title":"留意","ai":"拿下永恩 · 4 金"})
                }
            }
            let snapshot = apply(&hub, &f, &mut plan);
            assert_eq!(
                presented(&hub, &snapshot, true, Instant::now()),
                None,
                "case {case}"
            );
        }
    }

    #[test]
    fn saving_stays_silent_and_a_hit_can_interrupt_the_roll_cue() {
        let (f, mut plan) = linked_scene(0);
        let now = Instant::now();
        let hub = enabled();
        let mut saving = json!({"season":19,"round":"4-3","title":"先留钱，不刷新",
            "hud":{"pace":{"kind":"hold"}}});
        let view = apply(&hub, &f, &mut saving);
        assert!(matches!(
            view.1.plan.tactics.pace,
            Some(tactics::Pace::Hold)
        ));
        assert_eq!(presented(&hub, &view, true, now), None);
        hub.state.lock().unwrap().cues.last = Some((now, Cue::Roll));
        let card = apply(&hub, &f, &mut plan);
        let hit = now + Duration::from_millis(350);
        assert_eq!(presented(&hub, &card, true, hit), Some(Cue::Buy));
        assert_eq!(presented(&hub, &card, true, hit + GAP), None);
    }

    #[test]
    fn only_immediate_tempo_actions_sound_and_the_cooldown_drops_instead_of_delaying() {
        let mut f = Frame {
            matched: true,
            round: Some("4-3".into()),
            ..Default::default()
        };
        f.economy.level = Some(6);
        f.economy.xp = Some([0, 20]);
        let hub = enabled();
        let now = Instant::now();
        let mut plan = json!({"season":19,"title":"本轮节奏","round":"4-3",
            "targets":[{"id":"4568","name":"永恩","price":4,"recruit":true}],
            "hud":{"pace":{"kind":"level","level":7,"at":70,"now":false,"fill":"","seek":"","when":0}}});
        f.strip.gold = Some(60);
        let later = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &later, true, now), None);
        f.strip.gold = Some(80);
        plan["hud"]["pace"]["now"] = json!(true);
        let level = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &level, true, now), Some(Cue::Level));
        plan["hud"]["pace"] = json!({"kind":"roll","id":"4568","max":2,"keep":76,"star":2});
        let roll = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &roll, true, now), None);
        let refresh = apply(&hub, &f, &mut plan);
        assert_eq!(presented(&hub, &refresh, true, now + GAP), None);
        let other = enabled();
        let roll = apply(&other, &f, &mut plan);
        assert_eq!(presented(&other, &roll, true, now), Some(Cue::Roll));
        plan["hud"]["pace"] = json!({"kind":"done","id":"4568"});
        let stop = apply(&other, &f, &mut plan);
        assert_eq!(presented(&other, &roll, true, now + GAP), None);
        let hit = now + Duration::from_millis(420);
        assert_eq!(presented(&other, &stop, true, hit), Some(Cue::Hold));
        assert_eq!(presented(&other, &stop, true, now + GAP), None);
    }
}
