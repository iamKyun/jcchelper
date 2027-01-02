//! An optional question uses a free heading only. It carries no action,
//! opponent identifier, sound or mark. A skipped or clipped heading is free.
use super::{tactics::Pace, Plan, State, View};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Token {
    Question(u64),
    Reply(u64),
}
impl Token {
    pub(super) fn required(self) -> u16 {
        match self {
            Self::Question(_) => 12,
            Self::Reply(_) => 5,
        }
    }
}

pub(super) fn seconds(f: &crate::reader::Frame, full: bool) -> u16 {
    if full && matches!(f.economy.hp, Some(36..=100)) && f.shop_complete == Some(true) {
        f.economy.timer.unwrap_or_default()
    } else {
        0
    }
}

pub(super) fn checked(
    s: &State,
    plan: &Plan,
    hint: &Value,
    db: &Value,
    text: &str,
) -> Option<Token> {
    let id = hint["token"].as_u64().filter(|t| *t > 0)?;
    let token = if hint["returned"] == true {
        Token::Reply(id)
    } else {
        Token::Question(id)
    };
    if s.scout_seconds < token.required()
        || !plan.banner.is_empty()
        || plan.next_fill.is_some()
        || s.roll.is_some()
    {
        return None;
    }
    match plan.tactics.pace.as_ref()? {
        Pace::Save { .. } | Pace::Hold | Pace::Wait { .. } | Pace::Later { .. } => {}
        Pace::Level {
            now: false,
            rush: false,
            remix: false,
            fill,
            ..
        } if fill.is_empty() => {}
        _ => return None,
    }
    let id = hint["id"].as_str()?;
    let alt = hint["alt"].as_str()?;
    let board = s.board.as_ref()?;
    if id == alt || !text.contains(crate::synergy::name(db, id)?) {
        return None;
    }
    for hero in [id, alt] {
        crate::synergy::name(db, hero)?;
        if !board.field.iter().any(|(unit, _)| unit == hero)
            || s.view.strip.ids.iter().flatten().any(|unit| unit == hero)
        {
            return None;
        }
    }
    Some(token)
}

pub(super) fn receipt(v: &View, painted: Option<Token>, serial: u64) -> Option<Value> {
    let Token::Question(token) = v.plan.scout_token? else {
        return None;
    };
    (painted == v.plan.scout_token && !v.combat && !v.plan.brief.insight.is_empty())
        .then(|| json!({"serial":serial,"token":token,"round":v.plan.round}))
}

