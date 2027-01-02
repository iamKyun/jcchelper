//! Exercise the real publication/prime/plan order, including fast-only updates.
use super::*;
use crate::{
    board_mark::BoardMark,
    data::list,
    reader::{pieces::Piece, Frame},
};
use serde_json::json;

// No inferred inventory or shop is needed to test a hypothetical merge.
pub(crate) fn replay_merges(
    pieces: &[Piece],
) -> std::collections::BTreeMap<String, crate::merge::Merge> {
    let frame = Frame {
        units: pieces.iter().filter_map(|p| p.name.clone()).collect(),
        pieces: pieces.to_vec(),
        ..Frame::default()
    };
    let board = tactics::Board::read(&frame);
    frame
        .units
        .into_iter()
        .filter_map(|id| board.merge(&id).map(|star| (id, star)))
        .collect()
}

pub(super) fn board_fixture(source: &Value, r: &Value) -> (Frame, Value) {
    let heroes = list(&source["heroes"])
        .iter()
        .map(|h| json!({"id":h[0],"name":h[1],"price":h[2],"traits":h[4]}))
        .collect::<Vec<_>>();
    let traits = source["tiers"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, n)| json!({"name":k,"numList":n}))
        .collect::<Vec<_>>();
    let db = json!({"set":source["set"],"heroes":heroes,"traits":traits,"hex":{"30009":"投资++"}});
    let mut f = Frame {
        matched: true,
        round: Some(r["round"].as_str().unwrap().into()),
        ..Frame::default()
    };
    let number = |key: &str| r[key].as_u64().map(|n| n as u16);
    f.economy.level = number("level");
    f.economy.timer = number("timer");
    f.economy.hp = number("hp");
    f.economy.xp = serde_json::from_value(r["xp"].clone()).unwrap();
    f.economy.gold = number("gold");
    f.strip.gold = f.economy.gold;
    f.strip.pc = true;
    for (i, p) in list(&r["field"])
        .iter()
        .chain(list(&r["bench"]))
        .enumerate()
    {
        let id = p[0].as_str().unwrap().to_owned();
        let slot = p.get(2).and_then(|n| n.as_u64()).map(|n| n as usize - 1);
        let (x, y) = slot
            .map(|s| (260 + 55 * s as i32, 740))
            .unwrap_or_else(|| BoardMark::cell(1 + (i / 7) as u8, 1 + (i % 7) as u8).unwrap());
        if !f.units.contains(&id) {
            f.units.push(id.clone());
        }
        f.pieces.push(Piece {
            name: Some(id),
            x: x as u16,
            y: (y - 109) as u16,
            slot,
            star: p[1].as_u64().unwrap() as u8,
            confidence: 97,
            preview: String::new(),
            feature: Vec::new(),
            recovered: false,
            contour_only: false,
            overlap: false,
        });
    }
    (f, db)
}

fn scene(which: &str) -> (Hub, Frame, Value, Value) {
    let source: Value = serde_json::from_str(include_str!("../../../tests/rounds.json")).unwrap();
    let r = &source["rounds"][which];
    let (mut f, db) = board_fixture(&source, r);
    f.strip.ids = ["1558", "1551", "3558", "3555", "3563"].map(|s| Some(s.into()));
    let mut raw = json!({"season":source["set"],"round":r["round"],"title":"本局","heading":"本局",
        "rollScope":"test-locked","watchIds":["4569"],
        "targets":[{"id":"4569","name":"约里克","price":4,"priority":true,"recruit":true}],
        "hud":{"pace":{"kind":"roll","id":"4569","max":2,"keep":54,"star":2}}});
    if which == "level" {
        raw["nextFill"] = json!({"id":"5557","level":9,"slot":4,"star":1,"row":3,"col":5});
        raw["hud"] = json!({"pace":{"kind":"level","level":9,"at":48,"now":true,"fill":"5557","seek":"","when":0}});
    }
    let hub = Hub::default();
    hub.configure(&json!({"enabled":true,"cueSounds":true,"fast":true}));
    (hub, f, db, raw)
}

