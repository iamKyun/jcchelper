//! Local fast-shop measurements. The clock starts just before a probe and
//! ends at the native layer update, not at a monitor refresh or player action.
use super::{marked_slots, marks, Hub, State, Strip, View, Viewport};
use crate::diagnostics::Log;
use std::time::Instant;

pub(super) struct Pending {
    serial: u64,
    started: Instant,
    mask: u8,
}

fn mask(v: &View) -> Option<u8> {
    let p = &v.plan;
    if v.combat
        || p.pending_shop
        || p.suppress_markers
        || p.targets.is_empty()
        || (p.heading.is_empty() && p.title.is_empty())
    {
        return None;
    }
    Some(marked_slots(v).fold(0, |bits, (i, _)| bits | (1 << i)))
}

fn arrivals(before: &Strip, after: &Strip) -> u8 {
    before
        .ids
        .iter()
        .zip(&after.ids)
        .enumerate()
        .fold(0, |bits, (i, (a, b))| {
            if a != b && b.is_some() {
                bits | (1 << i)
            } else {
                bits
            }
        })
}

impl Pending {
    fn receipt(&self, paint: Option<Instant>) -> Option<serde_json::Value> {
        let ms = match paint {
            Some(timestamp) => Some(timestamp.checked_duration_since(self.started)?.as_millis()),
            None => None,
        };
        Some(serde_json::json!({"mask":self.mask, "reused":ms.is_none(), "paintMs":ms}))
    }
}

impl Hub {
    // Publish the observation before waking the painter. Otherwise a fast
    // layer update can reach the logger while its serial is still one behind.
    // The returned flag requests one early board read on entering a hold.
    pub fn publish_probe(
        &self,
        focus: u64,
        game: (isize, u32),
        viewport: Viewport,
        strip: Strip,
        ttl: u64,
        timing: Option<(&Log, Instant, Option<Instant>)>,
    ) -> Option<bool> {
        let mut s = self.state.lock().unwrap();
        if s.focus_epoch != focus {
            return None;
        }
        let held = s.view.plan.pending_shop;
        let timing = timing
            .filter(|(log, ..)| log.enabled())
            .map(|(log, started, submitted)| {
                (log, started, submitted, arrivals(&s.view.strip, &strip))
            });
        let previous = s.serial;
        Self::publish_locked(&mut s, game, viewport, strip, false, ttl);
        if previous != s.serial {
            s.shop_timing = None;
        }
        if let Some((log, started, submitted, slots)) = timing {
            // Count a newly read target slot once. Gold-only changes or an
            // unrelated missing label cannot create another observation of it.
            let expected = if s.enabled && s.fast {
                mask(&s.view).map(|bits| bits & slots)
            } else {
                None
            };
            // The fast read ends at publish. Attribute the preceding OCR
            // queue + polling delay separately, never twice or to a new shop.
            let supplement_ms = submitted
                .and_then(|t| started.checked_duration_since(t))
                .map(|d| d.as_millis());
            if log.shop(
                &s.view.strip,
                s.serial,
                started.elapsed().as_millis(),
                expected,
                supplement_ms,
            ) {
                if let Some(mask) = expected.filter(|m| *m != 0) {
                    s.shop_timing = Some(Pending {
                        serial: s.serial,
                        started,
                        mask,
                    });
                }
            }
        }
        self.signal();
        Some(!held && s.view.plan.pending_shop)
    }
}

