//! Only the mascot is interactive. Its hit area is owned by the caption,
//! has no artwork or taskbar entry and can never activate the game or app.
use super::release_drag::Release;
use super::*;
use windows::Win32::{
    Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_LBUTTON, VK_RBUTTON},
};

pub(super) enum Action {
    Toggle,
    Drag { mascot: POINT, released: bool },
    Reset,
}

struct Press {
    start: POINT,
    mascot: POINT,
    threshold: i32,
    moved: bool,
    last_down: POINT,
    missing_up: Option<Instant>,
    // Only an actual held move, not a queued key state, can renew this
    // deadline. A release outside may predate the temporary listener.
    queued_until: Instant,
    preview: Option<POINT>,
}

const START_GRACE: Duration = Duration::from_millis(360);
const POLL_GRACE: Duration = Duration::from_millis(88);

impl Press {
    fn crossed(&self, pt: POINT) -> bool {
        pt.x.abs_diff(self.start.x).max(pt.y.abs_diff(self.start.y)) >= self.threshold as u32
    }
    fn drag(&self, pt: POINT, released: bool) -> Action {
        Action::Drag {
            mascot: POINT {
                x: self.mascot.x + (pt.x - self.start.x),
                y: self.mascot.y + (pt.y - self.start.y),
            },
            released,
        }
    }
}

// SetWindowRgn takes ownership on success. Keep a separate copy of that
// polygon for queued clicks so hit testing never reads back a changing HWND.
struct HitRegion(HRGN);
impl Drop for HitRegion {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

#[derive(Default)]
pub(super) struct Button {
    hwnd: HWND,
    bounds: Option<(i32, i32, i32, i32)>,
    region: Option<HitRegion>,
    press: Option<Press>,
    // Exists only for a native press on our handle, never on hover or hotkeys.
    release: Option<Release>,
    held_until: Option<Instant>,
    async_seen: bool,
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // Never capture input from the game. The HUD thread follows its own
        // press only, and independently checks that the same client is active.
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP => LRESULT(0),
        // These notifications may be sent synchronously, bypassing PeekMessage.
        // Remember cancellation on this HWND until the input loop observes it.
        WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS => unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
            DefWindowProcW(hwnd, msg, w, l)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

impl Button {
    // Stop at the first completed gesture. If a second press is queued
    // behind the release, it must hit-test against the new placement on
    // the next pass. A move by itself is always a provisional preview.
    pub fn drain(
        &mut self,
        messages: impl Iterator<Item = MSG>,
        mut dispatch: impl FnMut(&mut Self, &MSG),
    ) -> Option<Action> {
        for message in messages {
            let action = self.handle(&message);
            dispatch(self, &message);
            if matches!(
                action,
                Some(Action::Drag { released: true, .. } | Action::Toggle | Action::Reset)
            ) {
                return action;
            }
        }
        None
    }

    pub fn attached(&self, owner: HWND) -> bool {
        owned_window(self.hwnd) && unsafe { GetWindow(self.hwnd, GW_OWNER).ok() == Some(owner) }
    }

    pub fn visible(&self, owner: HWND) -> bool {
        self.attached(owner) && self.in_place()
    }

    fn in_place(&self) -> bool {
        let Some((x, y, w, h)) = self.bounds else {
            return false;
        };
        let mut rect = RECT::default();
        unsafe {
            IsWindowVisible(self.hwnd).as_bool()
                && GetWindowRect(self.hwnd, &mut rect).is_ok()
                && (rect.left, rect.top, rect.right, rect.bottom) == (x, y, x + w, y + h)
        }
    }

    pub fn pressed(&self) -> bool {
        self.press.is_some()
    }
    pub fn cancel(&mut self) {
        self.press = None;
        self.release = None;
        self.held_until = None;
        self.async_seen = false;
    }

    // Only the real message loop arms this listener. Previews and regression
    // tests operate entirely on their own messages without reading input.
    pub fn begin_follow(&mut self) {
        if self.pressed() {
            self.release = Release::listen(self.hwnd);
            self.held_until = Some(Instant::now() + Duration::from_secs(30));
        }
    }