fn view(hub: &Hub) -> View {
    hub.state.lock().unwrap().view.clone()
}
fn publish(hub: &Hub, strip: &Strip) -> u64 {
    hub.publish((1, 2), (2560, 1440), strip.clone(), false, 25_000)
}
pub(super) fn full(hub: &Hub, f: &Frame, db: &Value, raw: &mut Value) -> View {
    let serial = hub.prime(publish(hub, &f.strip), f, None);
    raw["serial"] = json!(serial);
    hub.apply_targets(raw, db);
    view(hub)
}
fn probe(hub: &Hub, strip: &Strip) -> View {
    let serial = publish(hub, strip);
    let v = view(hub);
    let mut s = hub.state.lock().unwrap();
    assert!(s.take_cue(serial, &v, true, Instant::now()).is_none());
    assert!(v.plan.board_mark.is_none() && v.plan.tactics.pace.is_none());
    v
}

fn low_pair() -> (Hub, Frame, Value, Value) {
    let (hub, mut f, mut db, mut raw) = scene("pair");
    db["hex"]["1003"] = json!("花到上头");
    f.economy.hp = Some(13);
    f.economy.gold = Some(12);
    f.strip.gold = Some(12);
    f.strip.ids = [None, None, None, None, None];
    f.strip.empty = [true; 5];
    f.shop_complete = Some(true);
    raw["manual"] = json!(false);
    raw["rollHold"] = json!(false);
    raw["hud"]["pace"] =
        json!({"kind":"roll","id":"4569","max":3,"keep":6,"star":2,"pairReserve":"4558"});
    raw["targets"].as_array_mut().unwrap().push(json!(
        {"id":"4558","name":"凯尔","price":4,"priority":false,"recruit":false}
    ));
    (hub, f, db, raw)
}

#[test]
fn low_pair_crosses_ten_once_and_keeps_the_original_six_gold_stop() {
    let (hub, mut f, db, mut raw) = low_pair();
    for (gold, max) in [(12, 3), (10, 2), (8, 1)] {
        f.economy.gold = Some(gold);
        f.strip.gold = Some(gold);
        raw["hud"]["pace"]["max"] = json!(max);
        if gold < 10 {
            raw["hud"]["pace"]
                .as_object_mut()
                .unwrap()
                .remove("pairReserve");
        }
        let v = full(&hub, &f, &db, &mut raw);
        assert!(
            matches!(v.plan.tactics.pace, Some(tactics::Pace::Roll{max:n,keep:6,..}) if n == max)
        );
        assert_eq!(v.plan.pair_reserve, (gold >= 10).then_some(4));
        assert_eq!(v.plan.banner, "找 1 张约里克 · 预留 4 金");
        assert!(display_log(&v)["tactics"]["pace"]
            .get("pairReserve")
            .is_none());
    }
    f.economy.gold = Some(6);
    f.strip.gold = Some(6);
    assert_eq!(probe(&hub, &f.strip).plan.step, "停 D · 保留 6 金");
    raw["hud"]["pace"] = json!({"kind":"done","id":"4569"});
    raw["rollStop"] = json!({"id":"4569","keep":6});
    assert_eq!(
        full(&hub, &f, &db, &mut raw).plan.banner,
        "停手线 6 金 · 预留 4 金"
    );
    f.strip.ids[2] = Some("4569".into());
    f.strip.empty[2] = false;
    let hit = probe(&hub, &f.strip);
    assert!(hit.plan.focus.offer.unwrap().buy);
    assert_eq!(hit.plan.banner, "停 D · 买后余 2 金");
}

#[test]
fn low_pair_reserve_uses_the_higher_price_without_buying_the_carry() {
    let (hub, mut f, db, mut raw) = low_pair();
    raw["targets"][1] = json!({"id":"5557","name":"莫德凯撒","price":5,"recruit":false});
    raw["hud"]["pace"]["pairReserve"] = json!("5557");
    f.economy.gold = Some(10);
    f.strip.gold = Some(10);
    raw["hud"]["pace"]["keep"] = json!(4);
    assert!(full(&hub, &f, &db, &mut raw).plan.tactics.pace.is_none());
    raw["hud"]["pace"]["keep"] = json!(6);
    raw["hud"]["pace"]["max"] = json!(2);
    let v = full(&hub, &f, &db, &mut raw);
    assert_eq!(v.plan.pair_reserve, Some(5));
    assert_eq!(v.plan.banner, "找 1 张约里克 · 预留 5 金");
    f.strip.gold = Some(8);
    assert_eq!(probe(&hub, &f.strip).plan.step, "见牌即停 · 预留 5 金");
    f.strip.ids[1] = Some("5557".into());
    f.strip.empty[1] = false;
    let carry = probe(&hub, &f.strip);
    assert!(!carry.plan.focus.offer.is_some_and(|o| o.buy));
    f.strip.ids[0] = Some("4569".into());
    f.strip.empty[0] = false;
    let target = probe(&hub, &f.strip);
    assert_eq!(target.plan.banner, "停 D · 买后余 4 金");
    assert_eq!(target.plan.focus.portrait, "4569");
}