impl State {
    pub(super) fn shop_receipt(
        &mut self,
        serial: u64,
        v: &View,
        paint: Option<Instant>,
        now: Instant,
    ) -> Option<serde_json::Value> {
        // A newer probe can be waiting while the previous one finishes.
        // Do not clear its ticket, or compare unrelated caption contents.
        if self.serial != serial {
            return None;
        }
        let p = self.shop_timing.as_ref()?;
        if p.serial != serial
            || !self.enabled
            || !self.fast
            || self.until.is_none_or(|t| t <= now)
            || mask(&self.view).is_none_or(|m| m & p.mask != p.mask)
        {
            self.shop_timing = None;
            return None;
        }
        if !self.view.same_surface(v)
            || self.view.strip != v.strip
            || mask(v).is_none_or(|m| m & p.mask != p.mask)
            || marks(&self.view) != marks(v)
            || paint.is_some_and(|at| at > now)
        {
            return None;
        }
        // Same pixels can legitimately survive a change of store. Such a
        // receipt confirms reuse, never a zero-millisecond first paint.
        self.shop_timing.take()?.receipt(paint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn observing(start: Instant) -> State {
        let mut s = State {
            enabled: true,
            fast: true,
            serial: 2,
            until: Some(start + Duration::from_secs(1)),
            shop_timing: Some(Pending {
                serial: 2,
                started: start,
                mask: 4,
            }),
            ..Default::default()
        };
        s.view.plan.heading = "找对子".into();
        s.view.plan.targets.push(super::super::Target {
            id: "4569".into(),
            ..Default::default()
        });
        s.view.strip.ids[2] = Some("4569".into());
        s
    }

    #[test]
    fn shop_first_paint_survives_unrelated_caption_or_board_changes_once() {
        let start = Instant::now();
        let paint = start + Duration::from_millis(23);
        let mut state = observing(start);
        let drawn = state.view.clone();
        state.view.plan.step = "核对装备".into();
        state.view.plan.brief.insight = "如果同行转阵，再多搜一轮".into();
        state.view.plan.hints.push(super::super::Hint {
            label: "留".into(),
            ..Default::default()
        });
        assert_ne!(state.view.plan, drawn.plan);
        assert_eq!(
            state.shop_receipt(2, &drawn, Some(paint), paint),
            Some(serde_json::json!({"mask":4,"paintMs":23,"reused":false})),
        );
        assert!(state.shop_receipt(2, &drawn, None, paint).is_none());
    }

    #[test]
    fn stale_paints_never_clear_another_serial_or_prove_a_different_badge() {
        let start = Instant::now();
        let now = start + Duration::from_millis(20);
        for change in 0..6 {
            let mut state = observing(start);
            let mut drawn = state.view.clone();
            let mut serial = 2;
            match change {
                0 => serial = 1,
                1 => drawn.plan.targets[0].priority = true,
                2 => drawn.strip.ids[2] = Some("4500".into()),
                3 => drawn.width = 1280,
                4 => drawn.plan.pending_shop = true,
                _ => drawn.strip.gold = Some(0),
            }
            assert!(state.shop_receipt(serial, &drawn, Some(now), now).is_none());
            let current = state.view.clone();
            assert!(state.shop_receipt(2, &current, Some(now), now).is_some());
        }
    }

    #[test]
    fn expired_or_withdrawn_display_cannot_become_a_reuse_after_resume() {
        let start = Instant::now();
        let now = start + Duration::from_millis(40);
        for change in 0..6 {
            let mut state = observing(start);
            let drawn = state.view.clone();
            match change {
                0 => state.until = Some(now),
                1 => state.enabled = false,
                2 => state.fast = false,
                3 => state.view.plan.targets.clear(),
                4 => state.view.plan.suppress_markers = true,
                _ => state.view.combat = true,
            }
            assert!(state.shop_receipt(2, &drawn, Some(now), now).is_none());
            assert!(state.shop_timing.is_none());
        }
    }

    #[test]
    fn arrival_mask_excludes_gold_and_badges_which_never_left() {
        let mut v = View::default();
        v.plan.heading = "核对".into();
        v.plan.targets.push(super::super::Target {
            id: "4569".into(),
            ..Default::default()
        });
        v.strip.ids[1] = Some("4569".into());
        let before = v.strip.clone();
        v.strip.gold = Some(25);
        assert_eq!(arrivals(&before, &v.strip), 0);
        v.strip.ids[2] = Some("3558".into());
        v.strip.ids[4] = Some("4569".into());
        assert_eq!(mask(&v), Some(0b10010));
        assert_eq!(mask(&v).unwrap() & arrivals(&before, &v.strip), 0b10000);
        v.plan.pending_shop = true;
        assert_eq!(mask(&v), None);
        v.plan.pending_shop = false;
        v.combat = true;
        assert_eq!(mask(&v), None);
    }

    #[test]
    fn reused_badge_is_not_a_zero_cost_paint_or_an_earlier_frame() {
        let started = Instant::now();
        let p = Pending {
            serial: 2,
            started,
            mask: 12,
        };
        assert_eq!(
            p.receipt(Some(started + Duration::from_millis(32)))
                .unwrap(),
            serde_json::json!({"mask":12,"paintMs":32,"reused":false})
        );
        assert_eq!(
            p.receipt(None).unwrap(),
            serde_json::json!({"mask":12,"paintMs":null,"reused":true})
        );
        assert_eq!(p.receipt(Some(started - Duration::from_millis(1))), None);
    }
}
