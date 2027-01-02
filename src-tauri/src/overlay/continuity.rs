//! A short-lived, non-actionable caption bridges missed reads on the same
//! foreground game. It has no authority to renew a plan or a purchase.
use super::*;

const WAIT: Duration = Duration::from_millis(2600);

impl State {
    pub(super) fn confirm_board(&mut self) {
        self.pin_until = self.until.map(|at| at + WAIT);
    }

    pub(super) fn pin_live(&self, now: Instant) -> bool {
        self.enabled && self.pin_until.is_some_and(|end| now < end)
    }

    pub(super) fn same_pin(
        &self,
        game: (isize, u32),
        viewport: Viewport,
        now: Instant,
    ) -> Option<Instant> {
        self.pin_until.filter(|end| {
            self.enabled
                && now < *end
                && self.view.viewport == viewport
                && (self.view.hwnd, self.view.pid) == game
        })
    }

    // Multiple misses or fast strips must never push this deadline out.
    fn miss(&mut self, game: (isize, u32), viewport: Viewport, now: Instant) -> bool {
        let pin = self.same_pin(game, viewport, now);
        self.invalidate();
        self.pin_until = pin.map(|end| end.min(now + WAIT));
        self.pin_until.is_some()
    }

    pub(super) fn caption(&self, now: Instant) -> Option<(View, bool)> {
        if !self.enabled {
            return None;
        }
        let v = &self.view;
        if self.until.is_some_and(|end| now < end)
            && (!v.plan.heading.is_empty() || !v.plan.title.is_empty())
        {
            return Some((v.clone(), true));
        }
        self.waiting(now).map(|view| (view, false))
    }

    fn waiting(&self, now: Instant) -> Option<View> {
        let v = &self.view;
        // Copy layout only. Never pass the previous strip, tactics, field
        // marks, request, voice, or action receipts through the waiting path.
        self.pin_live(now).then(|| View {
            hwnd: v.hwnd,
            pid: v.pid,
            viewport: v.viewport,
            width: v.width,
            height: v.height,
            detailed: v.detailed,
            position: v.position,
            zoom: v.zoom,
            plan: Plan {
                heading: "AI 教练".into(),
                step: "正在核对棋盘".into(),
                suppress_markers: true,
                ..Default::default()
            },
            ..Default::default()
        })
    }

    // OCR can invalidate an action between preparing the pixels and presenting
    // them. Replace it in place, keeping a drag preview on the same client.
    pub(super) fn fallback(
        &self,
        previous: &View,
        preview: Option<glass::Position>,
    ) -> Option<View> {
        if !self.view.same_surface(previous) {
            return None;
        }
        let mut view = self.waiting(Instant::now())?;
        if let Some(position) = preview {
            view.set_position(Some(position));
        }
        Some(view)
    }
}

impl Windows {
    pub(super) fn recover_pin(&mut self, fallback: Option<View>, cursor: Option<POINT>) -> bool {
        let Some(view) = fallback else { return false };
        // A failed update may have partially drawn a different field or shop.
        self.field.hide();
        self.shop.hide();
        self.last = None;
        matches!(self.present(&view, cursor), Ok(true)) && self.anchor.is_some()
    }
}

impl Hub {
    pub(crate) fn reading_gap(&self, focus: u64, game: (isize, u32), area: Viewport) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.focus_epoch != focus {
            return false;
        }
        let pinned = state.miss(game, area, Instant::now());
        self.signal();
        pinned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const GAME: (isize, u32) = (9, 2);
    const SIZE: (usize, usize) = (1920, 1080);