#[test]
fn low_pair_never_bypasses_a_previous_stop_even_without_fast_reading() {
    for fast in [true, false] {
        let (hub, mut f, db, mut raw) = low_pair();
        hub.configure(&json!({"enabled":true,"fast":fast}));
        let v = full(&hub, &f, &db, &mut raw);
        assert!(v.plan.tactics.pace.is_some());
        f.strip.ids[0] = Some("2550".into());
        f.strip.empty[0] = false;
        f.strip.gold = Some(10);
        f.economy.gold = Some(10);
        // A rejected reply must not clear the previous verified restriction.
        raw["hud"]["pace"]["pairReserve"] = json!("999999");
        assert!(full(&hub, &f, &db, &mut raw).plan.tactics.pace.is_none());
        raw["hud"]["pace"]["pairReserve"] = json!("4558");
        raw["hud"]["pace"]["keep"] = json!(4);
        assert!(full(&hub, &f, &db, &mut raw).plan.tactics.pace.is_none());
        raw["hud"]["pace"]["keep"] = json!(6);
        raw["hud"]["pace"]["max"] = json!(2);
        assert!(full(&hub, &f, &db, &mut raw).plan.tactics.pace.is_some());
        f.economy.gold = Some(6);
        f.strip.gold = Some(6);
        publish(&hub, &f.strip);
        f.economy.gold = Some(10);
        f.strip.gold = Some(10);
        assert!(full(&hub, &f, &db, &mut raw).plan.tactics.pace.is_none());
        f.round = Some("5-3".into());
        raw["round"] = json!("5-3");
        assert!(full(&hub, &f, &db, &mut raw).plan.tactics.pace.is_some());
    }
}

#[test]
fn only_a_fully_verified_field_pair_can_spend_the_first_interest_tier() {
    for case in [
        "legacy",
        "unknown",
        "weak",
        "recovered",
        "timer",
        "manual",
        "xp",
        "empty",
        "shop",
        "priority",
        "unknown_card",
        "bench",
        "extra",
        "one_star",
        "two_on_bench",
        "two_on_field",
        "conflicting_slot",
        "hp",
        "dead",
        "gold",
        "carry",
        "price",
        "wrong_target",
        "level",
        "mission",
        "transfer",
        "investment",
        "icon",
        "no_interest",
        "window",
        "scope",
        "round",
        "swap",
        "stabilize",
        "gear",
        "full",
        "season",
    ] {
        let (hub, mut f, mut db, mut raw) = low_pair();
        match case {
            "legacy" => {
                raw["hud"]["pace"]
                    .as_object_mut()
                    .unwrap()
                    .remove("pairReserve");
            }
            "unknown" => f.pieces[0].name = None,
            "weak" => f.pieces.last_mut().unwrap().confidence = 81,
            "recovered" => f.pieces[2].recovered = true,
            "timer" => f.economy.timer = Some(8),
            "manual" => raw["manual"] = json!(true),
            "xp" => f.economy.level_held = true,
            "empty" => f.strip.empty[2] = false,
            "shop" | "priority" | "unknown_card" => {
                let id = match case {
                    "shop" => "4569",
                    "priority" => "4559",
                    _ => "78787",
                };
                f.strip.ids[2] = Some(id.into());
                f.strip.empty[2] = false;
                raw["targets"].as_array_mut().unwrap().push(json!(
                    {"id":"4559","name":"蕾欧娜","price":4,"priority":true,"recruit":false}
                ));
            }
            "bench" => {
                f.pieces.pop();
            }
            "extra" | "conflicting_slot" => {
                let mut copy = f.pieces.last().unwrap().clone();
                if case == "extra" {
                    copy.slot = Some(6);
                }
                f.pieces.push(copy);
            }
            "one_star" => f.pieces.last_mut().unwrap().star = 2,
            "two_on_bench" => f.pieces[1].slot = Some(6),
            "two_on_field" => f.pieces.last_mut().unwrap().slot = None,
            "hp" => f.economy.hp = Some(36),
            "dead" => f.economy.hp = Some(0),
            "gold" => f.economy.gold = Some(10),
            "carry" => raw["hud"]["pace"]["pairReserve"] = json!("5557"),
            "price" => raw["targets"][1]["price"] = json!(1),
            "wrong_target" => raw["targets"][0]["price"] = json!(3),
            "level" => f.economy.level = Some(5),
            "mission" => raw["missionId"] = json!("7552"),
            "transfer" => raw["transfer"] = json!(true),
            "investment" => raw["augments"] = json!(["30009"]),
            "icon" => f.augment_icons = vec![vec!["20009".into(), "30009".into()]],
            "no_interest" => raw["augments"] = json!(["1003"]),
            "window" => raw["rolling"] = json!(true),
            "scope" => raw["rollScope"] = Value::Null,
            "round" => raw["round"] = json!("5-3"),
            "swap" => raw["rollHold"] = json!(true),
            "stabilize" => raw["hud"]["pace"]["stabilize"] = json!(true),
            "gear" => raw["hud"]["gear"] = json!([{"item":"2010","to":"4558","mode":"give"}]),
            "full" => f.shop_complete = Some(false),
            "season" => db["set"] = json!(18),
            _ => unreachable!(),
        }
        let v = full(&hub, &f, &db, &mut raw);
        assert!(v.plan.tactics.pace.is_none(), "{case}");
        assert!(hub.state.lock().unwrap().roll.is_none(), "{case}");
    }
}