// Manipulate the transient paint copy only. A caption arriving while the
// handle is pressed must not resize the expanded caption or consume a view.
// Release paints the then-current plan, including any intervening dismissal.
pub(super) fn defer(plan: &mut Plan, pressed: bool, painted: Option<Token>) {
    if pressed && plan.scout_token.is_some() && plan.scout_token != painted {
        plan.scout_token = None;
        plan.brief.insight.clear();
        plan.brief.compare.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::Hub;
    use crate::reader::{pieces::Piece, Frame};
    use Token::{Question, Reply};

    #[test]
    fn pressing_the_grip_defers_new_questions_without_restoring_stale_content() {
        let mut current = View::default();
        current.plan.scout_token = Some(Question(4));
        current.plan.brief.insight = "看对手后排，有两星凯尔吗？".into();
        current.plan.brief.compare = "切回后再核对".into();
        current.plan.step = "攒钱过渡".into();
        current.plan.round = "4-2".into();
        let mut dragging = current.clone();
        defer(&mut dragging.plan, true, None);
        assert!(dragging.plan.brief.insight.is_empty() && dragging.plan.brief.compare.is_empty());
        assert_eq!(dragging.plan.step, current.plan.step);
        assert_eq!(receipt(&dragging, Some(Question(4)), 1), None);
        let mut released = current.clone();
        defer(&mut released.plan, false, None);
        assert_eq!(
            receipt(&released, Some(Question(4)), 1).unwrap()["token"],
            4
        );
        defer(&mut released.plan, true, Some(Question(4)));
        assert_eq!(released.plan, current.plan);
        let mut reply = current.clone();
        reply.plan.scout_token = Some(Reply(5));
        reply.plan.brief.insight = "见到两星凯尔，先靠约里克过渡".into();
        assert_eq!(receipt(&reply, Some(Reply(5)), 1), None);
        defer(&mut reply.plan, true, Some(Question(4)));
        assert!(reply.plan.scout_token.is_none() && reply.plan.brief.insight.is_empty());
        assert_eq!(reply.plan.step, current.plan.step);
        current.plan.clear_board();
        defer(&mut current.plan, false, Some(Question(4)));
        assert_eq!(receipt(&current, Some(Question(4)), 1), None);
        assert!(current.plan.brief.insight.is_empty());
    }

    #[test]
    fn question_and_field_changes_leave_only_the_mascot_interactive() -> anyhow::Result<()> {
        use crate::overlay::{Hint, Windows};
        use windows::Win32::{
            Foundation::{POINT, RECT},
            UI::WindowsAndMessaging::*,
        };
        let mut hud = Windows::default();
        let pos = POINT {
            x: -30000,
            y: -30000,
        };
        for (width, height) in [(1280, 720), (1920, 1080), (2560, 1440)] {
            let mut v = View {
                width,
                height,
                detailed: true,
                ..Default::default()
            };
            v.strip.pc = true;
            v.plan.heading = "本局阵容".into();
            v.plan.step = "攒钱过渡".into();
            for n in 0..3 {
                v.plan.hints.clear();
                if n < 2 {
                    v.plan.hints.push(Hint {
                        x: 345 + 310 * n,
                        y: 565,
                        label: "主力".into(),
                        ..Default::default()
                    });
                }
                if n == 1 {
                    v.plan.scout_token = Some(Question(3));
                    v.plan.brief.insight = "看对手后排，有两星凯尔吗？".into();
                    v.plan.brief.compare = "看清星级，再切回本局棋盘。".into();
                } else {
                    v.plan.scout_token = None;
                    v.plan.brief = Default::default();
                }
                hud.at(&v, pos, width as i32, height as i32)?;
                let a = hud.anchor.unwrap();
                assert_eq!(hud.field.visible(), n < 2);
                for layer in [&hud.top, &hud.field] {
                    let flags = unsafe { GetWindowLongW(layer.hwnd, GWL_EXSTYLE) } as u32;
                    assert_ne!(flags & WS_EX_NOACTIVATE.0, 0);
                    assert_ne!(flags & WS_EX_TRANSPARENT.0, 0);
                }
                let hwnd = hud.button.handle_for_test();
                let mut grip = RECT::default();
                unsafe {
                    GetWindowRect(hwnd, &mut grip)?;
                }
                assert!(grip.right < a.x + a.width / 3);
                let mut press = MSG {
                    hwnd,
                    message: WM_LBUTTONDOWN,
                    pt: POINT {
                        x: a.x + a.width / 2,
                        y: a.y + a.height / 2,
                    },
                    ..Default::default()
                };
                hud.button.handle(&press);
                assert!(!hud.button.pressed());
                press.pt = a.mascot();
                hud.button.handle(&press);
                assert!(hud.button.pressed());
                hud.button.cancel();
            }
        }
        Ok(())
    }

    #[test]
    fn scout_needs_a_quiet_own_board_and_a_painted_heading() {
        let hud = Hub::default();
        hud.configure(&json!({"enabled":true}));
        let db = json!({"set":19,"heroes":[
            {"id":"4558","name":"凯尔","price":4},{"id":"4569","name":"约里克","price":4}
        ]});
        let mut f = Frame {
            matched: true,
            round: Some("4-2".into()),
            units: vec!["4558".into(), "4569".into()],
            shop_complete: Some(true),
            ..Default::default()
        };
        f.economy.level = Some(8);
        f.economy.gold = Some(39);
        f.economy.hp = Some(53);
        f.economy.timer = Some(12);
        f.strip.gold = f.economy.gold;
        f.strip.ids = ["1558", "1551", "3558", "3555", "3563"].map(|s| Some(s.into()));
        for (id, x) in [("4558", 406), ("4569", 480)] {
            f.pieces.push(Piece {
                name: Some(id.into()),
                x,
                y: 522,
                slot: None,
                star: 1,
                confidence: 98,
                preview: String::new(),
                feature: vec![],
                recovered: false,
                contour_only: false,
                overlap: false,
            });
        }
        let publish = |f: &Frame| {
            let serial = hud.publish((1, 2), (2560, 1440), f.strip.clone(), false, 25_000);
            hud.prime(serial, f, None)
        };
        let serial = publish(&f);
        let mut msg = json!({
          "serial":serial, "manual":false, "season":19, "round":"4-2", "step":"这轮留钱",
          "hud":{"pace":{"kind":"hold"}}, "brief":{"insight":"有空看看对手有两星凯尔吗"},
          "scoutHint":{"id":"4558","alt":"4569","token":7,"detail":"可以先看后排。"}
        });
        let read = |m: &Value| {
            hud.apply_targets(m, &db);
            hud.state.lock().unwrap().view.clone()
        };
        let v = read(&msg);
        assert_eq!(v.plan.scout_token, Some(Question(7)));
        assert_eq!(v.plan.brief.compare, "可以先看后排。");
        let mut wait = msg.clone();
        wait["hud"]["pace"] = json!({"kind":"wait","id":"4558","at":46});
        wait["targets"] = json!([{"id":"4558","name":"凯尔","recruit":true,"price":4}]);
        assert_eq!(read(&wait).plan.scout_token, Some(Question(7)));
        assert_eq!(receipt(&v, None, serial), None);
        assert_eq!(receipt(&v, Some(Question(6)), serial), None);
        assert_eq!(receipt(&v, Some(Reply(7)), serial), None);
        assert_eq!(
            receipt(&v, Some(Question(7)), serial),
            Some(json!({"serial":serial,"token":7,"round":"4-2"}))
        );
        for key in ["missionId", "shopHero", "mark", "deployCell"] {
            let mut invalid = msg.clone();
            invalid[key] = json!("4558");
            assert!(read(&invalid).plan.scout_token.is_none());
        }
        assert!(read(&msg).plan.scout_token.is_some());
        f.economy.timer = Some(11);
        msg["serial"] = json!(hud.prime(serial, &f, None));
        assert!(hud.state.lock().unwrap().view.plan.scout_token.is_none());
        assert!(read(&msg).plan.brief.insight.is_empty());
        let mut result = msg.clone();
        result["scoutHint"]["returned"] = json!(true);
        result["brief"]["insight"] = json!("见到两星凯尔，先靠约里克过渡");
        let shown = read(&result);
        assert!(!shown.plan.brief.insight.is_empty());
        assert_eq!(shown.plan.scout_token, Some(Reply(7)));
        assert_eq!(receipt(&shown, Some(Reply(7)), serial), None);
        f.economy.timer = Some(5);
        result["serial"] = json!(publish(&f));
        assert_eq!(read(&result).plan.scout_token, Some(Reply(7)));
        f.economy.hp = Some(35);
        result["serial"] = json!(publish(&f));
        assert!(hud.state.lock().unwrap().view.plan.scout_token.is_none());
        assert!(read(&result).plan.brief.insight.is_empty());
        f.economy.hp = Some(53);
        f.economy.timer = Some(4);
        result["serial"] = json!(publish(&f));
        assert!(read(&result).plan.brief.insight.is_empty());
        f.economy.timer = Some(20);
        f.pieces[1].confidence = 50;
        msg["serial"] = json!(publish(&f));
        assert!(read(&msg).plan.scout_token.is_none());
        f.pieces[1].confidence = 98;
        f.strip.ids[0] = Some("4558".into());
        msg["serial"] = json!(publish(&f));
        assert!(read(&msg).plan.scout_token.is_none());
    }
}
