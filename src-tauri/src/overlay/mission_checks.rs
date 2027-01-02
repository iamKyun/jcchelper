//! Offline tests exercise the actual message checks and native text renderer.
use super::*;
use crate::reader::{missions::Reading, pieces::Piece, Frame};
use serde_json::json;
use std::path::Path;

const EIGHT: [&str; 8] = [
    "1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554",
];
fn scene(stage: usize) -> (Frame, Value) {
    let mut f = Frame {
        matched: true,
        round: Some("5-2".into()),
        pc: true,
        ..Default::default()
    };
    f.economy.level = Some(9);
    f.economy.gold = Some(36);
    f.strip.gold = f.economy.gold;
    f.strip.pc = true;
    let mut cards = EIGHT.to_vec();
    cards.push(if stage < 2 { "1563" } else { "4568" });
    if stage > 0 {
        cards.push(if stage == 1 { "4568" } else { "1563" });
    }
    for (i, id) in cards.iter().enumerate() {
        f.units.push(id.to_string());
        f.pieces.push(Piece {
            x: if i < 9 { 220 + i as u16 * 60 } else { 436 },
            y: if i < 9 { 400 } else { 650 },
            slot: (i == 9).then_some(3),
            star: 1,
            preview: String::new(),
            feature: Vec::new(),
            name: Some(id.to_string()),
            confidence: 99,
            recovered: false,
            contour_only: false,
            overlap: false,
        });
    }
    let mut v = json!({"season":19,"title":"任务核对","heading":"史密奇 · 拼九羁绊","round":"5-2","missionId":"7552",
        "brief":{"phase":"本地判断"},"targets":[{"id":"4568","name":"永恩","price":4,"recruit":true,"priority":true},
        {"id":"1559","name":"瑟提","price":1,"recruit":false,"priority":true}]});
    let board = EIGHT.into_iter().chain(["4568"]).collect::<Vec<_>>();
    match stage {
        0 => {
            f.strip.ids[2] = Some("4568".into());
            f.shop.push("4568".into());
            v["shopHero"] = json!("4568");
            v["unlock"] = json!({"kind":"draw","id":"4568","buy":true,"board":board});
        }
        1 => {
            v["unlock"] = json!({"kind":"move","path":[["4568","1563"]],"board":board});
            v["hud"] = json!({"change":{"add":"4568","off":"1563","slot":4}});
        }
        2 => {
            f.missions.push(Reading {
                id: "7552".into(),
                current: Some(9),
                total: Some(9),
                done: false,
            });
            v["heading"] = json!("史密奇 · 等结算");
            v["step"] = json!("先别拆阵，留住吉格斯");
            v["brief"]["why"] = json!("任务栏进度已满，还没确认解锁");
            v["brief"]["next"] = json!("确认解锁后，再从备战席换回原阵");
        }
        _ => {
            f.missions.push(Reading {
                id: "7552".into(),
                done: true,
                ..Default::default()
            });
            v["missionId"] = Value::Null;
            v["unlock"] = json!({"kind":"return","original":true,"confirmed":true});
            v["hud"] = json!({"change":{"add":"1563","off":"4568","slot":4}});
        }
    }
    (f, v)
}
fn apply(hub: &Hub, db: &Value, f: &Frame, v: &mut Value) -> View {
    hub.configure(&json!({"enabled":true}));
    let serial = hub.publish((1, 2), (2560, 1440), f.strip.clone(), f.combat, 2000);
    v["serial"] = json!(hub.prime(serial, f, None));
    hub.apply_targets(v, db);
    hub.state.lock().unwrap().view.clone()
}
fn capture(view: &View, art: &mut wing::Art, w: i32, h: i32) -> anyhow::Result<image::RgbaImage> {
    let cap = Caption::new(view, w, (h / 63).clamp(13, 32)).unwrap();
    let mut c = Canvas::new(cap.width, cap.height)?;
    cap.paint(&mut c, view, art, false);
    Ok(c.image())
}
#[cfg(feature = "smoke")]
pub(crate) fn tempo_preview(icons: &Path, file: &Path, plan: &Value) -> anyhow::Result<()> {
    let db = crate::data::load(icons.parent().unwrap())
        .ok_or_else(|| anyhow::anyhow!("缺少测试赛季资料"))?;
    let mut f = Frame {
        matched: true,
        pc: true,
        round: Some("2-3".into()),
        units: vec!["1562".into(), "1560".into()],
        shop: vec!["2554".into(), "2563".into()],
        ..Default::default()
    };
    f.economy.level = Some(5);
    f.economy.gold = Some(0);
    f.economy.hp = Some(100);
    f.economy.xp = Some([2, 20]);
    f.strip.gold = f.economy.gold;
    f.strip.pc = true;
    f.strip.ids[1] = Some("2554".into());
    f.strip.ids[2] = Some("2563".into());
    let mut view = apply(&Hub::default(), &db, &f, &mut plan.clone());
    anyhow::ensure!(
        matches!(
            view.plan.tactics.pace,
            Some(tactics::Pace::Plan { level: 6, ref round, mode: tactics::Outlook::Wait, .. }) if round=="2-5"
        ),
        "前期置顶未显示 2-5 暂缓升 6"
    );
    let mut art = wing::Art::new(icons.to_owned());
    let short = capture(&view, &mut art, 2560, 1440)?;
    anyhow::ensure!(
        !art.spots.is_empty()
            && art
                .spots
                .iter()
                .map(|s| &s.id)
                .eq(view.plan.watch_ids.iter()),
        "置顶留意头像和当前过渡牌不符"
    );
    view.detailed = true;
    art.focused = true;
    let long = capture(&view, &mut art, 2560, 1440)?;
    let mut out = image::RgbaImage::from_pixel(
        short.width() + 16,
        short.height() + long.height() + 24,
        image::Rgba([24, 28, 34, 255]),
    );
    image::imageops::overlay(&mut out, &short, 8, 8);
    image::imageops::overlay(&mut out, &long, 8, i64::from(short.height()) + 16);
    out.save(file)?;
    Ok(())
}
// Use the very same plans emitted by the WebView after the four loopback
// decisions. Only the surrounding sample layout is synthetic. The badges,
// portraits and pinned captions are painted by the native game renderer.
pub(crate) fn linked_preview(icons: &Path, file: &Path, plans: &[Value]) -> anyhow::Result<()> {
    let db = crate::data::load(icons.parent().unwrap())
        .ok_or_else(|| anyhow::anyhow!("缺少测试赛季资料"))?;
    let mut art = wing::Art::new(icons.to_owned());
    let hub = Hub::default();
    anyhow::ensure!(plans.len() == 4, "需要四次连续读盘");
    let mut sheet = image::RgbaImage::from_pixel(1000, 616, image::Rgba([21, 25, 32, 255]));
    let title = |c: &mut Canvas, name: &str, x: f32, y: f32, px: f32, color: Ink| {
        let run = label(name, px, Face::Body, 190.);
        c.write(&run, x - run.width() / 2., y, color);
    };
    let mut header = Canvas::new(1000, 55)?;
    for (name, x) in [
        ("AI 置顶", 238.),
        ("浮层 · 商店", 558.),
        ("棋盘", 746.),
        ("备战席", 912.),
    ] {
        title(&mut header, name, x, 29., 17., 0xbec9d9);
    }
    image::imageops::overlay(&mut sheet, &header.image(), 0, 0);
    for (stage, data) in plans.iter().enumerate() {
        let mut v = data.clone();
        let (mut f, _) = scene(stage);
        f.round = Some("4-3".into());
        f.economy.gold = Some(30);
        f.strip.gold = Some(30);
        let view = apply(&hub, &db, &f, &mut v);
        let p = &view.plan;
        let log = display_log(&view);
        let list = marks(&view);
        let labels = p
            .hints
            .iter()
            .filter(|h| h.cue.is_some())
            .map(|h| h.label.as_str())
            .collect::<Vec<_>>();
        let expected: &[&str] = match stage {
            0 => &["买后换下"],
            1 => &["换下", "上场 4"],
            2 => &[],
            _ => &["换下", "换回 4"],
        };
        anyhow::ensure!(
            log["boardMark"] == data["mark"]
                && labels == expected
                && match stage {
                    0 => list.len() == 1 && list[0].selected && log["afterBuy"] == "1563",
                    1 | 3 =>
                        matches!(p.cue,Some(mission::Cue::Move{back,..}) if back == (stage==3)),
                    _ =>
                        p.cue.is_none() && p.progress.as_ref().is_some_and(|m| m.value == m.target),
                },
            "第 {} 步的浮层与 AI 置顶不一致，已绘制 {labels:?}，标记 {}",
            stage + 1,
            log["boardMark"]
        );
        let y = 55 + stage as i64 * 138;
        let mut c = Canvas::new(1000, 138)?;
        c.poly(
            &[(24., 0.), (976., 0.), (976., 1.), (24., 1.)],
            0x384353,
            212,
        );
        title(&mut c, &(stage + 1).to_string(), 26., 69., 15., 0x8c9aad);
        let mut shelf = "—".to_owned();
        for (i, card) in f.strip.ids.iter().enumerate() {
            let x = 558. + (i as f32 - 2.) * 32.;
            let on = card.is_some();
            let edge = [
                (x - 12., 46.),
                (x + 12., 46.),
                (x + 12., 82.),
                (x - 12., 82.),
            ];
            c.shade(&edge, if on { 0x694e26 } else { 0x2a323e }, 0x222836, 255);
            c.rim(
                &edge,
                1.,
                if on { 0xf5cd75 } else { 0x475262 },
                0x384257,
                255,
            );
            if let Some(id) = card {
                shelf = format!(
                    "第 {} 格 · {}",
                    i + 1,
                    crate::synergy::name(&db, id).unwrap_or_default()
                );
                if let Some(icon) = art.icon(19, 'h', id, 0.73) {
                    c.blit(&icon, x - icon.width() as f32 / 2., 53.);
                }
            }
        }
        title(&mut c, &shelf, 558., 107., 15., 0xced6e3);
        for (i, x) in [(8, 746.), (9, 912.)] {
            let Some(id) = f.pieces.get(i).and_then(|piece| piece.name.as_deref()) else {
                title(&mut c, "空位", x, 69., 15., 0x7d8a9c);
                continue;
            };
            if let Some(icon) = art.icon(19, 'h', id, 1.10) {
                c.blit(&icon, x - icon.width() as f32 / 2., 13.);
            }
            title(
                &mut c,
                crate::synergy::name(&db, id).unwrap(),
                x,
                61.,
                15.,
                0xe9ecf1,
            );
            if let Some(hint) = p
                .hints
                .iter()
                .find(|h| h.cue.is_some() && (h.y >= 700) == (i == 9))
            {
                paint_hint(&mut c, x, 101., 22., 2560, hint, None);
            }
        }
        image::imageops::overlay(&mut sheet, &c.image(), 0, y);
        image::imageops::overlay(
            &mut sheet,
            &capture(&view, &mut art, 2560, 1440)?,
            43,
            y + 16,
        );
        if let Some(m) = list.first() {
            let mut strip = Canvas::new(1536, shop_height(22))?;
            paint_shop(&mut strip, 2560, 22., &list);
            let x = 2560 * m.center as i32 / 1000 - 512;
            let pointer = image::imageops::crop_imm(
                &strip.image(),
                (x - 44) as u32,
                0,
                88,
                shop_height(22) as u32,
            )
            .to_image();
            image::imageops::overlay(&mut sheet, &pointer, 514, y + 17);
        }
    }
    sheet.save(file)?;
    Ok(())
}

