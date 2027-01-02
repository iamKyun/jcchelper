//! A static WGC pool is not an observed menu. Bridge only a short gap
//! between a real, still-unranked result and its next fresh observation.
use super::{Duration, Frame, Instant, Schedule};

const RECENT_BOARD: Duration = Duration::from_secs(40);
const MAX_GAP: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct Window {
    board: Option<Instant>,
    pending: Option<Pending>,
}

struct Pending {
    id: u64,
    start: Instant,
    misses: u8,
}

impl Window {
    pub(super) fn observe(&mut self, frame: &Frame, pending_id: Option<u64>, now: Instant) {
        if frame.replay
            || frame.scout
            || frame.draft
            || frame.lineup_page.is_some()
            || frame.season_mismatch.is_some()
        {
            *self = Self::default();
            return;
        }
        if !frame.finished {
            self.pending = None;
            if frame.matched {
                self.board = Some(now);
            }
            return;
        }
        // Consume the own board once. Even a second unranked result cannot
        // open a new window without another own board in this live session.
        let board = self.board.take();
        let Some(id) = pending_id
            .filter(|&id| id != 0 && Some(id) == frame.settlement_id && frame.place.is_none())
        else {
            self.pending = None;
            return;
        };
        if self.pending.as_ref().is_some_and(|p| p.id == id) {
            return;
        }
        self.pending = board
            .and_then(|at| now.checked_duration_since(at))
            .filter(|&age| age <= RECENT_BOARD)
            .map(|_| Pending {
                id,
                start: now,
                misses: 0,
            });
    }
}

impl Schedule {
    pub(super) fn missing_result_frame(
        &mut self,
        pending_id: Option<u64>,
        game: (isize, u32),
        focus: u64,
        same_foreground: bool,
        now: Instant,
    ) -> bool {
        let Some(p) = self.settlement.pending.as_mut() else {
            return false;
        };
        if !same_foreground
            || self.away
            || self.focus_epoch != focus
            || self.game != Some(game)
            || pending_id != Some(p.id)
            || p.misses >= 2
            || now
                .checked_duration_since(p.start)
                .is_none_or(|age| age > MAX_GAP)
        {
            self.settlement.pending = None;
            return false;
        }
        p.misses += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: (isize, u32) = (14, 88);
    const FOCUS: u64 = 4;
    const ID: Option<u64> = Some(52);

    fn board() -> Frame {
        Frame {
            matched: true,
            round: Some("6-2".into()),
            ..Default::default()
        }
    }

    fn result() -> Frame {
        Frame {
            finished: true,
            settlement_id: ID,
            ..Default::default()
        }
    }

    fn waiting(now: Instant) -> Schedule {
        let mut pace = Schedule {
            game: Some(GAME),
            focus_epoch: FOCUS,
            area: (1920, 1080).into(),
            ..Default::default()
        };
        pace.settlement.observe(&board(), None, now);
        // A brief menu animation *before* a result is allowed.
        pace.settlement.observe(&Frame::default(), None, now);
        pace.settlement.observe(&result(), ID, now);
        pace
    }

    fn idle(pace: &mut Schedule, at: Instant) -> bool {
        pace.missing_result_frame(ID, GAME, FOCUS, true, at)
    }

    #[test]
    fn idle_after_result_preserves_only_the_pending_id_until_a_fresh_rank() {
        let now = Instant::now();
        let mut pace = waiting(now);
        assert_eq!(pace.result_delay(&result(), 2000), 240);
        assert!(idle(&mut pace, now + Duration::from_millis(1700)));
        assert!(!pace.ready && pace.needs_board(now));
        assert_eq!(pace.result_delay(&result(), 2000), 420);
        let rank = Frame {
            place: Some(1),
            ..result()
        };
        pace.settlement
            .observe(&rank, None, now + Duration::from_secs(2));
        assert!(!idle(&mut pace, now + Duration::from_secs(3)));
        pace.settlement
            .observe(&result(), ID, now + Duration::from_secs(4));
        assert!(!idle(&mut pace, now + Duration::from_secs(5)));
    }

    #[test]
    fn unchanged_result_cannot_renew_timeout_or_idle_budget() {
        let now = Instant::now();
        let mut pace = waiting(now);
        for i in [2, 4] {
            let t = now + Duration::from_secs(i);
            assert!(idle(&mut pace, t));
            pace.settlement.observe(&result(), ID, t);
        }
        assert!(!idle(&mut pace, now + Duration::from_secs(5)));
        let mut expired = waiting(now);
        expired
            .settlement
            .observe(&result(), ID, now + Duration::from_secs(5));
        assert!(!idle(
            &mut expired,
            now + MAX_GAP + Duration::from_millis(1)
        ));
        let mut old = waiting(now);
        old.settlement.observe(&board(), None, now);
        old.settlement
            .observe(&result(), ID, now + RECENT_BOARD + MAX_GAP);
        assert!(!idle(&mut old, now + RECENT_BOARD + MAX_GAP));
    }

    #[test]
    fn only_a_recent_own_board_and_the_same_foreground_result_can_bridge_idle() {
        let now = Instant::now();
        for reason in 0..15 {
            let mut pace = waiting(now);
            match reason {
                0 => assert!(!pace.missing_result_frame(ID, GAME, FOCUS, false, now)),
                1 => assert!(!pace.missing_result_frame(ID, (14, 89), FOCUS, true, now)),
                2 => assert!(!pace.missing_result_frame(ID, GAME, FOCUS + 1, true, now)),
                3 => assert!(!pace.missing_result_frame(Some(53), GAME, FOCUS, true, now)),
                4 => assert!(!pace.missing_result_frame(None, GAME, FOCUS, true, now)),
                5 => pace.reset_layout(),
                6 => {
                    pace.suspend(FOCUS + 1);
                }
                7 => pace.settlement.observe(&Frame::default(), None, now),
                8 => pace.settlement.observe(
                    &Frame {
                        replay: true,
                        ..result()
                    },
                    ID,
                    now,
                ),
                9 => pace.settlement.observe(
                    &Frame {
                        scout: true,
                        ..result()
                    },
                    ID,
                    now,
                ),
                10 => pace.settlement.observe(
                    &Frame {
                        draft: true,
                        ..result()
                    },
                    ID,
                    now,
                ),
                11 => pace.settlement.observe(
                    &Frame {
                        lineup_page: Some("read"),
                        ..result()
                    },
                    ID,
                    now,
                ),
                12 => pace.settlement.observe(
                    &Frame {
                        season_mismatch: Some(18),
                        ..result()
                    },
                    ID,
                    now,
                ),
                13 => pace.settlement.observe(
                    &Frame {
                        settlement_id: Some(53),
                        ..result()
                    },
                    Some(53),
                    now,
                ),
                _ => pace.settlement.observe(&result(), None, now),
            }
            assert!(!idle(&mut pace, now), "reason {reason}");
            pace.settlement.observe(&result(), ID, now);
            assert!(!idle(&mut pace, now), "rearm {reason}");
        }
        // New match / no earlier observation / ordinary round victory.
        let mut pace = waiting(now);
        pace.settlement.observe(
            &Frame {
                round: Some("1-2".into()),
                ..board()
            },
            None,
            now,
        );
        assert!(!idle(&mut pace, now));
        pace.settlement = Window::default();
        pace.settlement.observe(&result(), ID, now);
        assert!(!idle(&mut pace, now));
    }
}