    fn finish_at(&mut self, pt: POINT) -> Option<Action> {
        let p = self.press.as_ref()?;
        if p.preview.is_some() && Instant::now() >= p.queued_until {
            return self.finish_held();
        }
        // A fast flick may begin and end between two paints. Its final motion
        // is the release position, even when no intermediate move was queued.
        if !p.moved && !p.crossed(pt) && !self.hit(pt) {
            self.cancel();
            return None;
        }
        self.motion(pt, true)
    }
    fn check_cancelled(&mut self) {
        if owned_window(self.hwnd) && unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } != 0 {
            unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0) };
            self.cancel();
        }
    }
    fn hit(&self, pt: POINT) -> bool {
        let (Some((x, y, w, h)), Some(region)) = (self.bounds, &self.region) else {
            return false;
        };
        if !(x..x + w).contains(&pt.x) || !(y..y + h).contains(&pt.y) {
            return false;
        }
        // A queued press must still belong to the displayed polygon.
        owned_window(self.hwnd)
            && self.in_place()
            && unsafe { PtInRegion(region.0, pt.x - x, pt.y - y).as_bool() }
    }
    pub fn handle(&mut self, msg: &MSG) -> Option<Action> {
        let (x, y, width, height) = self.bounds?;
        if msg.hwnd != self.hwnd {
            return None;
        }
        if self.pressed() || msg.message == WM_LBUTTONDOWN {
            self.check_cancelled();
        }
        match msg.message {
            WM_LBUTTONDOWN if self.hit(msg.pt) => {
                self.cancel();
                self.press = Some(Press {
                    start: msg.pt,
                    last_down: msg.pt,
                    mascot: POINT {
                        x: x + width / 2,
                        y: y + height / 2,
                    },
                    threshold: (width / 12).max(3),
                    moved: false,
                    missing_up: None,
                    queued_until: Instant::now() + START_GRACE,
                    preview: None,
                });
            }
            WM_MOUSEMOVE if msg.wParam.0 & 1 != 0 => {
                return self.track(msg.pt, true, Instant::now());
            }
            WM_LBUTTONUP => return self.finish_at(msg.pt),
            WM_INPUT if self.release.as_ref().is_some_and(|r| r.released(msg)) => {
                return self.finish_at(msg.pt);
            }
            WM_MOUSEMOVE if self.pressed() => {
                // A move with no button can be the first message back after
                // releasing outside. Do not commit the later cursor position.
                return self.finish_held();
            }
            WM_RBUTTONDOWN if !self.pressed() && self.hit(msg.pt) => return Some(Action::Reset),
            WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS => self.cancel(),
            _ => {}
        }
        None
    }
    // A non-activating window cannot rely on mouse capture outside its bounds.
    // Follow only a press that began on this mascot, while the game is foreground.
    pub fn follow(&mut self, cursor: Option<POINT>) -> Option<Action> {
        self.check_cancelled();
        let press = self.press.as_ref()?;
        let now = Instant::now();
        if self.held_until.is_some_and(|end| now >= end) {
            self.cancel();
            return None;
        }
        let Some(pt) = cursor else {
            // A failed cursor poll must not roll the preview back to its origin.
            return self.track(press.last_down, false, now);
        };
        let (high, queued) = unsafe {
            let primary = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                VK_RBUTTON
            } else {
                VK_LBUTTON
            };
            let high = GetAsyncKeyState(primary.0 as i32) < 0;
            let queued = GetKeyState(VK_LBUTTON.0 as i32) < 0;
            (high, queued)
        };
        self.poll(pt, high, queued, self.release.is_some(), now)
    }

    fn poll(
        &mut self,
        pt: POINT,
        high: bool,
        queued: bool,
        observed: bool,
        now: Instant,
    ) -> Option<Action> {
        let p = self.press.as_ref()?;
        if !self.async_seen && p.preview.is_some() && now >= p.queued_until {
            return self.finish_held();
        }
        self.async_seen |= high;
        // Mouse-up can be missed before the raw listener was attached.
        // A stale queue can provide a short preview, never a saved position.
        if queued
            && !self.async_seen
            && (observed || self.hit(pt))
            && self.held_until.is_some_and(|end| now < end)
        {
            if now >= p.queued_until {
                return self.finish_held();
            }
            let p = self.press.as_mut()?;
            p.preview = Some(pt);
            return (p.moved || p.crossed(pt)).then(|| p.drag(pt, false));
        }
        self.track(pt, high, now)
    }
    fn finish_held(&mut self) -> Option<Action> {
        let p = self.press.as_ref()?;
        if p.moved {
            return self.motion(p.last_down, true);
        }
        self.cancel();
        None
    }
    fn track(&mut self, pt: POINT, down: bool, now: Instant) -> Option<Action> {
        let press = self.press.as_mut()?;
        if down {
            press.missing_up = None;
            press.last_down = pt;
            press.preview = None;
            press.queued_until = now + START_GRACE;
            return self.motion(pt, false);
        }
        // A delayed poll can see the cursor back over the game after release.
        // Freeze at the last *held* point. Only a native up can toggle the HUD.
        let since = *press.missing_up.get_or_insert(now);
        let grace = if self.async_seen {
            POLL_GRACE
        } else {
            Duration::from_millis(40)
        };
        if now.saturating_duration_since(since) >= grace {
            return self.finish_held();
        }
        let end = press.preview.unwrap_or(press.last_down);
        (press.moved || press.crossed(end)).then(|| press.drag(end, false))
    }
    fn motion(&mut self, pt: POINT, released: bool) -> Option<Action> {
        let press = self.press.as_mut()?;
        press.moved |= press.crossed(pt);
        let action = if press.moved {
            Some(press.drag(pt, released))
        } else {
            released.then_some(Action::Toggle)
        };
        if released {
            self.cancel();
        }
        action
    }
    pub fn hide(&mut self) {
        self.cancel();
        if self.bounds.take().is_some() {
            self.region = None;
            if owned_window(self.hwnd) {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        }
    }
    pub fn place(&mut self, owner: HWND, a: Anchor) -> anyhow::Result<()> {
        let u = a.width as f32 / glass::WIDTH;
        // The outer box stays centred on the mascot in both layouts.
        let width = (52. * u).round() as i32;
        let height = (92. * u).round() as i32;
        let center = a.mascot();
        let x = center.x - width / 2;
        let y = center.y - height / 2;
        let bounds = Some((x, y, width, height));
        if !self.hwnd.0.is_null() && !self.attached(owner) {
            *self = Self::default();
        }
        let shown = self.in_place();
        if self.bounds == bounds && shown {
            return Ok(());
        }
        unsafe {
            if self.hwnd.0.is_null() {
                let name = w!("GoldenSpatulaBuddy.CoachToggle");
                let instance = HINSTANCE(GetModuleHandleW(None)?.0);
                let class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: instance,
                    lpszClassName: name,
                    hCursor: LoadCursorW(None, IDC_SIZEALL)?,
                    ..Default::default()
                };
                // The class is process-local. Other smoke windows may already use it.
                RegisterClassW(&class);
                self.hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    name,
                    w!("点击切换显示，拖动调整位置，右键复位"),
                    WS_POPUP,
                    x,
                    y,
                    width,
                    height,
                    Some(owner),
                    None,
                    Some(instance),
                    None,
                )?;
            }
            if self.bounds.is_none() {
                // Creation may have succeeded before a transient setup
                // failure. Retry alpha before showing this same HWND.
                SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 1, LWA_ALPHA)?;
            }
            if self
                .bounds
                .is_none_or(|(_, _, w, h)| (w, h) != (width, height))
            {
                // Trace the six-dot grip, 40×40 mascot and chevron. The blank
                // space below the arrow and beside the grip belongs to the game.
                let shape = [
                    (-12., -41.),
                    (12., -41.),
                    (12., -25.),
                    (20., -25.),
                    (20., 18.),
                    (12., 21.),
                    (12., 28.),
                    (-12., 28.),
                    (-12., 21.),
                    (-20., 18.),
                    (-20., -25.),
                    (-12., -25.),
                ]
                .map(|(dx, dy)| POINT {
                    x: width / 2 + (dx * u).round() as i32,
                    y: height / 2 + (dy * u).round() as i32,
                });
                let local = CreatePolygonRgn(&shape, WINDING);
                if local.0.is_null() {
                    anyhow::bail!("教练按钮轮廓创建失败");
                }
                let local = HitRegion(local);
                let region = CreatePolygonRgn(&shape, WINDING);
                if region.0.is_null() {
                    anyhow::bail!("教练按钮区域创建失败");
                }
                if SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                    let _ = DeleteObject(region.into());
                    anyhow::bail!("教练按钮定位失败");
                }
                self.region = Some(local);
            }
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | if shown { SWP_NOZORDER } else { SWP_SHOWWINDOW },
            )?;
        }
        self.bounds = bounds;
        Ok(())
    }
    #[cfg(any(test, feature = "smoke"))]
    pub fn handle_for_test(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for Button {
    fn drop(&mut self) {
        self.cancel();
        if owned_window(self.hwnd) {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(x: i32, y: i32) -> anyhow::Result<(Windows, State, POINT)> {
        let origin = POINT { x, y };
        let mut hud = Windows::default();
        let mut state = State {
            enabled: true,
            until: Some(Instant::now() + Duration::from_secs(30)),
            view: View {
                width: 1920,
                height: 1080,
                viewport: (1920, 1080).into(),
                ..Default::default()
            },
            ..Default::default()
        };
        state.view.plan.heading = "本轮".into();
        hud.at(&state.view, origin, 1920, 1080)?;
        Ok((hud, state, origin))
    }

    #[test]
    fn consecutive_gestures_commit_in_order_and_check_the_moved_handle() -> anyhow::Result<()> {
        let (mut hud, mut state, origin) = fixture(-23200, -18800)?;
        let start = hud.anchor.unwrap().mascot();
        let end = POINT {
            x: start.x - 800,
            y: start.y + 620,
        };
        let hwnd = hud.button.hwnd;
        let event = |message, pt| MSG {
            hwnd,
            message,
            pt,
            ..Default::default()
        };
        // One backlog can contain a complete flick, a queued press at the
        // old location and two complete clicks at the moved location.
        let mut queue = [
            event(WM_LBUTTONDOWN, start),
            event(WM_LBUTTONUP, end),
            event(WM_LBUTTONDOWN, start),
            event(WM_LBUTTONUP, start),
            event(WM_LBUTTONDOWN, end),
            event(WM_LBUTTONUP, end),
            event(WM_LBUTTONDOWN, end),
            event(WM_LBUTTONUP, end),
            event(WM_RBUTTONDOWN, end),
        ]
        .into_iter();
        let mut count = 0;
        for (completed, expanded, position) in [
            (2, false, end),
            (6, true, end),
            (8, false, end),
            (9, false, start),
        ] {
            let command = hud.button.drain(&mut queue, |_, _| count += 1);
            assert_eq!(count, completed);
            assert!(command.is_some() && !hud.button.pressed());
            assert!(hud
                .apply_input(&mut state, Instant::now(), command, None, |_| Ok(origin))
                .is_none());
            hud.at(&state.view, origin, 1920, 1080)?;
            assert_eq!(hud.anchor.unwrap().mascot(), position);
            assert_eq!(state.view.detailed, expanded);
            assert_eq!(state.view.position.is_none(), completed == 9);
            assert_eq!(hud.button.hwnd, hwnd);
        }
        assert!(queue.next().is_none());
        Ok(())
    }

    #[test]
    fn release_cannot_cross_focus_client_geometry_or_owner_loss() -> anyhow::Result<()> {
        for loss in 0..5 {
            let (mut hud, mut state, origin) = fixture(-26700, -24300)?;
            let start = hud.anchor.unwrap().mascot();
            let hwnd = hud.button.hwnd;
            let down = MSG {
                hwnd,
                message: WM_LBUTTONDOWN,
                pt: start,
                ..Default::default()
            };
            let up = MSG {
                message: WM_LBUTTONUP,
                pt: POINT {
                    x: start.x - 420,
                    y: start.y + 160,
                },
                ..down
            };
            let released = hud.button.drain([down, up].into_iter(), |_, _| {});
            assert!(matches!(
                released,
                Some(Action::Drag { released: true, .. })
            ));
            match loss {
                0 | 1 => {}
                2 => state.view.pid += 1,
                3 => state.enabled = false,
                _ => unsafe {
                    DestroyWindow(hud.top.hwnd)?;
                },
            }
            hud.apply_input(&mut state, Instant::now(), released, None, |_| match loss {
                0 => anyhow::bail!("lost focus"),
                1 => Ok(POINT {
                    x: origin.x + 1,
                    ..origin
                }),
                _ => Ok(origin),
            });
            assert!(!hud.button.pressed() && state.view.position.is_none());
        }
        Ok(())
    }

    #[test]
    fn unchanged_pin_recovers_its_button_and_rejects_an_orphan_release() -> anyhow::Result<()> {
        let (mut hud, state, origin) = fixture(-28300, -21600)?;
        let render = |hud: &mut Windows| hud.at(&state.view, origin, 1920, 1080);
        let start = hud.anchor.unwrap().mascot();
        let top = hud.top.hwnd;
        let original = hud.button.hwnd;
        let hit = |hud: &Windows| {
            assert_eq!(hud.anchor.unwrap().mascot(), start);
            assert!(hud.button.visible(hud.top.hwnd) && hud.button.hit(start));
            assert!(!hud.button.hit(POINT {
                x: start.x + 80,
                ..start
            }));
        };
        hit(&hud);
        unsafe {
            let _ = ShowWindow(original, SW_HIDE);
        }
        assert!(!hud.button.visible(top) && hud.top.visible());
        render(&mut hud)?;
        hit(&hud);
        assert_eq!((hud.top.hwnd, hud.button.hwnd), (top, original));
        // A moved click window must not continue blocking the game at its
        // stale location when the visible pixels need no other updates.
        unsafe {
            SetWindowPos(
                original,
                None,
                start.x + 120,
                start.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        assert!(!hud.button.hit(start));
        render(&mut hud)?;
        hit(&hud);
        // Exercise a failed place() cleanup and both independently lost HWNDs.
        hud.button.hide();
        unsafe {
            SetLayeredWindowAttributes(original, COLORREF(0), 0, LWA_ALPHA)?;
        }
        render(&mut hud)?;
        hit(&hud);
        let mut alpha = 0;
        unsafe {
            GetLayeredWindowAttributes(original, None, Some(&mut alpha), None)?;
        }
        assert_eq!(alpha, 1);
        for destroy_owner in [false, true] {
            let hwnd = hud.button.hwnd;
            let down = MSG {
                hwnd,
                message: WM_LBUTTONDOWN,
                pt: start,
                ..Default::default()
            };
            hud.button.handle(&down);
            assert!(hud.button.pressed());
            unsafe {
                DestroyWindow(if destroy_owner { hud.top.hwnd } else { hwnd })?;
            }
            render(&mut hud)?;
            assert!(!hud.button.pressed());
            assert!(hud
                .button
                .handle(&MSG {
                    message: WM_LBUTTONUP,
                    ..down
                })
                .is_none());
            assert!(hud.top.visible());
            hit(&hud);
        }
        hud.hide();
        assert!(!hud.top.visible() && !hud.button.visible(hud.top.hwnd));
        Ok(())
    }

    #[test]
    fn native_window_routing_returns_to_the_client_after_move_or_hide() -> anyhow::Result<()> {
        // Ask Windows which HWND would receive a click. The only windows
        // involved are a dummy client and our own off-screen controls.
        struct Client(HWND);
        impl Drop for Client {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        let origin = POINT {
            x: -18371,
            y: -23712,
        };
        let (w, h) = (2560, 1440);
        let client = unsafe {
            let client = Client(CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("BUTTON"),
                w!(""),
                WS_POPUP,
                origin.x,
                origin.y,
                w,
                h,
                None,
                None,
                None,
                None,
            )?);
            SetWindowPos(
                client.0,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
            )?;
            client
        };
        let mut hud = Windows::default();
        let mut view = View {
            width: w as usize,
            height: h as usize,
            ..Default::default()
        };
        view.plan.heading = "本回合".into();
        let at = |p| unsafe { WindowFromPoint(p) };
        for percent in [50, 100, 150] {
            view.zoom = glass::Zoom::percent(percent);
            let mut previous = None;
            for position in [
                None,
                Some(glass::Position::from_handle(w, h, 512, 1320, view.zoom)),
            ] {
                view.position = position;
                for detailed in [false, true] {
                    view.detailed = detailed;
                    hud.at(&view, origin, w, h)?;
                    let anchor = hud.anchor.unwrap();
                    let mascot = anchor.mascot();
                    let u = anchor.width as f32 / glass::WIDTH;
                    let point = |x: i32, y: i32| POINT {
                        x: mascot.x + (x as f32 * u).round() as i32,
                        y: mascot.y + (y as f32 * u).round() as i32,
                    };
                    assert_eq!(at(mascot), hud.button.hwnd);
                    assert_eq!(at(point(0, -30)), hud.button.hwnd);
                    assert!(hud.button.hit(mascot) && hud.button.hit(point(0, -30)));
                    for (x, y) in [(21, 0), (16, -29), (0, 31), (70, 0), (168, 0)] {
                        assert_eq!(at(point(x, y)), client.0, "blocked offset ({x}, {y})");
                        assert!(!hud.button.hit(point(x, y)));
                    }
                    if let Some(old) = previous.filter(|old| *old != mascot) {
                        assert_eq!(at(old), client.0, "old button still intercepts clicks");
                    }
                    previous = Some(mascot);
                }
            }
            hud.hide();
            assert_eq!(at(previous.unwrap()), client.0);
        }
        Ok(())
    }

    #[test]
    fn native_hit_area_follows_the_handle_only_and_survives_shop_loss() -> anyhow::Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;

        // Keep this test clear of the other off-screen overlay windows.
        let origin = POINT {
            x: -13500,
            y: -15200,
        };
        let mut hud = Windows::default();
        let mut view = View::default();
        view.plan.heading = "本回合".into();
        let saved = glass::Position::from_handle(2560, 1440, 1950, 1320, view.zoom);
        for (w, h) in [
            (640, 360),
            (1280, 720),
            (1694, 953),
            (2560, 1440),
            (3840, 2160),
        ] {
            view.width = w as usize;
            view.height = h as usize;
            for percent in [50, 100, 150] {
                view.zoom = glass::Zoom::percent(percent);
                for position in [None, Some(saved)] {
                    view.position = position;
                    let mut expected = None;
                    for (pc, detailed) in
                        [(true, false), (false, false), (true, true), (false, true)]
                    {
                        view.strip.pc = pc;
                        view.detailed = detailed;
                        hud.at(&view, origin, w, h)?;
                        let a = hud.anchor.unwrap();
                        let mascot = a.mascot();
                        assert_eq!(*expected.get_or_insert(mascot), mascot);
                        if w == 2560 && position.is_none() && percent == 100 {
                            assert_eq!((a.x - origin.x, a.y - origin.y), (1648, 29));
                        }
                        assert!(a.x >= origin.x && a.x + a.width <= origin.x + w);
                        assert!(a.y >= origin.y && a.y + a.height <= origin.y + h);
                        let u = a.width as f32 / glass::WIDTH;
                        let point = |x: f32, y: f32| POINT {
                            x: mascot.x + (x * u).round() as i32,
                            y: mascot.y + (y * u).round() as i32,
                        };
                        for (x, y) in [(-6., -35.), (6., -30.), (0., 0.), (0., 21.)] {
                            assert!(
                                hud.button.hit(point(x, y)),
                                "{w}×{h} {percent}% at {x},{y}, bounds {:?}",
                                hud.button.bounds
                            );
                        }
                        let hwnd = hud.button.hwnd;
                        for (x, y) in [(18., -33.), (-22., 0.), (0., 33.), (25., 0.), (117., 0.)] {
                            let pt = point(x, y);
                            assert!(!hud.button.hit(pt), "{w}×{h} {x},{y}");
                            for message in [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN] {
                                assert!(hud
                                    .button
                                    .handle(&MSG {
                                        hwnd,
                                        message,
                                        pt,
                                        ..Default::default()
                                    })
                                    .is_none());
                                assert!(!hud.button.pressed());
                            }
                        }
                        unsafe {
                            let capture = GetCapture();
                            SendMessageW(hwnd, WM_LBUTTONDOWN, None, None);
                            assert_eq!(GetCapture(), capture);
                        }
                        let event = |message| MSG {
                            hwnd,
                            message,
                            pt: mascot,
                            ..Default::default()
                        };
                        hud.button.handle(&event(WM_LBUTTONDOWN));
                        assert!(hud.button.pressed());
                        unsafe { SendMessageW(hwnd, WM_CANCELMODE, None, None) };
                        assert!(hud.button.handle(&event(WM_LBUTTONUP)).is_none());
                        assert!(!hud.button.pressed());
                        hud.button.handle(&event(WM_LBUTTONDOWN));
                        assert!(hud.button.pressed());
                        hud.hide();
                        assert!(!hud.button.pressed() && !hud.button.hit(mascot));
                        hud.at(&view, origin, w, h)?;
                        assert!(hud.button.handle(&event(WM_LBUTTONUP)).is_none());
                        assert_eq!(hud.anchor.unwrap().mascot(), mascot);
                    }
                }
            }
        }
        Ok(())
    }

    fn held(start: POINT) -> Button {
        Button {
            hwnd: HWND::default(),
            bounds: Some((-123, 30, 46, 81)),
            region: None,
            press: Some(Press {
                start,
                mascot: POINT { x: -100, y: 70 },
                threshold: 3,
                moved: false,
                last_down: start,
                missing_up: None,
                queued_until: Instant::now() + START_GRACE,
                preview: None,
            }),
            held_until: None,
            release: None,
            async_seen: false,
        }
    }

    #[test]
    fn queued_key_state_alone_never_saves_a_later_cursor_position() {
        let start = POINT { x: -97, y: 42 };
        for observed in [false, true] {
            for lost_up in [false, true] {
                let mut b = held(start);
                let now = Instant::now();
                b.held_until = Some(now + Duration::from_secs(30));
                for (dt, x) in [(8, 30), (40, 225), (125, 480), (300, 550)] {
                    let t = now + Duration::from_millis(dt);
                    let action = b.poll(POINT { x, y: 260 }, false, true, observed, t);
                    assert!(!matches!(
                        action,
                        Some(Action::Drag { released: true, .. }) | Some(Action::Toggle)
                    ));
                    if b.pressed() {
                        assert_eq!(b.press.as_ref().unwrap().last_down, start);
                    }
                }
                let end = POINT { x: 1775, y: 990 };
                let result = if lost_up {
                    b.poll(
                        end,
                        false,
                        true,
                        observed,
                        now + START_GRACE + Duration::from_millis(1),
                    )
                } else {
                    b.handle(&MSG {
                        message: WM_MOUSEMOVE,
                        pt: end,
                        ..Default::default()
                    })
                };
                assert!(result.is_none() && !b.pressed());
                for secs in [1, 3, 25] {
                    assert!(b
                        .poll(end, false, true, observed, now + Duration::from_secs(secs))
                        .is_none());
                }
            }
        }
    }
    #[test]
    fn queued_preview_never_revives_after_a_stalled_paint() {
        let start = POINT { x: -97, y: 42 };
        let end = POINT { x: 1150, y: 510 };
        for trigger in 0..3 {
            let mut b = held(start);
            let now = Instant::now();
            b.held_until = Some(now + Duration::from_secs(30));
            b.poll(end, false, true, true, now);
            b.press.as_mut().unwrap().queued_until = now;
            let result = match trigger {
                0 => b.finish_at(end),
                1 => b.poll(end, true, true, true, now),
                _ => b.poll(end, false, true, true, now),
            };
            assert!(result.is_none() && !b.pressed());
        }
    }
    #[test]
    fn queued_drag_fallback_commits_only_the_last_verified_held_move() {
        let start = POINT { x: -97, y: 42 };
        let mut b = held(start);
        let now = Instant::now();
        b.held_until = Some(now + Duration::from_secs(30));
        let reliable = POINT { x: 103, y: 42 };
        b.track(reliable, true, now);
        let drift = POINT { x: 700, y: 260 };
        assert!(matches!(
            b.poll(drift, false, true, true, now + Duration::from_millis(100)),
            Some(Action::Drag {
                released: false,
                ..
            })
        ));
        assert!(matches!(
            b.poll(drift, false, true, true, now + START_GRACE),
            Some(Action::Drag {
                mascot: POINT { x: 100, y: 70 },
                released: true
            })
        ));
        assert!(!b.pressed());
    }
    #[test]
    fn transient_async_zeros_freeze_then_resume_or_finalize_without_a_mouse_up() {
        let start = POINT { x: -97, y: 42 };
        for observed in [true, false] {
            let mut b = held(start);
            let now = Instant::now();
            b.held_until = Some(now + Duration::from_secs(30));
            let held_point = POINT { x: 103, y: 42 };
            b.poll(held_point, true, true, observed, now);
            let drift = POINT { x: 1200, y: 800 };
            for ms in [8, 16, 48, 56, 64] {
                let action = b.poll(
                    drift,
                    false,
                    true,
                    observed,
                    now + Duration::from_millis(ms),
                );
                assert!(matches!(
                    action,
                    Some(Action::Drag {
                        mascot: POINT { x: 100, y: 70 },
                        released: false
                    })
                ));
            }
            let resumed = POINT { x: 303, y: 122 };
            let then = now + Duration::from_millis(72);
            assert!(matches!(
                b.poll(resumed, true, true, observed, then),
                Some(Action::Drag {
                    mascot: POINT { x: 300, y: 150 },
                    released: false
                })
            ));
            b.poll(drift, false, true, observed, then);
            let end = b.poll(drift, false, true, observed, then + POLL_GRACE);
            assert!(matches!(
                end,
                Some(Action::Drag {
                    mascot: POINT { x: 300, y: 150 },
                    released: true
                })
            ));
            assert!(!b.pressed());
            assert!(b.finish_at(drift).is_none());
        }
    }
    #[test]
    fn a_fast_drag_survives_a_background_zero_and_releases_at_the_actual_point() {
        let start = POINT { x: -97, y: 42 };
        let now = Instant::now();
        for first_step in [0, 5, 200] {
            let mut handle = held(start);
            handle.held_until = Some(now + Duration::from_secs(30));
            for (dx, elapsed) in [(first_step, 8), (200, 55), (850, 150), (1850, 340)] {
                let t = now + Duration::from_millis(elapsed);
                let pt = POINT {
                    x: start.x + dx,
                    y: start.y + dx / 2,
                };
                let result = handle.poll(pt, false, true, true, t);
                if dx != 0 {
                    let Some(Action::Drag {
                        mascot,
                        released: false,
                    }) = result
                    else {
                        panic!("dropped at {dx}")
                    };
                    assert_eq!((mascot.x, mascot.y), (-100 + dx, 70 + dx / 2));
                }
            }
            assert!(matches!(
                handle.finish_at(POINT { x: 1903, y: 1022 }),
                Some(Action::Drag {
                    mascot: POINT { x: 1900, y: 1050 },
                    released: true
                })
            ));
            assert!(!handle.pressed() && handle.held_until.is_none());
            assert!(handle.finish_at(start).is_none());
        }
    }

    #[test]
    fn release_between_paints_is_a_drag_not_a_toggle_and_never_sticks() {
        let start = POINT { x: -97, y: 42 };
        let far = POINT { x: 103, y: 42 };
        let mut handle = held(start);
        assert!(matches!(
            handle.finish_at(far),
            Some(Action::Drag {
                mascot: POINT { x: 100, y: 70 },
                released: true
            })
        ));
        let mut handle = held(start);
        let now = Instant::now();
        handle.held_until = Some(now + Duration::from_secs(30));
        assert!(handle.poll(far, false, true, false, now).is_none());
        assert!(handle.poll(far, true, true, true, now).is_some());
        assert!(matches!(
            handle.poll(start, false, true, true, now),
            Some(Action::Drag {
                mascot: POINT { x: 100, y: 70 },
                released: false
            })
        ));
        assert!(matches!(
            handle.handle(&MSG {
                message: WM_MOUSEMOVE,
                pt: start,
                ..Default::default()
            }),
            Some(Action::Drag {
                mascot: POINT { x: 100, y: 70 },
                released: true
            })
        ));
        assert!(!handle.pressed());
    }

    #[test]
    fn a_missed_poll_does_not_toggle_and_release_outside_keeps_the_drag() {
        let pt = POINT { x: -97, y: 42 };
        let mut handle = held(pt);
        let now = Instant::now();
        assert!(handle.track(pt, false, now).is_none());
        assert!(handle.pressed());
        let far = POINT { x: 103, y: 92 };
        assert!(matches!(
            handle.track(far, true, now + Duration::from_millis(8)),
            Some(Action::Drag {
                mascot: POINT { x: 100, y: 120 },
                released: false
            })
        ));
        let end = POINT { x: 203, y: 92 };
        assert!(matches!(
            handle.track(end, false, now + Duration::from_millis(60)),
            Some(Action::Drag {
                released: false,
                ..
            })
        ));
        assert!(matches!(
            handle.track(far, false, now + Duration::from_millis(108)),
            Some(Action::Drag {
                mascot: POINT { x: 100, y: 120 },
                released: true
            })
        ));
        assert!(!handle.pressed());
    }

    #[test]
    fn losing_a_press_cannot_toggle_or_move_the_mascot_on_return() {
        let start = POINT { x: -100, y: 70 };
        let outside = POINT { x: 1600, y: 800 };
        let now = Instant::now();
        let mut button = held(start);
        assert!(button
            .handle(&MSG {
                message: WM_MOUSEMOVE,
                pt: outside,
                ..Default::default()
            })
            .is_none());
        assert!(button.track(outside, false, now).is_none());
        assert!(button
            .track(outside, false, now + Duration::from_millis(50))
            .is_none());
        assert!(!button.pressed());
        for cause in [WM_CANCELMODE, WM_CAPTURECHANGED, WM_KILLFOCUS] {
            let mut button = held(start);
            assert!(button.track(outside, true, now).is_some());
            button.handle(&MSG {
                message: cause,
                ..Default::default()
            });
            assert!(!button.pressed());
            assert!(button
                .handle(&MSG {
                    message: WM_LBUTTONUP,
                    pt: start,
                    ..Default::default()
                })
                .is_none());
        }
    }
}