pub(crate) fn preview(icons: &Path, file: &Path) -> anyhow::Result<usize> {
    let db = crate::data::load(icons.parent().unwrap())
        .ok_or_else(|| anyhow::anyhow!("缺少测试赛季资料"))?;
    let mut art = wing::Art::new(icons.to_owned());
    let hub = Hub::default();
    let mut out = image::RgbaImage::from_pixel(826, 596, image::Rgba([24, 28, 34, 255]));
    for stage in 0..4 {
        let (f, mut v) = scene(stage);
        let mut view = apply(&hub, &db, &f, &mut v);
        anyhow::ensure!(
            if stage == 2 {
                view.plan
                    .progress
                    .as_ref()
                    .is_some_and(|m| m.panel && m.target == m.value)
            } else {
                view.plan.cue.is_some()
            },
            "未通过任务场景 {stage}"
        );
        let img = capture(&view, &mut art, 2560, 1440)?;
        anyhow::ensure!(
            img.dimensions() == (401, 106) && art.spots.len() == [1, 2, 0, 2][stage],
            "任务头像或尺寸异常 {stage}"
        );
        image::imageops::overlay(&mut out, &img, 8, 8 + stage as i64 * 114);
        if stage == 0 || stage == 3 {
            view.detailed = true;
            art.focused = true;
            let long = capture(&view, &mut art, 2560, 1440)?;
            image::imageops::overlay(&mut out, &long, 417, 8 + if stage == 0 { 0 } else { 292 });
            art.focused = false;
        }
    }
    let (mut f, mut v) = scene(0);
    f.strip.ids.fill(None);
    f.shop.clear();
    f.missions = vec![Reading {
        id: "4558".into(),
        current: Some(3),
        total: Some(4),
        done: false,
    }];
    v["shopHero"] = Value::Null;
    v["unlock"] = Value::Null;
    v["missionId"] = json!("4558");
    v["step"] = json!("留意五杀乐队或迅击鼓手");
    let view = apply(&hub, &db, &f, &mut v);
    anyhow::ensure!(
        view.plan
            .progress
            .as_ref()
            .is_some_and(|m| m.target == 4 && m.unit == "人"),
        "其他任务未切换计量单位"
    );
    image::imageops::overlay(&mut out, &capture(&view, &mut art, 2560, 1440)?, 8, 464);
    out.save(file)?;
    Ok(5)
}