#[test]
fn rapid_duplicate_offer_can_only_spend_the_reserved_four_once() {
    let (hub, mut f, db, mut raw) = scene("pair");
    let start = full(&hub, &f, &db, &mut raw);
    assert_eq!(start.plan.banner, "找 1 张约里克 · 预留 4 金");
    assert!(matches!(
        start.plan.tactics.pace,
        Some(tactics::Pace::Roll {
            max: 2,
            keep: 54,
            ..
        })
    ));
    f.strip.ids.swap(0, 1);
    f.strip.gold = Some(56);
    let first = probe(&hub, &f.strip);
    assert_eq!(first.plan.banner, "找约里克 · 54 金停");
    assert_eq!(first.plan.step, "见牌即停 · 预留 4 金");
    hub.await_board(&f);
    f.strip.gold = Some(54);
    for i in [2, 4] {
        f.strip.ids[i] = Some("4569".into());
    }
    let hit = probe(&hub, &f.strip);
    assert_eq!(
        hit.plan.focus.offer,
        Some(Offer {
            slots: 0b10100,
            buy: true
        })
    );
    assert_eq!(hit.plan.banner, "停 D · 买后余 50 金");
    assert_eq!(hit.plan.step, "拿第 3 格约里克");
    assert_eq!(marks(&hit).len(), 2);
    hub.apply_targets(&raw, &db);
    assert_eq!(view(&hub), hit, "late response must be discarded");
    f.strip.ids[2] = None;
    f.strip.empty[2] = true;
    f.strip.gold = Some(50);
    let pending = probe(&hub, &f.strip);
    assert!(pending.plan.pending_shop && pending.plan.focus.offer.is_none());
    assert!(marks(&pending).is_empty());
    assert!(list(&display_log(&pending)["marked"]).is_empty());
    raw["rolling"] = json!(true);
    assert!(full(&hub, &f, &db, &mut raw).plan.pending_shop);
    f.pieces.pop();
    f.pieces[1].star = 2;
    hub.prime(publish(&hub, &f.strip), &f, None);
    assert!(hub.state.lock().unwrap().roll.is_none());
    assert!(view(&hub).plan.targets.is_empty());
}