    fn board() -> Hub {
        let hub = Hub::default();
        hub.configure(&serde_json::json!({"enabled":true,"detailed":true,"windowScale":85}));
        let mut strip = Strip::default();
        strip.ids[1] = Some("4558".into());
        strip.gold = Some(44);
        let serial = hub.publish(GAME, SIZE, strip.clone(), false, 2000);
        let frame = crate::reader::Frame {
            width: SIZE.0,
            height: SIZE.1,
            matched: true,
            strip,
            ..Default::default()
        };
        let key = hub.prime(serial, &frame, None);
        hub.targets(&serde_json::json!({"serial":key,"heading":"锁阵","title":"本局阵容","step":"买凯尔",
            "targets":[{"name":"凯尔","id":"4558","price":4}],"hints":[{"x":240,"y":800,"label":"上场"}]}));
        hub
    }
    fn assert_wait(v: &View) {
        assert_eq!(v.plan.step, "正在核对棋盘");
        assert!(v.plan.hints.is_empty() && v.plan.targets.is_empty() && v.plan.ai.is_empty());
        assert!(marks(v).is_empty() && v.strip == Strip::default() && v.frost.is_none());
        assert!(decision_receipt(v, 0).is_none() && markers::receipt(v, 0).is_none());
        assert!(v.detailed && v.zoom == glass::Zoom::percent(85));
    }
    #[test]
    fn a_late_board_keeps_only_the_pin_and_a_fixed_deadline() {
        let hub = board();
        let mut s = hub.state.lock().unwrap();
        let end = s.until.unwrap();
        let (original, live) = s.caption(end - Duration::from_millis(1)).unwrap();
        assert!(live && !marks(&original).is_empty());
        let (idle, live) = s.caption(end).unwrap();
        assert!(!live && original.same_surface(&idle));
        assert_wait(&idle);
        assert!(s.caption(end + WAIT).is_none());
        assert!(s.miss(GAME, SIZE.into(), end));
        let key = s.serial;
        assert!(s.miss(GAME, SIZE.into(), end + Duration::from_millis(100)));
        assert!(!s.can_show(&original));
        assert_eq!(s.pin_until, Some(end + WAIT));
        drop(s);
        hub.targets(&serde_json::json!({"serial":key,"heading":"过期动作","step":"买凯尔"}));
        let s = hub.state.lock().unwrap();
        assert_wait(&s.caption(end).unwrap().0);
        assert!(s.caption(end + WAIT).is_none());
    }
    #[test]
    fn a_pin_requires_a_confirmed_board_and_same_surface() {
        let empty = Hub::default();
        empty.configure(&serde_json::json!({"enabled":true}));
        empty.publish(GAME, SIZE, Strip::default(), false, 1000);
        assert!(!empty.reading_gap(0, GAME, SIZE.into()));
        for (game, dimensions) in [((9, 3), SIZE), ((8, 2), SIZE), (GAME, (1600, 900))] {
            let hub = board();
            assert!(!hub.reading_gap(hub.focus_epoch(), game, dimensions.into()));
            assert!(hub.state.lock().unwrap().caption(Instant::now()).is_none());
        }
        let hub = board();
        assert!(hub.reading_gap(hub.focus_epoch(), GAME, SIZE.into()));
        let (serial, publication, idle) = {
            let s = hub.state.lock().unwrap();
            (
                s.serial,
                s.publication,
                s.caption(Instant::now()).unwrap().0,
            )
        };
        assert_wait(&idle);
        assert!(hub
            .state
            .lock()
            .unwrap()
            .lost_surface(serial, publication, &idle));
        assert!(!hub.reading_gap(0, GAME, SIZE.into()));
        assert!(hub.state.lock().unwrap().caption(Instant::now()).is_none());
        let hub = board();
        assert!(hub.reading_gap(hub.focus_epoch(), GAME, SIZE.into()));
        hub.configure(&serde_json::json!({"enabled":false}));
        assert!(hub.state.lock().unwrap().caption(Instant::now()).is_none());
    }
    #[test]
    fn gap_cannot_replay_a_purchase_when_the_shop_returns() {
        let hub = board();
        let original = hub.state.lock().unwrap().serial;
        assert!(hub.reading_gap(hub.focus_epoch(), GAME, SIZE.into()));
        let serial = hub.publish(GAME, SIZE, Strip::default(), false, 1000);
        hub.targets(&serde_json::json!({"serial":original,"title":"旧阵容","step":"买凯尔"}));
        assert_wait(&hub.state.lock().unwrap().caption(Instant::now()).unwrap().0);
        let frame = crate::reader::Frame {
            width: SIZE.0,
            height: SIZE.1,
            matched: true,
            round: Some("3-1".into()),
            ..Default::default()
        };
        hub.prime(serial, &frame, None);
        let s = hub.state.lock().unwrap();
        let (v, live) = s.caption(Instant::now()).unwrap();
        assert!(
            live && v.plan.heading == "3-1" && v.plan.targets.is_empty() && v.plan.ai.is_empty()
        );
    }
    #[test]
    fn unchanged_live_marks_recover_independently_after_external_hide() -> anyhow::Result<()> {
        let hub = board();
        let mut hud = Windows::default();
        let origin = POINT {
            x: -30110,
            y: -28730,
        };
        let mut live = hub.state.lock().unwrap().view.clone();
        live.plan.hints = vec![Hint {
            x: 240,
            y: 620,
            label: "上场".into(),
            ..Default::default()
        }];
        let render = |hud: &mut Windows, v: &View| hud.at(v, origin, SIZE.0 as i32, SIZE.1 as i32);
        render(&mut hud, &live)?;
        assert!(hud.shop.visible() && hud.field.visible() && hud.top.visible());
        let windows = (hud.shop.hwnd, hud.field.hwnd, hud.top.hwnd);
        let button = hud.button.handle_for_test();
        render(&mut hud, &live)?;
        assert!(hud.shop_paint.is_none());
        hud.shop.hide();
        render(&mut hud, &live)?;
        assert!(hud.shop.visible() && hud.shop_paint.is_some() && hud.field.visible());
        hud.field.hide();
        render(&mut hud, &live)?;
        assert!(hud.field.visible() && hud.shop.visible() && hud.shop_paint.is_none());
        assert_eq!(windows, (hud.shop.hwnd, hud.field.hwnd, hud.top.hwnd));
        assert_eq!(button, hud.button.handle_for_test());

        // An old window handle must not restore a cleared hint or badge.
        hud.shop.hide();
        hud.field.hide();
        live.plan.pending_shop = true;
        live.plan.hints.clear();
        for _ in 0..2 {
            render(&mut hud, &live)?;
            assert!(!hud.shop.visible() && !hud.field.visible() && hud.shop_paint.is_none());
        }
        hud.hide();
        Ok(())
    }
    #[test]
    fn late_reads_and_external_hide_keep_the_handle_and_anchor_stable() -> anyhow::Result<()> {
        let hub = board();
        let mut hud = Windows::default();
        let origin = POINT {
            x: -30110,
            y: -28730,
        };
        let live = hub.state.lock().unwrap().view.clone();
        let render = |hud: &mut Windows, v: &View| hud.at(v, origin, SIZE.0 as i32, SIZE.1 as i32);
        render(&mut hud, &live)?;
        let top = hud.top.hwnd;
        let mascot = hud.anchor.unwrap().mascot();
        let button = hud.button.handle_for_test();
        hud.button.handle(&MSG {
            hwnd: button,
            message: WM_LBUTTONDOWN,
            pt: mascot,
            ..Default::default()
        });
        assert!(hud.button.pressed());
        let target = POINT {
            x: mascot.x - 450,
            y: mascot.y + 370,
        };
        let drag = hud
            .button
            .handle(&MSG {
                hwnd: button,
                message: WM_MOUSEMOVE,
                wParam: windows::Win32::Foundation::WPARAM(1),
                pt: target,
                ..Default::default()
            })
            .unwrap();
        let mut moving = live.clone();
        let preview = moving.interact(drag, origin.x, origin.y);
        assert!(hub.reading_gap(hub.focus_epoch(), GAME, SIZE.into()));
        let idle = hub.state.lock().unwrap().fallback(&live, preview).unwrap();
        assert_wait(&idle);
        for _ in 0..8 {
            render(&mut hud, &idle)?;
            assert_eq!(hud.top.hwnd, top);
            assert!(hud.top.visible() && hud.button.pressed());
            assert_eq!(hud.anchor.unwrap().mascot(), target);
            assert!(!hud.shop.visible() && !hud.field.visible());
        }
        hud.top.hide();
        assert!(!hud.top.visible());
        render(&mut hud, &idle)?;
        assert!(hud.top.visible() && hud.button.pressed());
        assert_eq!(hud.button.handle_for_test(), button);
        assert!(matches!(
            hud.button.handle(&MSG {
                hwnd: button,
                message: WM_LBUTTONUP,
                pt: target,
                ..Default::default()
            }),
            Some(control::Action::Drag { released: true, .. })
        ));
        hub.reset();
        assert!(hub.state.lock().unwrap().fallback(&live, preview).is_none());
        hud.hide();
        assert!(!hud.top.visible() && !unsafe { IsWindowVisible(button).as_bool() });
        Ok(())
    }
}