#[cfg(test)]
pub(super) fn catalog() -> Value {
    serde_json::from_str(include_str!("../../../tests/smeech.json")).unwrap()
}
#[cfg(test)]
pub(super) fn linked_scene(stage: usize) -> (Frame, Value) {
    let (mut f, mut v) = scene(stage);
    f.round = Some("4-3".into());
    v["round"] = json!("4-3");
    v["brief"]["phase"] = json!("AI 已复核");
    match stage {
        0 => {
            v["ai"] = json!("拿下永恩 · 4 金");
            v["mark"] = json!({"kind":"shop","id":"4568"});
        }
        1 | 3 => {
            let (add, off, hero, other) = if stage == 1 {
                ("4568", "1563", "永恩", "吉格斯")
            } else {
                ("1563", "4568", "吉格斯", "永恩")
            };
            v["ai"] = json!(format!("下{other}，上{hero}"));
            v["markName"] = json!(hero);
            v["mark"] = json!({"kind":"deploy","id":add,"off":off});
        }
        _ => {}
    }
    (f, v)
}

#[test]
fn linked_swaps_recheck_the_slot_and_unlock_before_drawing_either_end() {
    let hub = Hub::default();
    let db = catalog();
    for stage in [1, 3] {
        let (f, mut v) = linked_scene(stage);
        let view = apply(&hub, &db, &f, &mut v);
        assert_eq!(display_log(&view)["boardMark"], v["mark"]);
        let hints = &view.plan.hints;
        assert_eq!(hints.len(), 2);
        assert_eq!(
            (hints[0].x, hints[0].y, hints[0].label.as_str()),
            (700, 509, "换下")
        );
        assert_eq!(
            (hints[1].x, hints[1].y, hints[1].label.as_str()),
            (436, 759, if stage == 1 { "上场 4" } else { "换回 4" })
        );
        for (key, value) in [
            ("ai", json!("先留钱，不刷新")),
            ("markName", json!("其他人")),
            ("mark", json!({"kind":"deploy","id":"4568","off":"1550"})),
            ("season", json!(18)),
            ("rolling", json!(true)),
            ("round", json!("4-2")),
        ] {
            let mut bad = v.clone();
            bad[key] = value;
            let p = apply(&hub, &db, &f, &mut bad).plan;
            assert!(p.hints.is_empty() && p.board_mark.is_none(), "{key}");
        }
        let mut moved = f.clone();
        moved.pieces[9].slot = Some(5);
        let p = apply(&hub, &db, &moved, &mut v).plan;
        assert!(p.hints.is_empty() && p.board_mark.is_none());
        let mut unknown = f.clone();
        unknown.pieces[8].confidence = 60;
        let p = apply(&hub, &db, &unknown, &mut v).plan;
        assert!(p.hints.is_empty() && p.board_mark.is_none());
        if stage == 3 {
            let mut pending = f.clone();
            pending.missions = scene(2).0.missions;
            let p = apply(&hub, &db, &pending, &mut v).plan;
            assert!(p.hints.is_empty() && p.board_mark.is_none() && p.tactics.change.is_none());
        }
    }
}
#[test]
fn only_the_current_shop_may_preview_then_the_real_bench_may_move() {
    let db = catalog();
    let hub = Hub::default();
    let (mut f, mut msg) = scene(0);
    f.strip.ids[4] = Some("4568".into());
    msg["mark"] = json!({"kind":"shop","id":"4568"});
    msg["ai"] = json!("拿下永恩 · 4 金");
    let v = apply(&hub, &db, &f, &mut msg);
    assert_eq!(
        v.plan.cue,
        Some(mission::Cue::Draw {
            after: Some("1563".into())
        })
    );
    assert_eq!(
        v.plan.progress.unwrap().heading(),
        "史密奇 · 估计还差 1 个羁绊"
    );
    assert_eq!(
        v.plan.focus.offer.unwrap(),
        Offer {
            buy: true,
            slots: 20
        }
    );
    assert!(
        v.plan.step.contains("买后换下吉格斯")
            && v.plan.brief.next.contains("上永恩")
            && v.plan.brief.why.contains("心之钢")
    );
    assert!(v.plan.tactics.change.is_none());
    assert_eq!(v.plan.hints.len(), 1);
    assert_eq!(v.plan.hints[0].label, "买后换下");
    assert_eq!((v.plan.hints[0].x, v.plan.hints[0].y), (700, 509));
    let v = hub.state.lock().unwrap().view.clone();
    let list = marks(&v);
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|m| m.selected));
    assert_eq!(display_log(&v)["boardMark"]["kind"], "shop");
    assert_eq!(display_log(&v)["afterBuy"], "1563");
    assert_eq!(display_log(&v)["ai"], true);
    for invalid in ["先留钱，不刷新", "拿下瑟提 · 1 金", "拿下永恩 · 1 金"] {
        let mut stale = msg.clone();
        stale["ai"] = json!(invalid);
        let view = apply(&hub, &db, &f, &mut stale);
        assert!(view.plan.board_mark.is_none());
        assert!(view.plan.hints.is_empty());
        assert!(marks(&view).iter().all(|m| !m.selected));
    }
    apply(&hub, &db, &f, &mut msg);
    f.strip.ids.fill(None);
    f.strip.ids[1] = Some("1559".into());
    hub.publish((1, 2), (2560, 1440), f.strip.clone(), false, 1200);
    hub.apply_targets(&msg, &db);
    let v = hub.state.lock().unwrap().view.clone();
    assert_eq!(v.plan.step, "瑟提");
    assert!(
        v.plan.cue.is_none()
            && v.plan.board_mark.is_none()
            && v.plan.hints.is_empty()
            && v.plan.brief.why.is_empty()
            && !v.plan.focus.offer.unwrap().buy
    );
    let (mut f, mut msg) = scene(1);
    let v = apply(&hub, &db, &f, &mut msg);
    assert!(matches!(v.plan.cue, Some(mission::Cue::Move { .. })));
    assert!(v.plan.step.contains("备战席 4 · 下吉格斯，上永恩"));
    f.missions.push(Reading {
        id: "7552".into(),
        current: Some(6),
        total: Some(9),
        done: false,
    });
    let old = msg["serial"].as_u64().unwrap();
    assert_ne!(hub.prime(old, &f, None), old);
    hub.apply_targets(&msg, &db);
    assert!(hub.state.lock().unwrap().view.plan.tactics.change.is_none());
    let p = apply(&hub, &db, &f, &mut msg).plan;
    assert!(p.cue.is_none() && p.progress.unwrap().panel && p.step.contains("先别拆"));
    let (f, mut msg) = scene(2);
    let p = apply(&hub, &db, &f, &mut msg).plan;
    assert!(p.cue.is_none() && p.progress.unwrap().heading().contains("等结算"));
    let (mut f, mut msg) = scene(3);
    let p = apply(&hub, &db, &f, &mut msg).plan;
    assert!(
        p.progress.is_none()
            && p.heading.contains("换回原阵")
            && p.step.contains("下永恩，上吉格斯")
    );
    f.missions[0] = Reading {
        id: "7552".into(),
        current: Some(9),
        total: Some(9),
        done: false,
    };
    let hold = apply(&hub, &db, &f, &mut msg).plan;
    assert!(hold.cue.is_none() && hold.tactics.change.is_none());
    f.missions.clear();
    f.pieces[9].slot = Some(2);
    let p = apply(&hub, &db, &f, &mut msg).plan;
    assert!(p.cue.is_none() && p.tactics.change.is_none());
}
#[test]
fn a_full_bench_allows_only_a_verified_instant_merge() {
    let db = catalog();
    let hub = Hub::default();
    let (mut f, mut v) = linked_scene(0);
    v["unlock"] = Value::Null;
    v["missionId"] = Value::Null;
    f.units.push("4568".to_owned());
    for i in 0..9 {
        let mut unit = f.pieces[0].clone();
        unit.x = 253 + 59 * i;
        unit.y = 650;
        unit.slot = Some(i as usize);
        unit.name = (i < 2).then(|| "4568".to_owned());
        f.pieces.push(unit);
    }
    let view = apply(&hub, &db, &f, &mut v);
    assert!(marks(&view)[0].selected && view.plan.focus.offer.unwrap().buy);
    f.pieces[10].confidence = 60;
    let view = apply(&hub, &db, &f, &mut v);
    assert!(!marks(&view)[0].selected && !view.plan.focus.offer.unwrap().buy);
    assert_eq!(view.plan.step, "永恩");
    f.pieces[10].confidence = 99;
    f.pieces[10].slot = Some(0);
    assert!(!marks(&apply(&hub, &db, &f, &mut v))[0].selected);
    f.pieces[10].slot = Some(1);
    f.pieces[10].star = 2;
    assert!(!marks(&apply(&hub, &db, &f, &mut v))[0].selected);
}