#[test]
fn merged_holdings_retire_the_other_copy_even_when_a_newer_shop_overtakes() {
    for overtaken in [false, true] {
        let (hub, mut f, db, mut raw) = scene("pair");
        full(&hub, &f, &db, &mut raw);
        let focus = hub.focus_epoch();
        let viewport = (2560, 1440).into();
        for i in [2, 4] {
            f.strip.ids[i] = Some("4569".into());
        }
        assert_eq!(
            hub.publish_probe(focus, (1, 2), viewport, f.strip.clone(), 25_000, None),
            Some(false)
        );
        assert_eq!(marks(&view(&hub)).len(), 2);

        f.strip.ids[2] = None;
        f.strip.empty[2] = true;
        f.strip.gold = Some(50);
        f.economy.gold = Some(50);
        f.pieces.pop();
        f.pieces[1].star = 2;
        if overtaken {
            hub.await_board(&f);
            f.strip.ids.swap(0, 1);
            hub.publish_probe(focus, (1, 2), viewport, f.strip.clone(), 25_000, None)
                .unwrap();
        } else {
            hub.publish_board(focus, (1, 2), viewport, &f, None, 25_000, None)
                .unwrap();
        }
        let after = view(&hub);
        assert_eq!(after.strip.ids[4].as_deref(), Some("4569"));
        assert!(after.plan.focus.offer.is_none() && marks(&after).is_empty());
        hub.apply_targets(&raw, &db);
        assert_eq!(view(&hub), after);
        let mut s = hub.state.lock().unwrap();
        let serial = s.serial;
        assert!(s.roll.is_none() && s.take_cue(serial, &after, true, Instant::now()).is_none());
    }
}

#[test]
fn unmet_augment_replaces_the_active_shop_window_and_stays_silent() {
    let (hub, mut f, db, mut prior) = scene("pair");
    full(&hub, &f, &db, &mut prior);
    assert!(hub.state.lock().unwrap().roll.is_some());
    f.strip.ids[1] = Some("4569".into());
    assert_eq!(marks(&probe(&hub, &f.strip)).len(), 1);
    let serial = hub.prime(publish(&hub, &f.strip), &f, None);
    let pending = json!({
        "serial":serial, "season":19, "round":f.round, "heading":"核对阵容强化",
        "step":"待核对强化 · 他是电 他是光", "targets":[], "hints":[],
        "fieldMarks":false, "rollHold":true, "brief":{"phase":"待核对"}
    });
    hub.receive_targets(&pending, &db);
    let v = view(&hub);
    assert_eq!(v.plan.step, pending["step"].as_str().unwrap());
    assert!(v.plan.watch_ids.is_empty() && marks(&v).is_empty());
    assert!(v.plan.board_mark.is_none() && v.plan.tactics.pace.is_none());
    assert!(v.plan.focus.offer.is_none());
    {
        let mut state = hub.state.lock().unwrap();
        assert!(state.roll.is_none());
        assert!(state.take_cue(serial, &v, true, Instant::now()).is_none());
    }
    f.strip.ids[4] = Some("4569".into());
    let changed = probe(&hub, &f.strip);
    assert!(marks(&changed).is_empty() && changed.plan.focus.offer.is_none());
}

#[test]
fn unmet_augment_withdraws_only_the_watch_list_inherited_by_the_quick_strip() {
    let (hub, mut f, db, mut prior) = scene("pair");
    prior["targetOrder"] = json!(7);
    full(&hub, &f, &db, &mut prior);
    let mut withdrawn = json!({
        "serial":prior["serial"], "targetOrder":6, "round":f.round, "waitingForHex":true,
        "heading":"不采纳旧画面内容", "step":"不要沿用", "targets":prior["targets"]
    });
    // A late cancellation on the same board may not erase a later selection.
    hub.receive_targets(&withdrawn, &db);
    assert!(hub.state.lock().unwrap().roll.is_some());
    f.strip.ids[1] = Some("4569".into());
    assert_eq!(marks(&probe(&hub, &f.strip)).len(), 1);
    hub.receive_targets(&withdrawn, &db);
    assert_eq!(marks(&view(&hub)).len(), 1);
    withdrawn["targetOrder"] = json!(8);
    withdrawn["round"] = json!("2-1");
    hub.receive_targets(&withdrawn, &db);
    assert_eq!(marks(&view(&hub)).len(), 1);
    withdrawn["round"] = json!(f.round);
    hub.receive_targets(&withdrawn, &db);
    let v = view(&hub);
    assert!(marks(&v).is_empty() && hub.state.lock().unwrap().roll.is_none());
    assert!(v.plan.step.is_empty() && v.plan.targets.is_empty() && v.plan.watch_ids.is_empty());
    assert_eq!(v.plan.heading, "核对阵容中");
    assert!(v.plan.suppress_markers);
    // A fresh board grants the new direction its own watch list. Neither the
    // previous withdrawal nor its late reply can revoke or restore targets.
    f.strip.ids[1] = Some("1551".into());
    prior["targetOrder"] = json!(9);
    full(&hub, &f, &db, &mut prior);
    assert_ne!(prior["serial"], withdrawn["serial"]);
    assert!(hub.state.lock().unwrap().roll.is_some());
    f.strip.ids[1] = Some("4569".into());
    assert_eq!(marks(&probe(&hub, &f.strip)).len(), 1);
    hub.receive_targets(&withdrawn, &db);
    assert_eq!(marks(&view(&hub)).len(), 1);
}