#[test]
fn shop_approval_changes_only_the_badge_center() -> anyhow::Result<()> {
    for priority in [false, true] {
        let paint = |selected| -> anyhow::Result<_> {
            let m = Mark {
                center: 500,
                color: if priority { PRIORITY } else { MINT },
                priority,
                selected,
            };
            let mut c = Canvas::new(1536, 48)?;
            paint_shop(&mut c, 2560, 22., &[m]);
            Ok(c.image())
        };
        let normal = paint(false)?;
        let checked = paint(true)?;
        let mut count = 0;
        for (x, y, p) in normal.enumerate_pixels() {
            if p != checked.get_pixel(x, y) {
                // Both the illustrated bag and the verb fit inside one 52px
                // centre plate. No pixel may cross the shop rail into the card.
                assert!(
                    x.abs_diff(768) <= 26 && (1..=31).contains(&y),
                    "badge overflow at {x},{y}"
                );
                count += 1;
            }
        }
        assert!(count > 280, "missing buy label on badge");
    }
    Ok(())
}
#[test]
fn previews_fail_closed_and_the_budget_and_bench_are_native() {
    let db = catalog();
    let hub = Hub::default();
    for (gold, expected) in [
        (None, "核对金币"),
        (Some(1), "还差 3 金"),
        (Some(36), "备战席已满"),
    ] {
        let (mut f, mut msg) = scene(0);
        f.strip.gold = gold;
        if gold == Some(36) {
            for i in 0..9 {
                let mut p = f.pieces[0].clone();
                p.slot = Some(i);
                p.name = None;
                f.pieces.push(p);
            }
        }
        let p = apply(&hub, &db, &f, &mut msg).plan;
        assert!(
            p.step.contains(expected) && !p.step.contains("买后") && !p.focus.offer.unwrap().buy
        );
    }
    for i in 0..7 {
        let (mut f, mut msg) = scene(0);
        match i {
            0 => f.pieces[8].star = 3,
            1 => f.pieces[8].confidence = 42,
            2 => f.economy.level = Some(8),
            3 => msg["unlock"]["board"][8] = json!("1559"),
            4 => f.strip.ids.fill(None),
            5 => msg["targets"][0]["price"] = json!(1),
            _ => msg["season"] = json!(18),
        }
        let p = apply(&hub, &db, &f, &mut msg).plan;
        assert!(
            p.cue.is_none() && p.focus.offer.is_none() && p.tactics.change.is_none(),
            "{i}"
        );
    }
}
#[test]
fn current_deployment_can_also_complete_a_star_goal() {
    let mut db = catalog();
    db["heroes"].as_array_mut().unwrap().extend([
        json!({"id":"4567","name":"亚索","price":4,"unlock":"7级起;6独特星级总数的【真实伤害】或【舞者】弈子。"}),
        json!({"id":"1553","name":"凯隐","price":1,"traits":["心之钢","舞者"]}),
    ]);
    let (mut f, mut msg) = scene(1);
    for (idx, name) in [(0, "4568"), (1, "1553"), (9, "3566")] {
        f.pieces[idx].name = Some(name.into());
        f.units[idx] = name.into();
        f.pieces[idx].star = 2;
    }
    f.pieces.remove(8);
    f.units.remove(8);
    msg["missionId"] = json!("4567");
    msg["unlock"] = json!({"kind":"assist"});
    msg["hud"] = json!({"change":{"add":"3566","slot":4,"off":""}});
    let hub = Hub::default();
    let p = apply(&hub, &db, &f, &mut msg).plan;
    assert_eq!(p.progress.unwrap().heading(), "亚索 · 估计还差 2 星");
    assert!(p.step.contains("上佛耶戈补空位") && p.brief.why.contains("6 星"));
    f.pieces[8].star = 1;
    let weak = apply(&hub, &db, &f, &mut msg).plan;
    assert!(weak.cue.is_none() && weak.tactics.change.is_none());
    f.pieces[8].star = 2;
    msg["hud"] = Value::Null;
    assert!(apply(&hub, &db, &f, &mut msg).plan.cue.is_none());
}
#[test]
fn fast_shop_drops_an_obsolete_gap_and_updates_gold_before_the_next_full_read() {
    let mut db = catalog();
    db["heroes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"5560","name":"派克","price":5,
        "unlock":"7级起;战斗结束时拥有85或更多金币。"}));
    let (mut f, mut msg) = scene(2);
    let hub = Hub::default();
    msg["missionId"] = json!("5560");
    let p = apply(&hub, &db, &f, &mut msg).plan;
    assert_eq!(p.progress.unwrap().heading(), "派克 · 还差 49 金");
    for (gold, on_shelf, expected) in [
        (Some(80), false, Some(80)),
        (None, false, None),
        (Some(80), true, None),
    ] {
        apply(&hub, &db, &f, &mut msg);
        let mut strip = f.strip.clone();
        strip.gold = gold;
        if on_shelf {
            strip.ids[4] = Some("5560".into());
        }
        hub.publish((1, 2), (2560, 1440), strip, false, 1200);
        assert_eq!(
            hub.state
                .lock()
                .unwrap()
                .view
                .plan
                .progress
                .as_ref()
                .map(|m| m.value),
            expected
        );
    }
    f.strip.ids[4] = Some("7552".into());
    msg["missionId"] = json!("7552");
    assert!(apply(&hub, &db, &f, &mut msg).plan.progress.is_none());
}
#[test]
fn one_full_counter_does_not_complete_a_two_part_task() {
    let mut db = catalog();
    db["heroes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"7550","name":"纳什男爵",
        "unlock":"集齐全部5个男爵乐团成员。;使用你最强大的那个【玛尔扎哈】造成60000伤害。"}));
    let (mut f, mut msg) = scene(2);
    let hub = Hub::default();
    msg["missionId"] = json!("7550");
    for (n, total, label) in [
        (4, 5, "还差 1 人"),
        (5, 5, "核对另一项"),
        (45000, 60000, "还差 15000 伤害"),
    ] {
        f.missions[0] = Reading {
            id: "7550".into(),
            current: Some(n),
            total: Some(total),
            done: false,
        };
        let p = apply(&hub, &db, &f, &mut msg).plan;
        assert!(p.progress.unwrap().heading().contains(label));
    }
}
#[test]
fn resizing_discards_the_old_glass_sample_even_if_it_arrives_late() {
    let (f, mut msg) = scene(1);
    let hub = Hub::default();
    apply(&hub, &catalog(), &f, &mut msg);
    let serial = msg["serial"].as_u64().unwrap();
    let pixels = crate::capture::Pixels {
        data: &vec![0; 1280 * 720 * 4],
        width: 1280,
        height: 720,
        stride: 1280 * 4,
        bgra: false,
    };
    let original = hub.sample(&pixels).unwrap();
    let apply_sample = |sample: Frost| {
        assert_eq!(hub.prime(serial, &f, Some(sample)), serial);
        hub.state.lock().unwrap().view.frost.is_some()
    };
    assert!(apply_sample(original.clone()));
    assert!(!hub.configure(&json!({"enabled":true,"windowScale":150})));
    assert!(hub.state.lock().unwrap().view.frost.is_none());
    assert!(!apply_sample(original));
    assert!(apply_sample(hub.sample(&pixels).unwrap()));
}
#[test]
fn window_zoom_scales_both_modes_and_preserves_the_active_plan() -> anyhow::Result<()> {
    let (f, mut msg) = scene(1);
    let hub = Hub::default();
    let mut v = apply(&hub, &catalog(), &f, &mut msg);
    let mut art = wing::Art::default();
    for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
        v.width = w as usize;
        v.height = h as usize;
        for detailed in [false, true] {
            v.detailed = detailed;
            v.zoom = glass::Zoom::default();
            let original = capture(&v, &mut art, w, h)?;
            for percent in [50, 91, 123, 150] {
                v.zoom = glass::Zoom::percent(percent);
                let image = capture(&v, &mut art, w, h)?;
                let expected = |n: u32| (n as f32 * percent as f32 / 100.).round() as u32;
                assert!(image.width().abs_diff(expected(original.width())) <= 1);
                assert!(image.height().abs_diff(expected(original.height())) <= 1);
                assert_eq!(image.get_pixel(0, 0)[3], 0);
                assert!(image
                    .enumerate_pixels()
                    .any(|(x, _, p)| x > image.width() / 5 && p[1] > 170));
            }
        }
    }
    for (percent, actual) in [(0, 50), (74, 74), (100, 100), (160, 150)] {
        assert!(!hub.configure(&json!({"enabled":true,"windowScale":percent})));
        let s = hub.state.lock().unwrap();
        assert_eq!(s.view.zoom, glass::Zoom::percent(actual));
        assert_eq!(s.serial, msg["serial"]);
        assert_eq!(s.view.plan, v.plan);
    }
    Ok(())
}
#[test]
#[ignore = "requires the local season icon cache"]
fn preview_mission_steps() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    canvas::register_fonts(|name| std::fs::read(root.join("ui").join(name)).ok());
    preview(
        &root.join(".work/sync-test/img"),
        &root.join(".work/temp/hud-missions.png"),
    )?;
    let plans = (0..4)
        .map(|stage| linked_scene(stage).1)
        .collect::<Vec<_>>();
    linked_preview(
        &root.join(".work/sync-test/img"),
        &root.join(".work/temp/hud-linked.png"),
        &plans,
    )?;
    // Use real portrait bitmaps and hit areas at the selected window size.
    let mut art = wing::Art::new(root.join(".work/sync-test/img"));
    let hub = Hub::default();
    let mut sheet = image::RgbaImage::from_pixel(1260, 492, image::Rgba([24, 28, 34, 255]));
    let mut y = 6;
    for (percent, title, size) in [
        (50, "50%", (201, 53)),
        (100, "100%（默认）", (401, 106)),
        (150, "150%", (602, 158)),
    ] {
        let mut caption = Canvas::new(380, 34)?;
        caption.write(
            &label(title, 16., Face::Body, 360.),
            0.,
            17.,
            if percent == 100 { MINT } else { 0xcad2df },
        );
        image::imageops::overlay(&mut sheet, &caption.image(), 22, y);
        for stage in 0..2 {
            let (f, mut msg) = scene(stage);
            let mut v = apply(&hub, &catalog(), &f, &mut msg);
            v.zoom = glass::Zoom::percent(percent);
            let img = capture(&v, &mut art, 2560, 1440)?;
            assert_eq!(img.dimensions(), size);
            assert_eq!(art.spots.len(), stage + 1);
            for s in &art.spots {
                assert!(s.contains(s.x, s.y));
                assert!(s.x - s.radius >= 0 && s.x + s.radius < size.0 as i32);
                assert!(s.y - s.radius >= 0 && s.y + s.radius < size.1 as i32);
            }
            image::imageops::overlay(&mut sheet, &img, 12 + stage as i64 * 620, y + 33);
        }
        y += i64::from(size.1) + 52;
    }
    sheet.save(root.join(".work/temp/hud-sizes.png"))?;
    Ok(())
}