#[test]
fn disabling_quick_reads_withdraws_pending_badges_instead_of_relighting_them() {
    let (hub, mut f, db, mut raw) = scene("pair");
    full(&hub, &f, &db, &mut raw);
    for i in [1, 3] {
        f.strip.ids[i] = Some("4569".into());
    }
    assert_eq!(marks(&probe(&hub, &f.strip)).len(), 2);
    f.strip.ids[1] = None;
    assert!(probe(&hub, &f.strip).plan.pending_shop);
    for fast in [false, true] {
        hub.configure(&json!({"enabled":true,"fast":fast,"cueSounds":true}));
        let v = view(&hub);
        assert!(marks(&v).is_empty() && v.plan.focus.offer.is_none());
        assert!(v.plan.watch_ids.is_empty());
        let mut s = hub.state.lock().unwrap();
        let serial = s.serial;
        assert!(s.take_cue(serial, &v, true, Instant::now()).is_none());
    }
}

#[test]
fn normal_read_drops_only_the_obsolete_pair_when_other_targets_remain() {
    for merged in [true, false] {
        let (hub, mut f, db, mut raw) = scene("pair");
        hub.configure(&json!({"enabled":true,"fast":false,"cueSounds":true}));
        raw["watchIds"] = json!(["4569", "4559"]);
        raw["watch"] = json!("约里克、蕾欧娜");
        raw["targets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"4559","name":"蕾欧娜","priority":true,"price":4,"recruit":true}));
        full(&hub, &f, &db, &mut raw);
        f.strip.ids[1] = Some("4559".into());
        f.strip.ids[3] = Some("4569".into());
        if merged {
            f.pieces.pop();
            f.pieces[1].star = 2;
        } else {
            // A new one-star on the bench is neither a merge nor a reason
            // to remove this pair from the watch list.
            f.units.push("4559".into());
            f.pieces.push(Piece {
                name: Some("4559".into()),
                slot: Some(5),
                ..f.pieces.last().unwrap().clone()
            });
        }
        hub.publish_board(
            hub.focus_epoch(),
            (1, 2),
            (2560, 1440).into(),
            &f,
            None,
            25_000,
            None,
        )
        .unwrap();
        let v = view(&hub);
        assert_eq!(marks(&v).len(), if merged { 1 } else { 2 });
        assert_eq!(v.plan.watch_ids.contains(&"4569".to_string()), !merged);
        assert!(v.plan.watch_ids.contains(&"4559".to_string()));
        assert!(v.plan.focus.offer.is_none());
        if merged {
            assert!(!v.plan.watch.contains("约里克"));
        }
    }
}

#[test]
fn multi_slot_changes_request_one_recheck_without_inferring_a_purchase() {
    let (hub, mut f, db, mut raw) = scene("pair");
    full(&hub, &f, &db, &mut raw);
    let focus = hub.focus_epoch();
    let publish = |shop: &Strip| {
        hub.publish_probe(
            focus,
            (1, 2),
            (2560, 1440).into(),
            shop.clone(),
            25_000,
            None,
        )
    };
    f.strip.ids[3] = Some("4569".into());
    assert_eq!(publish(&f.strip), Some(false));
    f.strip.ids.swap(0, 3);
    f.strip.gold = Some(54);
    assert_eq!(publish(&f.strip), Some(true));
    f.strip.ids.swap(0, 1);
    assert_eq!(publish(&f.strip), Some(false));
    let held = view(&hub);
    assert!(held.plan.pending_shop && held.plan.focus.offer.is_none());
    assert!(marks(&held).is_empty());
    // A slow read that crosses the closing timer and loses to the next
    // probe does not establish whether the player bought a duplicate.
    f.economy.timer = Some(3);
    hub.await_board(&f);
    f.strip.ids.swap(0, 1);
    assert_eq!(publish(&f.strip), Some(false));
    let after = view(&hub);
    assert!(marks(&after).is_empty() && after.plan.focus.offer.is_none());
}

#[test]
fn a_label_reappearing_alone_cannot_resume_a_buy_before_a_full_read() {
    let (hub, mut f, db, mut raw) = scene("pair");
    full(&hub, &f, &db, &mut raw);
    f.strip.ids[1] = Some("4569".into());
    assert!(probe(&hub, &f.strip).plan.focus.offer.unwrap().buy);
    f.strip.ids[1] = None;
    assert!(probe(&hub, &f.strip).plan.pending_shop);
    f.strip.ids[1] = Some("4569".into());
    assert!(probe(&hub, &f.strip).plan.pending_shop);
    raw["rolling"] = json!(true);
    let restored = full(&hub, &f, &db, &mut raw);
    assert!(restored.plan.focus.offer.unwrap().buy);
    assert!(!restored.plan.pending_shop);
}

#[test]
fn partial_shop_and_wallet_never_count_as_a_paid_refresh() {
    let (hub, mut f, db, mut raw) = scene("pair");
    full(&hub, &f, &db, &mut raw);
    f.strip.ids[3] = None;
    assert!(probe(&hub, &f.strip).plan.step.contains("商店待核对"));
    f.strip.empty[3] = true;
    f.strip.gold = None;
    assert!(probe(&hub, &f.strip).plan.step.contains("金币待核对"));
    f.strip.gold = Some(54);
    let stopped = probe(&hub, &f.strip);
    assert_eq!(stopped.plan.step, "停 D · 保留 54 金");
    raw["hud"]["pace"] = json!({"kind":"done","id":"4569"});
    raw["rollStop"] = json!({"id":"4569","keep":54});
    assert!(full(&hub, &f, &db, &mut raw).plan.banner.contains("54 金"));
    f.strip.gold = Some(58);
    assert_eq!(probe(&hub, &f.strip).plan.step, "停 D · 当前 58 金");
    f.strip.ids[4] = Some("4569".into());
    f.strip.gold = Some(53);
    assert_eq!(
        probe(&hub, &f.strip).plan.focus.offer,
        Some(Offer {
            slots: 16,
            buy: false
        })
    );
}

#[test]
fn unknown_shop_or_unverified_pair_cannot_start_a_run() {
    for case in ["missing", "pair", "early", "price", "held", "late"] {
        let (hub, mut f, db, mut raw) = scene("pair");
        match case {
            "missing" => f.strip.ids[1] = None,
            "pair" => f.pieces.last_mut().unwrap().confidence = 17,
            "early" => f.economy.timer = Some(3),
            "price" => raw["targets"][0]["price"] = json!(3),
            "held" => f.economy.level_held = true,
            "late" => raw["rollHold"] = json!(true),
            _ => unreachable!(),
        }
        let v = full(&hub, &f, &db, &mut raw);
        assert!(hub.state.lock().unwrap().roll.is_none(), "{case}");
        assert!(v.plan.tactics.pace.is_none(), "{case}");
        f.strip.ids[0] = Some("4569".into());
        assert!(
            !probe(&hub, &f.strip).plan.focus.offer.unwrap().buy,
            "{case}"
        );
    }
}

#[test]
fn same_round_never_lowers_the_stop_and_new_evidence_invalidates_the_window() {
    for case in [
        "scope", "timer", "round", "hp", "position", "view", "replay", "augments",
    ] {
        let (hub, mut f, db, mut raw) = scene("pair");
        f.strip.gold = Some(62);
        raw["hud"]["pace"]["keep"] = json!(58);
        full(&hub, &f, &db, &mut raw);
        raw["hud"]["pace"]["keep"] = json!(54);
        raw["hud"]["pace"]["max"] = json!(4);
        let lower = full(&hub, &f, &db, &mut raw);
        assert!(lower.plan.tactics.pace.is_none() && lower.plan.banner.contains("58 金"));
        match case {
            "scope" => {
                raw["rollScope"] = json!("other");
                raw["rolling"] = json!(true);
                full(&hub, &f, &db, &mut raw);
            }
            "view" => {
                hub.publish((1, 2), (1920, 1080), f.strip.clone(), false, 25000);
            }
            key => {
                match key {
                    "timer" => f.economy.timer = Some(3),
                    "round" => f.round = Some("5-3".into()),
                    "hp" => f.economy.hp = Some(32),
                    "position" => f.pieces[0].x += 49,
                    "replay" => f.replay = true,
                    "augments" => f.picked.push("30009".into()),
                    _ => unreachable!(),
                }
                hub.await_board(&f);
            }
        }
        assert!(hub.state.lock().unwrap().roll.is_none(), "{case}");
        assert!(view(&hub).plan.banner.is_empty(), "{case}");
    }
}

#[test]
fn investment_and_other_cards_cannot_spend_the_target_reserve() {
    let (hub, mut f, db, mut raw) = scene("pair");
    f.strip.gold = Some(88);
    raw["augments"] = json!(["30009"]);
    raw["hud"]["pace"]["keep"] = json!(84);
    raw["targets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"4559","name":"蕾欧娜","priority":true,"price":4,"recruit":true}));
    full(&hub, &f, &db, &mut raw);
    f.strip.ids[2] = Some("4559".into());
    f.strip.gold = Some(84);
    assert!(!probe(&hub, &f.strip).plan.focus.offer.unwrap().buy);
    f.strip.ids[3] = Some("4569".into());
    let bought = probe(&hub, &f.strip);
    assert_eq!(bought.plan.banner, "停 D · 买后余 80 金");
    assert_eq!(bought.plan.focus.portrait, "4569");
    f.strip.gold = Some(83);
    assert!(!probe(&hub, &f.strip).plan.focus.offer.unwrap().buy);
}

#[test]
fn level_preview_only_becomes_a_landing_after_a_new_board_confirms_space() {
    let (hub, mut f, db, mut raw) = scene("level");
    let start = full(&hub, &f, &db, &mut raw);
    assert_eq!(start.plan.banner, "花 8 金升 9 · 留 40 金");
    assert_eq!(start.plan.next_fill.unwrap().gain, "7 五杀乐队");
    assert!(start.plan.hints.is_empty());
    raw["nextFill"] = Value::Null;
    raw["hud"] = json!({"change":{"add":"5557","off":"","slot":4}});
    raw["deployCell"] = json!({"id":"5557","row":3,"col":5,"slot":4,"star":1});
    assert!(full(&hub, &f, &db, &mut raw).plan.hints.is_empty());
    f.economy.level = Some(9);
    f.strip.gold = Some(40);
    let deploy = full(&hub, &f, &db, &mut raw);
    assert_eq!(deploy.plan.hints.len(), 2);
    assert_eq!(deploy.plan.hints[0].label, "上场 4");
    let at = &deploy.plan.hints[1];
    assert_eq!(Some((at.x, at.y)), BoardMark::cell(3, 5));
    raw["deployCell"]["row"] = json!(1);
    let occupied = full(&hub, &f, &db, &mut raw);
    assert_eq!(occupied.plan.hints.len(), 1);
    assert_eq!(occupied.plan.hints[0].label, "上场 4");
    f.pieces.last_mut().unwrap().star = 2;
    assert!(full(&hub, &f, &db, &mut raw).plan.hints.is_empty());
}

#[test]
fn review_receipt_only_reports_the_verified_visible_action() {
    let (hub, f, db, mut raw) = scene("level");
    assert!(decision_receipt(&full(&hub, &f, &db, &mut raw), 8).is_none());
    raw["decisionToken"] = json!(14);
    let mut v = full(&hub, &f, &db, &mut raw);
    assert_eq!(
        decision_receipt(&v, 8),
        Some(json!({"kind":"level","level":9,"id":"5557","cost":8,
        "round":"6-1","serial":8,"token":14}))
    );
    v.plan.pending_shop = true;
    assert!(decision_receipt(&v, 8).is_none());
    v.plan.pending_shop = false;
    v.combat = true;
    assert!(decision_receipt(&v, 8).is_none());
    v.combat = false;
    v.plan.clear_actions();
    assert!(decision_receipt(&v, 8).is_none());
}

#[test]
fn waiting_for_the_upgrade_budget_is_a_hold_receipt_only_with_the_verified_fill() {
    let (hub, f, db, mut raw) = scene("pair");
    raw["decisionToken"] = json!(24);
    raw["rollHold"] = json!(true);
    raw["nextFill"] = json!({"id":"5557","level":9,"slot":4,"star":1,"row":3,"col":5});
    raw["hud"] = json!({"pace":{"kind":"level","level":9,"at":62,"now":false,
        "fill":"5557","seek":"","when":0}});
    let mut v = full(&hub, &f, &db, &mut raw);
    assert_eq!(
        decision_receipt(&v, 9),
        Some(json!({"kind":"hold","token":24,"serial":9,"round":"5-2"}))
    );
    v.plan.next_fill = None;
    assert!(decision_receipt(&v, 9).is_none());
}
