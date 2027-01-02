use super::*;
use std::sync::Arc;

#[test]
fn legacy_quota_does_not_disable_or_reconfigure_the_coach() -> Result<()> {
    let c: Config = serde_json::from_value(
        json!({"budget":1,"seconds":12,"enabled":true,"model":"test","token":[3,4]}),
    )?;
    assert!(c.enabled);
    assert_eq!(c.token, [3, 4]);
    assert!(public(&c).get("seconds").is_none());
    assert!(serde_json::to_value(&c)?.get("seconds").is_none());
    assert!(public(&c).get("budget").is_none());
    assert!(serde_json::to_value(c)?.get("budget").is_none());
    Ok(())
}

mod datatft;
mod markers;
mod plans;
mod tempo;

fn board() -> Value {
    json!({"version":"test","round":"4-2","level":7,"gold":44,"hp":73,"xp":[24,48],"shop":["k"],"buyable":["k"],
        "units":["s"],"traits":{"五杀乐队":4},"candidates":[
         {"id":"A","score":0.6,"rivals":2,"needs":0},{"id":"B","score":0.5,"rivals":0,"needs":0}],
         "preview":"NEVER_SEND","feature":[1234],"nickname":"NEVER_SEND"})
}
fn library() -> Arc<Value> {
    Arc::new(
        json!({"version":"test","heroes":[{"id":"k","name":"凯尔","price":4},{"id":"s","name":"斯维因","price":2}],
        "traits":[{"name":"五杀乐队"}],"hex":{"1":"飞升","2":"冲进舞池"},
        "comps":[{"compId":"A","name":"五杀摇滚","top4Rate":52,"heroes":[{"heroId":"k","heroName":"凯尔","isCarry":true}]},
        {"compId":"B","name":"护卫","top4Rate":60,"heroes":[{"heroId":"s","heroName":"斯维因","isCarry":true}]}]}),
    )
}

#[test]
fn field_copies_cannot_be_sent_as_verified_stars_or_events() {
    let mut db = library();
    let data = Arc::make_mut(&mut db);
    data["set"] = json!(19);
    data["heroes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"7560","name":"洛"}));
    let make = |b| tools::Tools::new(PathBuf::new(), db.clone(), b, &tools::Trace::default());
    let mut b = board();
    b["units"] = json!(["7560"]);
    b["pieces"] = json!([["7560", true, 1]]);
    assert!(make(b.clone()).is_ok());
    b["pieces"] = json!([["7560", false, 1]]);
    assert!(make(b.clone()).is_err());
    b["pieces"] = json!([]);
    b["events"] = json!([{"kind":"upgrade","id":"7560","star":2}]);
    assert!(make(b).is_err());
}

#[test]
fn early_saving_is_a_current_interest_step_not_a_future_spend() -> Result<()> {
    let mut b = board();
    b["round"] = json!("2-3");
    b["level"] = json!(5);
    b["hp"] = json!(100);
    b["gold"] = json!(0);
    b["xp"] = json!([2, 20]);
    b["shop"] = json!([]);
    b["buyable"] = json!([]);
    b["timing"] = json!({"level":false,"max":0,"keep":0,"id":"","saving":10});
    b["adapt"] = json!({"target":9});
    let make = |b| tools::Tools::new(PathBuf::new(), library(), b, &tools::Trace::default());
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let coach = make(b.clone())?;
            let planning = coach.read.run(json!({})).await?;
            let plan = &planning.as_json().unwrap()["三回合规划"];
            assert_eq!(plan["本轮存钱目标"], 10);
            assert!(plan["本轮搜牌"].is_null());
            let budget = coach.money.run(json!({"buy":""})).await?;
            let money = budget.as_json().unwrap();
            assert_eq!(money["本轮存钱目标"], 10);
            assert_eq!(money["本轮可升级"], false);
            assert_eq!(money["升下一级预计费用"], 20);
            assert!(money["升级目标金币"].is_null());
            for (key, value) in [
                ("gold", json!(10)),
                ("hp", json!(30)),
                ("xp", json!([16, 20])),
                ("choices", json!(["1"])),
                ("adapt", json!({"target":5})),
            ] {
                let mut changed = b.clone();
                changed[key] = value;
                let probe = make(changed)?.money.run(json!({"buy":""})).await?;
                assert!(probe.as_json().unwrap()["本轮存钱目标"].is_null(), "{key}");
            }
            Ok(())
        })
}

#[test]
fn import_validates_locked_ids_against_current_database() {
    let make = |ids: Value, lock: &str| {
        let mut input = board();
        input["lineup"] = ids;
        input["lock"] = json!(lock);
        input["candidates"][0]["id"] = json!("imported");
        tools::Tools::new(PathBuf::new(), library(), input, &tools::Trace::default())
    };
    let tools = make(json!(["k", "s"]), "imported").unwrap();
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let ranked = tools.rank.run(json!({"goal":"safe"})).await.unwrap();
            let first = &ranked.as_json().unwrap()[0];
            assert_eq!(first["阵容"], "凯尔 · 自选");
            assert_eq!(first["主力"], "凯尔");
            assert!(first["前四率"].is_null());
            let state = tools.read.run(json!({})).await.unwrap();
            assert_eq!(
                state.as_json().unwrap()["棋盘"]["目标弈子"],
                json!(["凯尔", "斯维因"])
            );
        });
    for ids in [json!([]), json!(["s", "s"]), json!(["s", "unknown"])] {
        assert!(make(ids, "imported").is_err());
    }
    assert!(make(json!(["k", "s"]), "A").is_err());
}

#[test]
fn interactive_tools_compare_current_sources_before_marking_a_buy() -> Result<()> {
    let mut db: Value = serde_json::from_str(include_str!("../../../tests/smeech.json"))?;
    db["heroes"].as_array_mut().unwrap().extend([
        json!({"id":"4558","name":"凯尔","price":4,"traits":["五杀乐队","迅击鼓手"],"unlock":"7级起;4个不同的【五杀乐队】或【迅击鼓手】弈子。"}),
        json!({"id":"4567","name":"亚索","price":4,"traits":["舞者"],"unlock":"7级起;6独特星级总数的【真实伤害】或【舞者】弈子。"}),
        json!({"id":"5560","name":"派克","price":5,"unlock":"7级起;战斗结束时拥有85或更多金币。"}),
    ]);
    db["comps"] = json!([{"compId":"A","name":"羁绊组合","heroes":[{"heroId":"7552","isCarry":true},{"heroId":"4558"},{"heroId":"4567"},{"heroId":"5560"}]}]);
    let db = Arc::new(db);
    let trace = tools::Trace::default();
    let make = |v| tools::Tools::new(PathBuf::new(), db.clone(), v, &tools::Trace::default());
    let mut b = board();
    b["level"] = json!(9);
    b["gold"] = json!(4);
    b["units"] = json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554", "1563"]);
    b["pieces"] = Value::Array(
        data::list(&b["units"])
            .iter()
            .map(|id| json!([id, false, 1]))
            .collect(),
    );
    b["shop"] = json!(["4568", "4568", "1559"]);
    b["buyable"] = json!(["4568"]);
    b["marks"] = json!([{"kind":"shop","id":"4568"},{"kind":"shop","id":"1559"}]);
    b["trait_plan"] = json!({"goal":"7552","tracked":false,"board":["1550","2550","2555","3552","4561","1562","2558","3554","4568"]});
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let t = tools::Tools::new(PathBuf::new(), db.clone(), b.clone(), &trace)?;
            let args = json!({"hero":"永恩","off":"吉格斯"});
            let rows = t.traits.run(json!({"trait":"心之钢"})).await?;
            let candidates = data::list(&rows.as_json().unwrap()["单张试算"]);
            assert_eq!(candidates.len(), 2);
            assert!(candidates.iter().all(|v| v["来源"] == "商店未持有"));
            let swap = t.swap.run(args.clone()).await?;
            let v = swap.as_json().unwrap();
            assert_eq!(v["试算"]["新开"], json!(["心之钢"]));
            assert_eq!(v["试算"]["降档"], json!([["迅击鼓手", 2]]));
            assert_eq!(v["试算"]["预算"]["本轮可买"], true);
            assert_eq!(v["与已核对换人一致"], false);
            assert_eq!(v["任务变化"][0]["换后估计"], 9);
            assert!(
                t.swap.run(json!({"hero":"永恩"})).await?.as_json().unwrap()["提示"].is_string()
            );
            let goals = t.unlock.run(json!({})).await?;
            let goals = data::list(&goals.as_json().unwrap()["本轮任务"]);
            assert!(goals
                .iter()
                .any(|m| m["目标"] == "派克" && m["还差"] == 81 && m["单位"] == "金"));
            assert!(goals
                .iter()
                .any(|m| m["目标"] == "史密奇" && m["还差"] == 1 && m["单位"] == "个羁绊"));
            assert!(goals
                .iter()
                .any(|m| m["目标"] == "凯尔" && m["单位"] == "人"));
            assert!(goals
                .iter()
                .any(|m| m["目标"] == "亚索" && m["单位"] == "星"));
            let smeech = goals.iter().find(|m| m["目标"] == "史密奇").unwrap();
            assert_eq!(smeech["状态"], "本店可补，买后再核对");
            let picks = data::list(&smeech["单张达标试算"]);
            assert_eq!(picks.len(), 2);
            assert_eq!(picks[0]["换入"], "永恩");
            assert_eq!(picks[0]["预算"]["本轮可买"], true);
            assert_eq!(picks[1]["预算"]["本轮可买"], false);
            let mark = json!({"hero":"永恩"});
            let buy = r#"{"action":"buy","target":"永恩","reason":"买后核对心之钢和备战席位置"}"#;
            for a in [
                json!({"hero":"瑟提"}),
                json!({"hero":"永恩","slot":2}),
                json!({"hero":"永恩","x":234}),
            ] {
                assert_eq!(t.shop.run(a).await?.as_json().unwrap()["valid"], false);
            }
            assert_eq!(
                t.shop.run(mark.clone()).await?.as_json().unwrap()["valid"],
                true
            );
            assert!(trace.take_mark().is_none());
            t.finish(buy).await?;
            assert_eq!(json!(trace.take_mark()), json!({"kind":"shop","id":"4568"}));
            t.shop.run(mark.clone()).await?;
            t.finish(r#"{"action":"hold","reason":"保留当前阵容等任务结算"}"#)
                .await?;
            assert!(trace.take_mark().is_none());
            let mut bad = b.clone();
            bad["field_count"] = json!(10);
            let tools = make(bad)?;
            assert!(tools.swap.run(args.clone()).await?.as_json().unwrap()["试算"].is_null());
            let mut protected = b.clone();
            protected["protected_ids"] = json!(["1563"]);
            assert!(make(protected)?
                .swap
                .run(args.clone())
                .await?
                .as_json()
                .unwrap()["试算"]
                .is_null());
            let mut full = b.clone();
            full["bench_count"] = json!(9);
            assert_eq!(
                make(full)?.shop.run(mark.clone()).await?.as_json().unwrap()["valid"],
                false
            );
            let mut poor = b.clone();
            poor["gold"] = json!(1);
            assert_eq!(
                make(poor)?.shop.run(mark).await?.as_json().unwrap()["valid"],
                false
            );
            // An already-held bench piece must not be priced as a second shop copy.
            b["units"].as_array_mut().unwrap().push(json!("4568"));
            b["pieces"]
                .as_array_mut()
                .unwrap()
                .push(json!(["4568", true, 1]));
            b["sequence"] = json!([["4568", "1563"]]);
            b["deployment"] = json!(["4568", "1563"]);
            let fresh = make(b)?;
            let plans = fresh.unlock.run(json!({"hero":"史密奇"})).await?;
            let row = &plans.as_json().unwrap()["本轮任务"][0];
            assert_eq!(row["状态"], "备战席一步可达");
            assert_eq!(row["单张达标试算"][0]["来源"], "备战席");
            assert_eq!(row["单张达标试算"][0]["换入"], "永恩");
            let checked = fresh.swap.run(args).await?;
            let v = checked.as_json().unwrap();
            assert_eq!(v["试算"]["来源"], "备战席");
            assert_eq!(v["与已核对换人一致"], true);
            assert!(v["试算"]["预算"].is_null());
            Ok(())
        })
}

#[test]
fn full_bench_buy_and_marker_use_the_same_two_copies() -> Result<()> {
    let mut b = board();
    b["bench_count"] = json!(9);
    b["marks"] = json!([{"kind":"shop","id":"k"}]);
    b["units"] = json!(["s", "k"]);
    let buy = r#"{"action":"buy","target":"凯尔","reason":"合成两星后停手"}"#;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for (pieces, ok) in [
                (json!([["k", false, 1], ["k", true, 1]]), true),
                (json!([["k", true, 1], ["k", true, 2]]), false),
                (json!([["k", true, 1], ["k", true, null]]), false),
                (json!([]), false),
            ] {
                b["pieces"] = pieces;
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), library(), b.clone(), &trace)?;
                assert_eq!(
                    t.shop.run(json!({"hero":"凯尔"})).await?.as_json().unwrap()["valid"],
                    ok
                );
                assert_eq!(t.finish(buy).await.is_ok(), ok);
                assert_eq!(trace.take_mark().is_some(), ok);
            }
            Ok(())
        })
}

#[test]
fn direct_actions_use_the_same_tools_and_never_repair_a_rejected_mark() -> Result<()> {
    let buy = r#"{"action":"buy","target":"凯尔","reason":"商店补主力，买完先停"}"#;
    let deploy = r#"{"action":"deploy","reason":"换下过渡牌，补上凯尔"}"#;
    let mut b = board();
    b["marks"] = json!([{"kind":"shop","id":"k"}]);
    let trace = tools::Trace::default();
    let make = |input| tools::Tools::new(PathBuf::new(), library(), input, &trace);
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let t = make(b.clone())?;
            t.finish(buy).await?;
            assert_eq!(json!(trace.take_mark()), b["marks"][0]);
            assert_eq!(json!(trace.take_review())["marker"], "linked");
            assert_eq!(trace.names(), ["validate_action", "mark_shop"]);
            let refused = t.shop.run(json!({"hero":"凯尔","slot":2})).await?;
            assert_eq!(refused.as_json().unwrap()["valid"], false);
            t.finish(buy).await?;
            assert!(trace.take_mark().is_none());
            assert!(json!(trace.take_review())["marker"].is_null());
            let mut off = b.clone();
            off["marks"] = json!([]);
            make(off)?.finish(buy).await?;
            assert!(trace.take_mark().is_none());
            b["units"] = json!(["k", "s"]);
            b["pieces"] = json!([["s", false, 1], ["k", true, 1]]);
            b["level"] = json!(1);
            b["deployment"] = json!(["k", "s"]);
            b["marks"] = json!([{"kind":"deploy","id":"k","off":"s"},{"kind":"shop","id":"k"}]);
            let change = make(b.clone())?;
            change.finish(deploy).await?;
            assert_eq!(json!(trace.take_mark()), b["marks"][0]);
            assert_eq!(json!(trace.take_review())["marker"], "linked");
            assert_eq!(trace.names().last(), Some(&"mark_board"));
            change.shop.run(json!({"hero":"凯尔"})).await?;
            change.finish(deploy).await?;
            assert!(trace.take_mark().is_none());
            assert_eq!(trace.names().last(), Some(&"validate_action"));
            change
                .mark
                .run(json!({"hero":"凯尔","kind":"deploy"}))
                .await?;
            assert!(change.finish("invalid").await.is_err());
            assert!(trace.take_mark().is_none() && trace.take_review().is_none());
            Ok(())
        })
}

#[test]
fn a_return_needs_a_prior_move_confirmation_and_two_current_identities() -> Result<()> {
    let mut db: Value = serde_json::from_str(include_str!("../../../tests/smeech.json"))?;
    // Neither the temporary helper nor the original piece is in this team.
    db["comps"] =
        json!([{"compId":"A","name":"临时追踪","heroes":[{"heroId":"5564","isCarry":true}]}]);
    let db = Arc::new(db);
    let trace = tools::Trace::default();
    let make = |input| tools::Tools::new(PathBuf::new(), db.clone(), input, &trace);
    let mut v = board();
    v["level"] = json!(9);
    v["field_count"] = json!(9);
    v["bench_count"] = json!(1);
    v["confirmed"] = json!(["7552"]);
    v["shop"] = json!([]);
    v["buyable"] = json!([]);
    let base = [
        "1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554",
    ];
    let before = base
        .into_iter()
        .chain(["1563"])
        .map(|id| json!([id, 1]))
        .collect::<Vec<_>>();
    v["units"] = json!(base.into_iter().chain(["4568", "1563"]).collect::<Vec<_>>());
    v["pieces"] = json!(data::list(&v["units"])
        .iter()
        .map(|id| json!([id, id == "1563", 1]))
        .collect::<Vec<_>>());
    v["deployment"] = json!(["1563", "4568"]);
    v["recovery"] = json!({"level":9,"before":before,"path":[["4568","1563",1]]});
    v["marks"] = json!([{"kind":"deploy","id":"1563","off":"4568"}]);
    let deploy = r#"{"action":"deploy","reason":"解锁已确认，吉格斯从备战席换回"}"#;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let t = make(v.clone())?;
            let read = t.read.run(json!({})).await?;
            let state = &read.as_json().unwrap()["棋盘"];
            assert_eq!(state["棋盘标记"]["可选"][0]["阶段"], "解锁后换回");
            assert!(!state.to_string().contains("recovery"));
            assert_eq!(
                t.mark
                    .run(json!({"kind":"deploy","hero":"吉格斯"}))
                    .await?
                    .as_json()
                    .unwrap()["valid"],
                true
            );
            assert!(t.finish(deploy).await?.starts_with("下永恩，上吉格斯"));
            assert_eq!(json!(trace.take_mark()), v["marks"][0]);
            assert_eq!(json!(trace.take_review())["marker"], "model");
            for (path, value) in [
                ("/confirmed", json!([])),
                ("/level", json!(8)),
                ("/bench_count", json!(2)),
                ("/field_count", json!(10)),
                ("/recovery", Value::Null),
                ("/recovery/path", json!([])),
                ("/recovery/path/0/0", json!("1559")),
                ("/recovery/path/0/1", json!("1550")),
                ("/recovery/before/8/1", json!(3)),
                ("/recovery/before/2/0", json!("1550")),
                ("/deployment/1", json!("1550")),
                ("/pieces/9/1", json!(false)),
                ("/pieces/8/2", json!(2)),
                ("/pieces/9/2", Value::Null),
            ] {
                let mut bad = v.clone();
                *bad.pointer_mut(path).unwrap() = value;
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), db.clone(), bad, &trace)?;
                assert!(t.finish(deploy).await.is_err(), "{path}");
                assert!(trace.take_mark().is_none());
            }
            for (key, value) in [
                ("protected_ids", json!(["4568"])),
                ("transition", json!(["4568"])),
                (
                    "readings",
                    json!([{"id":"7552","current":9,"total":9,"done":false}]),
                ),
            ] {
                let mut bad = v.clone();
                bad[key] = value;
                assert!(make(bad)?.finish(deploy).await.is_err(), "{key}");
            }
            v["confirmed"] = json!([]);
            v["readings"] = json!([{"id":"7552","done":true}]);
            make(v.clone())?.finish(deploy).await?;
            assert_eq!(json!(trace.take_mark()), v["marks"][0]);
            v["level"] = json!(10);
            v["deployment"][1] = Value::Null;
            v["marks"][0]["off"] = json!("");
            assert!(make(v.clone())?
                .finish(deploy)
                .await?
                .starts_with("有空位上吉格斯"));
            assert_eq!(json!(trace.take_mark()), v["marks"][0]);
            Ok(())
        })
}

#[test]
fn verified_trait_projection_separates_draws_and_deployments() -> Result<()> {
    let mut db: Value = serde_json::from_str(include_str!("../../../tests/smeech.json"))?;
    db["comps"] = json!([
        {"compId":"A","name":"九级试算","heroes":[{"heroId":"7552","isCarry":true}]},
        {"compId":"B","name":"其他阵容","heroes":[{"heroId":"5564","isCarry":true}]}
    ]);
    let db = Arc::new(db);
    let make =
        |input| tools::Tools::new(PathBuf::new(), db.clone(), input, &tools::Trace::default());
    let mut b = board();
    b["level"] = json!(9);
    b["units"] = json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554"]);
    b["pieces"] = Value::Array(
        crate::data::list(&b["units"])
            .iter()
            .map(|id| json!([id, false, 1]))
            .collect(),
    );
    b["trait_plan"] = json!({"goal":"7552","tracked":false,
        "board":["1550","2550","2555","3552","4561","1562","2558","3554","4568"]});
    b["shop"] = json!(["4568", "3558"]);
    b["buyable"] = b["shop"].clone();
    b["gold"] = json!(4);
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let buy = r#"{"action":"buy","target":"永恩","reason":"可补心之钢，拿到再核对"}"#;
            let deploy = r#"{"action":"deploy","reason":"填空位补心之钢，换后等结算"}"#;
            let t = make(b.clone())?;
            let state = t.read.run(json!({})).await?;
            let p = &state.as_json().unwrap()["棋盘"]["羁绊试算"];
            assert_eq!(p["任务估算_当前和试算"], json!([8, 9]));
            assert_eq!(p["商店未持有"], json!(["永恩"]));
            assert_eq!(p["备战席"], json!([]));
            assert_eq!(p["试算新增或升档"], json!(["1心之钢"]));
            assert!(t.finish(buy).await?.starts_with("拿下永恩"));
            assert!(t
                .finish(r#"{"action":"buy","target":"奎桑提","reason":"可补心之钢"}"#)
                .await
                .is_err());
            assert!(t
                .finish(r#"{"action":"roll","amount":1,"reason":"先刷牌"}"#)
                .await
                .is_err());
            let mut other = b.clone();
            other["lock"] = json!("B");
            assert!(make(other.clone())?.finish(buy).await.is_err());
            other["trait_plan"]["tracked"] = json!(true);
            assert!(make(other)?.finish(buy).await.is_ok());
            let mut disputed = b.clone();
            disputed["readings"] = json!([{"id":"7552","current":6,"total":9,"done":false}]);
            let uncertain = make(disputed)?;
            assert!(uncertain.finish(buy).await.is_err());
            let state = uncertain.read.run(json!({})).await?;
            let facts = &state.as_json().unwrap()["棋盘"]["羁绊试算"];
            assert_eq!(facts["当前任务栏"], 6);
            assert!(facts["商店未持有"].is_null());
            let mut unnecessary = b.clone();
            unnecessary["level"] = json!(10);
            unnecessary["pieces"]
                .as_array_mut()
                .unwrap()
                .push(json!(["3558", true, 1]));
            unnecessary["units"]
                .as_array_mut()
                .unwrap()
                .push(json!("3558"));
            unnecessary["trait_plan"]["board"]
                .as_array_mut()
                .unwrap()
                .push(json!("3558"));
            assert!(make(unnecessary)?.finish(buy).await.is_err());
            let mut two = b.clone();
            two["units"].as_array_mut().unwrap().pop();
            two["pieces"].as_array_mut().unwrap().pop();
            two["shop"] = json!(["4568", "3554"]);
            let double = make(two)?;
            assert!(double.finish(buy).await.is_err());
            let state = double.read.run(json!({})).await?;
            assert_eq!(
                state.as_json().unwrap()["棋盘"]["羁绊试算"]["商店未持有"],
                json!(["巴德", "永恩"])
            );
            for (key, value) in [
                ("gold", json!(3)),
                ("gold", Value::Null),
                ("shop", json!(["3558"])),
                ("level", json!(8)),
                (
                    "readings",
                    json!([{"id":"7552","current":9,"total":9,"done":false}]),
                ),
                ("confirmed", json!(["7552"])),
                ("choices", json!(["1"])),
            ] {
                let mut bad = b.clone();
                bad[key] = value;
                assert!(make(bad)?.finish(buy).await.is_err(), "{key}");
            }
            let mut bad = b.clone();
            bad["trait_plan"]["board"][0] = json!("1559");
            assert!(make(bad)?.finish(buy).await.is_err());
            let mut packed = b.clone();
            packed["units"].as_array_mut().unwrap().push(json!("1563"));
            for _ in 0..9 {
                packed["pieces"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(["1563", true, 1]));
            }
            assert!(make(packed)?.finish(buy).await.is_err());
            b["sequence"] = json!([["4568", null]]);
            b["deployment"] = json!(["4568", null]);
            assert!(make(b.clone())?.finish(deploy).await.is_err());
            b["shop"] = json!([]);
            b["units"].as_array_mut().unwrap().push(json!("4568"));
            b["pieces"]
                .as_array_mut()
                .unwrap()
                .push(json!(["4568", true, 1]));
            assert!(make(b.clone())?
                .finish(deploy)
                .await?
                .starts_with("有空位上永恩"));
            for (key, value) in [
                ("sequence", json!([])),
                ("deployment", json!(["4568", "3554"])),
                ("level", json!(8)),
                (
                    "readings",
                    json!([{"id":"7552","current":6,"total":9,"done":false}]),
                ),
                (
                    "readings",
                    json!([{"id":"7552","current":9,"total":9,"done":false}]),
                ),
            ] {
                let mut bad = b.clone();
                bad[key] = value;
                assert!(make(bad)?.finish(deploy).await.is_err(), "{key}");
            }
            for (i, value) in [
                (8, json!(["4568", false, 1])),
                (8, json!(["4568", true, null])),
                (0, json!(["1550", false, null])),
                (0, json!(["1550", true, 2])),
            ] {
                let mut bad = b.clone();
                bad["pieces"][i] = value;
                assert!(make(bad)?.finish(deploy).await.is_err());
            }
            let mut mismatch = b.clone();
            mismatch["trait_plan"]["board"][8] = json!("3558");
            assert!(make(mismatch)?.finish(deploy).await.is_err());
            b["units"].as_array_mut().unwrap().push(json!("1563"));
            b["pieces"]
                .as_array_mut()
                .unwrap()
                .push(json!(["1563", false, 1]));
            b["sequence"] = json!([["4568", "1563"]]);
            b["deployment"] = b["sequence"][0].clone();
            assert!(make(b.clone())?
                .finish(deploy)
                .await?
                .starts_with("下吉格斯，上永恩"));
            b["pieces"][9][2] = json!(3);
            assert!(make(b)?.finish(deploy).await.is_err());
            Ok(())
        })
}

#[test]
fn temporary_nine_is_checked_separately_from_the_locked_team() -> Result<()> {
    let db: Value = serde_json::from_str(include_str!("../../../tests/smeech.json"))?;
    let mut input = board();
    input["lock"] = json!("imported");
    input["candidates"][0]["id"] = json!("imported");
    input["lineup"] =
        json!(["5564", "4569", "3566", "3558", "2556", "4554", "1551", "5565", "5567"]);
    input["smeech"] =
        json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554", "3558"]);
    input["units"] = json!(["1550", "3558"]);
    input["pieces"] = json!([["1550", false, 1], ["3558", true, 1]]);
    input["level"] = json!(9);
    input["gold"] = json!(70);
    input["shop"] = json!(["1562", "2553"]);
    input["buyable"] = input["shop"].clone();
    let make = |data: Value, i: Value| {
        tools::Tools::new(PathBuf::new(), Arc::new(data), i, &tools::Trace::default())
    };
    let mut wrong = input.clone();
    wrong["smeech"][8] = json!("5564");
    assert!(make(db.clone(), wrong).is_err());
    let mut wrong = db.clone();
    wrong["traits"][5]["numList"] = json!("1");
    assert!(make(wrong, input.clone()).is_err());
    let mut wrong = db.clone();
    wrong["set"] = json!(16);
    assert!(make(wrong, input.clone()).is_err());
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let buy = r#"{"action":"buy","target":"芸阿娜","reason":"补解锁组"}"#;
            let mut alt = input.clone();
            alt["smeech"][8] = json!("1559");
            alt["shop"] = json!(["1559"]);
            alt["buyable"] = alt["shop"].clone();
            alt["units"] = json!([]);
            alt["pieces"] = json!([]);
            let sett = r#"{"action":"buy","target":"瑟提","reason":"临时补心之钢"}"#;
            for level in [4, 7, 8] {
                alt["level"] = json!(level);
                assert!(make(db.clone(), alt.clone())?.finish(sett).await.is_err());
            }
            let mut almost = alt.clone();
            almost["units"] = json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558"]);
            assert!(make(db.clone(), almost)?
                .finish(sett)
                .await?
                .contains("瑟提"));
            alt["level"] = json!(9);
            assert!(make(db.clone(), alt)?.finish(sett).await?.contains("瑟提"));
            let tools = make(db.clone(), input.clone())?;
            let s = tools.read.run(json!({})).await?;
            let state = &s.as_json().unwrap()["棋盘"];
            let plan = &state["史密奇专项"];
            assert_eq!(plan["凑齐后预计羁绊"].as_array().unwrap().len(), 9);
            assert_eq!(plan["临时九人"][0][1], "场上");
            assert_ne!(plan["临时九人"][8][1], "场上");
            assert!(!state["目标弈子"]
                .as_array()
                .unwrap()
                .contains(&json!("芸阿娜")));
            assert!(tools.finish(buy).await?.contains("芸阿娜"));
            assert!(tools
                .finish(r#"{"action":"buy","target":"伊泽瑞尔","reason":"其他备选"}"#)
                .await
                .is_err());
            input["readings"] = json!([{"id":"7552","current":9,"total":9,"done":false}]);
            let pending = make(db.clone(), input.clone())?;
            assert!(pending
                .finish(r#"{"action":"roll","amount":1,"reason":"搜史密奇"}"#)
                .await
                .is_err());
            input["gold"] = Value::Null;
            assert!(make(db.clone(), input.clone())?.finish(buy).await.is_err());
            input["gold"] = json!(5);
            input["readings"][0]["done"] = json!(true);
            let ready = make(db.clone(), input.clone())?;
            assert!(ready.finish(buy).await.is_err());
            let deploy = r#"{"action":"deploy","reason":"核对星级和装备再调换"}"#;
            let mut swap = input.clone();
            swap["units"] = json!(["1550", "4569"]);
            swap["pieces"] = json!([["1550", false, 1], ["4569", true, 2]]);
            swap["deployment"] = json!(["4569", "1550"]);
            let advice = make(db.clone(), swap.clone())?.finish(deploy).await?;
            assert!(advice.starts_with("下伊莉丝，上约里克"));
            swap["pieces"][1][1] = json!(false);
            assert!(make(db.clone(), swap.clone())?
                .finish(deploy)
                .await
                .is_err());
            swap["pieces"][1][1] = json!(true);
            swap["pieces"][0][2] = json!(3);
            assert!(make(db.clone(), swap.clone())?
                .finish(deploy)
                .await
                .is_err());
            swap["pieces"][0][2] = json!(1);
            swap["units"] = json!(["1550"]);
            swap["shop"] = json!(["4569"]);
            assert!(make(db.clone(), swap)?.finish(deploy).await.is_err());
            input["shop"] = json!(["7552"]);
            input["buyable"] = input["shop"].clone();
            assert!(make(db, input)?
                .finish(r#"{"action":"buy","target":"史密奇","reason":"已解锁，商店来牌"}"#)
                .await?
                .contains("5 金"));
            Ok(())
        })
}

#[test]
fn cancelled_snapshot_never_calls_model() {
    let (tx, rx) = futures::channel::oneshot::channel();
    let mut meter = agent::Meter {
        cancel: Some(rx),
        ..Default::default()
    };
    tx.send(()).unwrap();
    let error = agent::run(
        &Config::default(),
        PathBuf::new(),
        library(),
        board(),
        3,
        false,
        &mut meter,
    )
    .unwrap_err();
    assert!(error.to_string().contains("取消"));
    assert_eq!(meter.used(), 0);
    assert!(meter.trace.names().is_empty());
}

#[test]
fn locked_routes_and_augment_slots() -> Result<()> {
    let mut input = board();
    input["lock"] = json!("A");
    input["choices"] = json!(["", "2", "1"]);
    let tools = tools::Tools::new(
        PathBuf::new(),
        library(),
        input.clone(),
        &tools::Trace::default(),
    )?;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let alt = tools.rank.run(json!({"goal":"uncontested"})).await?;
            assert_eq!(alt.as_json().unwrap()[0]["阵容"], "五杀摇滚");
            assert!(tools.route.run(json!({})).await?.as_json().unwrap()["未锁定时备选"].is_null());
            let answer = tools
                .finish(r#"{"action":"augment","target":"飞升","reason":"补战力"}"#)
                .await?;
            assert!(answer.starts_with("选第 3 项 · 飞升"));
            assert!(tools
                .finish(r#"{"action":"buy","target":"凯尔","reason":"等强化结束"}"#)
                .await
                .is_err());
            input["choices"] = json!([]);
            let locked = tools::Tools::new(
                PathBuf::new(),
                library(),
                input.clone(),
                &tools::Trace::default(),
            )?;
            assert!(locked
                .finish(r#"{"action":"pivot","target":"护卫","reason":"已锁定"}"#)
                .await
                .is_err());
            input["swap"] = json!("B");
            input["shop"] = json!(["k", "s"]);
            input["buyable"] = json!(["k", "s"]);
            let make =
                |b| tools::Tools::new(PathBuf::new(), library(), b, &tools::Trace::default());
            let choice = make(input.clone())?;
            let change = r#"{"action":"pivot","target":"护卫","reason":"同行多，保留斯维因"}"#;
            assert_eq!(
                choice.route.run(json!({})).await?.as_json().unwrap()["锁定后可建议转向"],
                "护卫"
            );
            assert!(choice.finish(change).await?.contains("考虑转向"));
            assert!(choice
                .finish(r#"{"action":"buy","target":"斯维因","reason":"不是目标"}"#)
                .await
                .is_err());
            assert!(choice
                .finish(r#"{"action":"buy","target":"凯尔","reason":"补主力"}"#)
                .await
                .is_ok());
            input["candidates"][0]["rivals"] = json!(0);
            assert!(make(input.clone())?.finish(change).await.is_err());
            input["candidates"][0]["rivals"] = json!(2);
            input["candidates"][1]["needs"] = json!(1);
            assert!(make(input.clone())?.finish(change).await.is_err());
            input["version"] = json!("other");
            assert!(
                tools::Tools::new(PathBuf::new(), library(), input, &tools::Trace::default())
                    .is_err()
            );
            Ok(())
        })
}

#[test]
fn local_tool_results_and_validation() -> Result<()> {
    let dir = PathBuf::from("../.work/temp").join(format!("coach-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let db = rusqlite::Connection::open(dir.join("knowledge.sqlite3"))?;
    db.execute_batch("DROP TABLE IF EXISTS facts; CREATE TABLE facts(version TEXT, comp TEXT, kind TEXT, heading TEXT, body TEXT,url TEXT,stamp TEXT);
      INSERT INTO facts VALUES ('old','A','DataTFT','五杀摇滚','旧攻略','',''),('test','B','DataTFT','五杀摇滚','同名其他阵容','',''),('test','A','DataTFT','五杀摇滚','本赛季','','');")?;
    drop(db);
    let events = Arc::new(Mutex::new(Vec::new()));
    let out = events.clone();
    let trace =
        tools::Trace::observe(move |stage, details| out.lock().unwrap().push((stage, details)));
    let mut input = board();
    input["strategies"] = json!(["shop", "NEVER_SEND", "contest"]);
    let tools = tools::Tools::new(dir.clone(), library(), input, &trace)?;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let read = tools.read.run(json!({})).await?;
            let snapshot = read.as_json().unwrap();
            assert_eq!(snapshot["三回合规划"]["下轮复核"]["估算升级费用"], 24);
            assert_eq!(snapshot["三回合规划"]["未锁定时备选"], "护卫");
            assert_eq!(
                snapshot["三回合规划"]["下轮复核"]["保留主力费用后可刷新"],
                0
            );
            assert_eq!(snapshot["知识库"][0]["摘要"], "本赛季");
            let rules = &snapshot["三回合规划"]["教练策略"];
            assert_eq!(rules.as_array().unwrap().len(), 2);
            assert!(rules[0]["打法"].as_str().unwrap().contains("本店优先"));
            assert!(snapshot["三回合规划"]["本轮搜牌"].is_null());
            assert_eq!(snapshot["知识库"].as_array().unwrap().len(), 1);
            assert!(!snapshot.to_string().contains("NEVER_SEND"));
            assert_eq!(snapshot["阵容"][0]["阵容"], "五杀摇滚");
            let alt = tools.rank.run(json!({"goal":"uncontested"})).await?;
            assert_eq!(alt.as_json().unwrap()[0]["阵容"], "护卫");
            let spent = tools.money.run(json!({"buy":"凯尔"})).await?;
            assert_eq!(spent.as_json().unwrap()["剩余"], 40);
            assert_eq!(spent.as_json().unwrap()["升级目标金币"], 74);
            assert_eq!(spent.as_json().unwrap()["升完保留建议金币还差"], 34);
            assert_eq!(spent.as_json().unwrap()["升级后余额"], 16);
            {
                let records = events.lock().unwrap();
                assert_eq!(records.len(), 2);
                assert_eq!(records[0].0, "compared");
                assert_eq!(records[0].1["count"], 2);
                assert_eq!(records[0].1["facts"], 1);
                assert_eq!(records[1].0, "purchase");
                assert_eq!(records[1].1["left"], 40);
                assert!(!json!(&*records).to_string().contains("NEVER_SEND"));
            }
            assert_eq!(spent.as_json().unwrap()["保留预算后最多刷新次数"], 0);
            assert!(tools
                .finish(r#"{"action":"buy","target":"凯尔","reason":"买后留40金"}"#)
                .await?
                .starts_with("拿下凯尔"));
            for bad in [
                r#"{"action":"buy","target":"斯维因","reason":"商店没有这张"}"#,
                r#"{"action":"roll","amount":3,"reason":"超支"}"#,
                r#"{"action":"click","reason":"禁止"}"#,
                r#"{"action":"augment","target":"飞升","reason":"无三选一"}"#,
                r#"{"action":"level","target":"7","reason":"同级"}"#,
                "先不刷新，等下回合再升8",
            ] {
                assert!(tools.finish(bad).await.is_err());
            }
            Ok::<_, anyhow::Error>(())
        })?;
    std::fs::remove_file(dir.join("knowledge.sqlite3"))?;
    std::fs::remove_dir(dir)?;
    Ok(())
}

#[test]
#[ignore = "explicitly run with the user's existing AI configuration and synthetic board"]
fn provider_probe() -> Result<()> {
    ensure!(
        std::env::var("GOLDEN_SPATULA_BUDDY_LIVE_PROVIDER_TEST").as_deref() == Ok("1"),
        "Set GOLDEN_SPATULA_BUDDY_LIVE_PROVIDER_TEST=1 to run a billable provider test"
    );
    let dir = Path::new("../GoldenSpatulaBuddy/data");
    let config = Profiles::load(dir)?.current();
    ensure!(config.enabled, "请先配置");
    let db = Arc::new(data::load(dir).context("缺少数据")?);
    let comp = data::list(&db["comps"])
        .iter()
        .find(|c| c["name"] == "五杀摇滚")
        .context("缺少测试阵容")?;
    let input = json!({"version":db["version"],"round":"4-2","level":7,"gold":44,"hp":73,"xp":[24,48],
        "units":["2557","2550"],"shop":["4558","4569"],"buyable":["4558"],"traits":{"五杀乐队":4},
        "candidates":[{"id":comp["compId"],"score":0.82,"rivals":0,"needs":0}],
        "local":"商店可拿凯尔，保留40金币，不刷新。"});
    let mut meter = agent::Meter::default();
    let t = Instant::now();
    let result = agent::run(&config, dir.into(), db, input, 3, false, &mut meter);
    println!(
        "provider ms={} requests={} managed={} tools={:?}",
        t.elapsed().as_millis(),
        meter.used(),
        meter.managed,
        meter.trace.names()
    );
    let answer = result?;
    println!("action={}", answer.lines().next().unwrap_or_default());
    ensure!(meter.trace.names().contains(&"validate_action"), "缺少校验");
    Ok(())
}

#[test]
fn rig_rounds_and_compatibility() -> Result<()> {
    use std::{net::TcpListener, time::Duration};
    for (limit, mode, expected) in [
        (3, "direct", 1),
        (3, "compare", 2),
        (2, "plans", 2),
        (1, "plans", 1),
        (3, "higheffort", 1),
        (3, "fallback", 2),
        (3, "rejectboth", 3),
        (3, "retryshelf", 3),
        (3, "native", 3),
        (2, "native", 2),
        (2, "shop", 2),
        (2, "bench", 2),
        (2, "augment", 2),
        (1, "augment", 1),
        (3, "unsupported", 2),
        (1, "managed", 1),
        (3, "unauthorized", 1),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}/v1/chat/completions", listener.local_addr()?);
        listener.set_nonblocking(true)?;
        let server = thread::spawn(move || -> Result<Vec<Value>> {
            let mut seen = vec![];
            let wait = Instant::now();
            while seen.len() < expected {
                let Ok((socket, _)) = listener.accept() else {
                    ensure!(
                        wait.elapsed() < Duration::from_secs(4),
                        "incomplete request flow"
                    );
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                socket.set_nonblocking(false)?;
                let p = mock::request(&socket)?;
                let i = seen.len();
                seen.push(p);
                if mode == "unauthorized"
                    || i == 0 && matches!(mode, "unsupported" | "fallback" | "retryshelf")
                    || mode == "rejectboth" && i < 2
                {
                    mock::respond(
                        &socket,
                        if mode == "unauthorized" { 401 } else { 400 },
                        &json!({"error":{"message":"MOCK_ONLY","type":"invalid_request_error"}}),
                    )?;
                    continue;
                }
                let call = |id: &str, name: &str, args: Value| json!({"type":"function","id":id,"function":{"name":name,"arguments":args.to_string()}});
                let message = if mode == "compare" && i == 0 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("pace","compare_tempo",json!({}))]})
                } else if mode == "plans" && i == 0 && limit > 1 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("options","compare_plans",json!({}))]})
                } else if mode == "plans" {
                    json!({"role":"assistant","content":json!({"action":"hold","plan":"hold","reason":"这轮不找约里克，留钱等经验变化后复核莫德凯撒。"}).to_string()})
                } else if mode == "augment" && limit > 1 && i == 0 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("choice","mark_augment",json!({"augment":"飞升"}))]})
                } else if mode == "augment" {
                    json!({"role":"assistant","content":markers::PICK})
                } else if mode == "bench" && i == 0 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("keep","mark_bench",json!({"hero":"凯尔"}))]})
                } else if mode == "bench" {
                    json!({"role":"assistant","content":markers::HOLD})
                } else if mode == "shop" && i == 0 || mode == "retryshelf" && i == 1 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("shelf","mark_shop",json!({"hero":"凯尔"}))]})
                } else if matches!(mode, "shop" | "retryshelf") {
                    json!({"role":"assistant","content":json!({"action":"buy","target":"凯尔","reason":"本店有主力，买完保留四十金"}).to_string()})
                } else if mode == "native" && i == 0 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("turn","plan_rounds",json!({}))]})
                } else if mode == "native" && i == 1 && limit == 3 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("cost","economy_plan",json!({"buy":"凯尔"})),call("alt","rank_comps",json!({"goal":"safe"})),call("check","validate_action",json!({"action":"hold","reason":"留40金，凯尔来再拿"}))]})
                } else {
                    json!({"role":"assistant","content":json!({"action":"hold","reason":"留40金，凯尔来再拿","reviewAfter":if mode=="direct" {8} else {900}}).to_string()})
                };
                let finish = if message["tool_calls"].is_array() {
                    "tool_calls"
                } else {
                    "stop"
                };
                mock::respond(
                    &socket,
                    200,
                    &json!({"id":"test","model":"test","choices":[{"index":0,"message":message,"finish_reason":finish}]}),
                )?;
            }
            Ok(seen)
        });
        let c = Config {
            base,
            model: "test".into(),
            reasoning: if matches!(
                mode,
                "higheffort" | "fallback" | "retryshelf" | "rejectboth"
            ) {
                reasoning::Settings::from_form(None, &json!({"reasoningEffort":"high"}))?
            } else {
                Default::default()
            },
            ..Default::default()
        };
        let mut meter = agent::Meter::default();
        let (db, mut input) = if mode == "plans" {
            let (db, b) = plans::round("pair");
            (Arc::new(db), b)
        } else {
            (library(), board())
        };
        if mode == "compare" {
            input["timing"] = json!({"id":"","max":0,"level":false,"keep":0});
            input["prior_turns"] = json!([{"round":"4-1","level":7,"action":"hold","at":"4-2","mode":"check","goal":8}]);
        }
        match mode {
            "shop" | "retryshelf" => input["marks"] = json!([{"kind":"shop","id":"k"}]),
            "bench" => input = markers::waiting(),
            "augment" => input = markers::offered(),
            _ => {}
        }
        let answer = agent::run(
            &c,
            PathBuf::from("../.work/no_test_data/missing"),
            db,
            input,
            limit,
            false,
            &mut meter,
        );
        let requests = server.join().unwrap()?;
        assert_eq!(meter.used(), expected, "{mode}");
        if mode == "unauthorized" {
            assert!(!answer.unwrap_err().to_string().contains("MOCK_ONLY"));
            continue;
        }
        if mode == "plans" {
            assert!(answer?.starts_with("先留钱，不刷新"));
            assert_eq!(meter.managed, limit == 1);
            assert_eq!(json!(meter.trace.take_review())["action"], "hold");
            assert!(meter.trace.take_mark().is_none());
            let calls = meter.trace.names();
            assert_eq!(
                calls
                    .iter()
                    .filter(|&&name| name == "compare_plans")
                    .count(),
                1
            );
            assert!(!calls.contains(&"compare_tempo"));
            assert_eq!(calls.last(), Some(&"validate_action"));
            let last = requests.last().unwrap();
            assert!(last["messages"].to_string().contains("命中可合星"));
            assert!(last["messages"].to_string().contains("升后补位"));
            if limit == 1 {
                assert!(data::list(&last["tools"]).is_empty());
            } else {
                let first = &requests[0];
                assert_eq!(first["tool_choice"]["function"]["name"], "compare_plans");
                assert_eq!(last["tool_choice"], "none");
                assert!(!data::list(&first["tools"])
                    .iter()
                    .any(|t| t["function"]["name"] == "compare_tempo"));
            }
            continue;
        }
        if matches!(mode, "bench" | "augment") {
            let (tool, argument, heading, marker) = if mode == "bench" {
                (
                    "mark_bench",
                    "hero",
                    "先留钱，不刷新",
                    json!({"kind":"bench","id":"k"}),
                )
            } else {
                (
                    "mark_augment",
                    "augment",
                    "选第 3 项 · 飞升",
                    json!({"kind":"augment","id":"1","slot":3}),
                )
            };
            assert_eq!(answer?.lines().next(), Some(heading));
            assert!(meter.trace.names().contains(&tool));
            assert_eq!(json!(meter.trace.take_mark()), marker);
            let review = json!(meter.trace.take_review());
            if limit == 1 {
                assert!(meter.managed);
                assert_eq!(review["marker"], "linked");
                assert!(data::list(&requests[0]["tools"]).is_empty());
            } else {
                let spec = data::list(&requests[0]["tools"])
                    .iter()
                    .find(|row| row["function"]["name"] == tool)
                    .expect("marker registered");
                let schema = &spec["function"]["parameters"];
                assert_eq!(schema["required"], json!([argument]));
                assert_eq!(schema["additionalProperties"], false);
                assert_eq!(schema["properties"].as_object().unwrap().len(), 1);
                assert!(requests[1]["messages"].to_string().contains("待标记"));
                assert_eq!(review["marker"], "model");
            }
            continue;
        }
        if matches!(mode, "shop" | "retryshelf") {
            assert!(answer?.starts_with("拿下凯尔 · 4 金"));
            let last = requests.last().unwrap();
            assert!(last["messages"].to_string().contains("待标记"));
            if mode == "retryshelf" {
                assert!(meter.reasoning_fallback && !meter.managed);
                assert_eq!(requests[0]["reasoning_effort"], "high");
                assert!(requests[1].get("reasoning_effort").is_none());
                assert!(last.get("reasoning_effort").is_none());
                assert_eq!(last["tool_choice"], "none");
            }
            assert_eq!(
                json!(meter.trace.take_mark()),
                json!({"kind":"shop","id":"k"})
            );
            assert_eq!(json!(meter.trace.take_review())["action"], "buy");
            continue;
        }
        assert_eq!(answer?, "先留钱，不刷新\n留40金，凯尔来再拿");
        let schedule = json!(meter.trace.take_review());
        assert_eq!(schedule["action"], "hold");
        assert_eq!(
            schedule["after"],
            if mode == "direct" {
                json!(8)
            } else {
                Value::Null
            }
        );
        let last = requests.last().unwrap();
        if mode == "compare" {
            assert_eq!(
                requests[0]["tool_choice"]["function"]["name"],
                "compare_tempo"
            );
            assert_eq!(meter.reasoning_sent, "medium");
            assert_eq!(requests[0]["reasoning_effort"], "medium");
            assert_ne!(
                requests[1]["tool_choice"]["function"]["name"],
                "compare_tempo"
            );
            assert!(requests[1]["messages"].to_string().contains("有限刷新"));
            assert!(requests[1]["messages"].to_string().contains("本轮到期"));
        } else if matches!(mode, "fallback" | "higheffort") {
            assert_eq!(meter.reasoning_sent, "high");
            assert_eq!(requests[0]["reasoning_effort"], "high");
            if mode == "fallback" {
                assert!(!data::list(&last["tools"]).is_empty());
                assert!(last.get("reasoning_effort").is_none());
                assert!(meter.reasoning_fallback);
            }
        } else if mode == "native" {
            assert_ne!(requests[0]["tool_choice"], "required");
            assert_eq!(last["tool_choice"], "none");
            let ids = data::list(&last["messages"])
                .iter()
                .filter(|m| m["role"] == "tool")
                .filter_map(|m| m["tool_call_id"].as_str())
                .collect::<Vec<_>>();
            if limit == 3 {
                assert_eq!(ids, ["turn", "cost", "alt", "check"])
            } else {
                assert_eq!(ids, ["turn"])
            }
        } else if mode != "direct" {
            assert!(data::list(&last["tools"]).is_empty());
        }
        assert_eq!(
            meter.managed,
            matches!(mode, "unsupported" | "managed" | "rejectboth")
        );
        assert!(requests[0]["messages"].to_string().contains("三回合规划"));
        assert_eq!(
            meter
                .trace
                .names()
                .iter()
                .filter(|&&name| name == "read_state")
                .count(),
            1
        );
        assert!(last["messages"].to_string().contains("凯尔"));
    }
    Ok(())
}

#[test]
fn comp_plan_rechecks_roles_copies_and_shared_components() -> Result<()> {
    let mut db = library();
    let lib = Arc::make_mut(&mut db);
    lib["items"] = json!([{"id":"item","name":"板甲","synthesis1":"vest","synthesis2":"vest"}]);
    lib["comps"][0]["equips"] = json!([{"heroId":"k","equipId":"item"}]);
    let mut b = board();
    b["lock"] = json!("A");
    b["items"] = json!(["vest", "vest"]);
    b["units"] = json!(["s", "k"]);
    b["pieces"] = json!([["k", false, 2], ["k", true, 1]]);
    b["adapt"] = json!({"target":8,"seek":"k","focus":"k","front":"s","support":"NEVER_SEND",
        "seen":3,"contested":true,"gear":["item","item","NEVER_SEND"]});
    let check = |b: &Value| -> Result<Value> {
        let tools = tools::Tools::new(
            PathBuf::new(),
            db.clone(),
            b.clone(),
            &tools::Trace::default(),
        )?;
        let result = tokio::runtime::Builder::new_current_thread()
            .build()?
            .block_on(tools.route.run(json!({})))?;
        Ok(result.as_json().unwrap()["本阵容运营"].clone())
    };
    let plan = check(&b)?;
    assert_eq!(plan["优先补强"], "凯尔");
    assert_eq!(plan["核对持有张数"], 4);
    assert_eq!(plan["目标适配的已有或可合装备"], json!(["板甲"]));
    assert_eq!(plan["近期对手持有估计"], 3);
    assert!(plan["优先追三"].is_null() && plan["前排"].is_null() && plan["副核"].is_null());
    assert!(!plan.to_string().contains("NEVER_SEND"));
    b["pieces"][1][2] = Value::Null;
    b["items"] = json!(["vest"]);
    let unknown = check(&b)?;
    assert!(unknown["核对持有张数"].is_null());
    assert_eq!(unknown["目标适配的已有或可合装备"], json!([]));
    b["adapt"]["seek"] = json!("s");
    let invalid = check(&b)?;
    assert!(invalid["优先补强"].is_null() && invalid["近期对手持有估计"].is_null());
    b["adapt"] = Value::Null;
    assert!(check(&b)?.is_null());
    Ok(())
}

#[test]
fn personal_formation_is_separate_from_samples_and_ownership() -> Result<()> {
    let mut db = library();
    Arc::make_mut(&mut db)["items"] = json!([{"id":"i","name":"大剑"}]);
    let mut b = board();
    b["lock"] = json!("imported");
    b["lineup"] = json!(["k"]);
    b["candidates"][0]["id"] = json!("imported");
    b["transition"] = json!(["s"]);
    b["formation"] = json!({"index":1,"level":6,"carry":"s","slots":[["s",1,3,2,["i"]]]});
    b["units"] = json!([]);
    b["pieces"] = json!([]);
    b["shop"] = json!(["s"]);
    b["buyable"] = json!(["s"]);
    b["gold"] = json!(12);
    let make = |input: &Value| {
        tools::Tools::new(
            PathBuf::new(),
            db.clone(),
            input.clone(),
            &tools::Trace::default(),
        )
    };
    for (key, value) in [
        ("/formation/level", json!(8)),
        ("/formation/index", json!(2)),
        ("/formation/slots/0/4", json!(["outside"])),
        ("/formation/slots/0/2", json!(8)),
        ("/formation/carry", json!("k")),
        ("/transition", json!(["k"])),
    ] {
        let mut bad = b.clone();
        *bad.pointer_mut(key).unwrap() = value;
        assert!(make(&bad).is_err(), "{key}");
    }
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let t = make(&b)?;
            let read = t.read.run(json!({})).await?;
            let state = &read.as_json().unwrap()["棋盘"];
            assert_eq!(state["本阶段棋盘"]["主C"], "斯维因");
            assert_eq!(state["持有"], json!([]));
            assert_eq!(state["目标弈子"], json!(["凯尔"]));
            let buy = r#"{"action":"buy","target":"斯维因","reason":"补中期前排"}"#;
            assert!(t.finish(buy).await.is_ok());
            b["gold"] = json!(1);
            assert!(make(&b)?.finish(buy).await.is_err());
            b["gold"] = json!(12);
            b["formation"] = Value::Null;
            assert!(make(&b)?.finish(buy).await.is_err());
            Ok(())
        })
}

#[test]
fn selected_stage_and_spending_are_checked_against_this_board() -> Result<()> {
    let mut db = library();
    Arc::make_mut(&mut db)["comps"][0]["steps"] = json!([
        {"peopleNum":7,"builds":[
            {"sampleCount":21,"heroes":[{"heroBaseId":"s"}]},
            {"sampleCount":10,"heroes":[{"heroBaseId":"k"}]}
        ]}
    ]);
    let mut b = board();
    b["shop"] = json!(["s"]);
    b["buyable"] = json!(["s"]);
    b["units"] = json!([]);
    b["lock"] = json!("A");
    b["transition"] = json!(["s"]);
    b["gold"] = json!(56);
    let make = |b: &Value| {
        tools::Tools::new(
            PathBuf::new(),
            db.clone(),
            b.clone(),
            &tools::Trace::default(),
        )
    };
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let buy = r#"{"action":"buy","target":"斯维因","reason":"补七级过渡"}"#;
            let t = make(&b)?;
            let plan = t.route.run(json!({})).await?;
            let stage = &plan.as_json().unwrap()["当前人口样本"];
            assert_eq!(stage["未见持有"], json!(["斯维因"]));
            assert_eq!(stage["样本数"], 21);
            assert!(t.finish(buy).await.is_ok());
            for gold in [json!(null), json!(1)] {
                let mut poor = b.clone();
                poor["gold"] = gold;
                let t = make(&poor)?;
                assert!(t.finish(buy).await.is_err());
                let read = t.read.run(json!({})).await?;
                assert_eq!(read.as_json().unwrap()["棋盘"]["阵容与过渡可拿"], json!([]));
            }
            assert!(t
                .finish(r#"{"action":"roll","amount":1,"reason":"预留凯尔费用"}"#)
                .await
                .is_ok());
            for invalid in [
                r#"{"action":"roll","amount":2,"reason":"预留凯尔费用"}"#,
                r#"{"action":"roll","reason":"预留凯尔费用"}"#,
                r#"{"action":"hold","reason":"等赢。"}"#,
                r#"{"action":"hold","reason":"等来牌！"}"#,
                r#"{"action":"hold","reason":"看情况。"}"#,
                r#"{"action":"hold","reason":"先稳血"}"#,
            ] {
                assert!(t.finish(invalid).await.is_err());
            }
            for ids in [json!(["k"]), json!(["s", "k"]), json!(["NEVER_SEND"])] {
                b["transition"] = ids;
                assert!(make(&b)?.finish(buy).await.is_err());
            }
            b["transition"] = json!(["s"]);
            b["level"] = json!(6);
            assert!(make(&b)?.finish(buy).await.is_err());
            b["lock"] = json!("");
            assert!(make(&b)?.finish(buy).await.is_err());
            Ok(())
        })
}

#[test]
fn markers_are_scoped_to_one_validated_decision() -> Result<()> {
    let mut b = board();
    b["units"] = json!(["k", "s"]);
    b["pieces"] = json!([["k", false, 2], ["s", false, 1]]);
    b["marks"] = json!([{"kind":"position","id":"k","row":4,"col":7},
        {"kind":"equip","id":"k","item":"2010"}]);
    b["items"] = json!(["2010"]);
    let mut db = library();
    Arc::make_mut(&mut db)["items"] = json!([{"id":"2010","name":"青龙刀"}]);
    let trace = tools::Trace::default();
    let make = |input: &Value| tools::Tools::new(PathBuf::new(), db.clone(), input.clone(), &trace);
    let hold = r#"{"action":"hold","reason":"凯尔换侧，避开对方主力"}"#;
    let place = json!({"kind":"position","hero":"凯尔","row":4,"col":1});
    let equip = json!({"kind":"equip","hero":"凯尔","item":"青龙刀"});
    b["occupied"] = json!([[4, 3]]);
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let turn = make(&b)?;
            for invalid in [
                json!({"row":0}),
                json!({"row":3}),
                json!({"col":8}),
                json!({"col":3}),
                json!({"hero":"斯维因"}),
                json!({"x":340}),
            ] {
                let mut args = place.clone();
                args.as_object_mut()
                    .unwrap()
                    .extend(invalid.as_object().unwrap().clone());
                assert_eq!(
                    turn.mark.run(args).await?.as_json().unwrap()["valid"],
                    false
                );
            }
            let call = turn.mark.run(place.clone()).await?;
            assert_eq!(call.as_json().unwrap()["valid"], true);
            assert!(trace.take_mark().is_none());
            turn.finish(hold).await?;
            assert_eq!(
                json!(trace.take_mark()),
                json!({"kind":"position","id":"k","row":4,"col":1})
            );
            turn.mark.run(equip.clone()).await?;
            turn.finish(hold).await?;
            assert_eq!(
                json!(trace.take_mark()),
                json!({"kind":"equip","id":"k","item":"2010"})
            );
            turn.mark.run(place.clone()).await?;
            assert!(turn.finish("invalid").await.is_err());
            assert!(trace.take_mark().is_none());
            b["items"] = json!([]);
            let no_item = make(&b)?.mark.run(equip).await?;
            assert_eq!(no_item.as_json().unwrap()["valid"], false);
            b["pieces"] = json!([["k", true, 1], ["s", false, 1]]);
            let bench = make(&b)?.mark.run(place).await?;
            assert_eq!(bench.as_json().unwrap()["valid"], false);
            b["level"] = json!(1);
            b["deployment"] = json!(["k", "s"]);
            b["marks"] = json!([{"kind":"deploy","id":"k","off":"s"}]);
            let second = tools::Trace::default();
            let pair = tools::Tools::new(PathBuf::new(), db.clone(), b.clone(), &second)?;
            let proposal = json!({"kind":"deploy","hero":"凯尔"});
            pair.mark.run(proposal.clone()).await?;
            pair.finish(hold).await?;
            assert!(second.take_mark().is_none());
            let deploy = pair.mark.run(proposal).await?;
            assert_eq!(deploy.as_json().unwrap()["valid"], true);
            pair.finish(r#"{"action":"deploy","reason":"凯尔换下过渡牌"}"#)
                .await?;
            assert_eq!(
                json!(second.take_mark()),
                json!({"kind":"deploy","id":"k","off":"s"})
            );
            Ok(())
        })
}

#[test]
fn checked_pair_and_timing_bound_the_agent() -> Result<()> {
    let mut b = board();
    b["shop"] = json!([]);
    b["level"] = json!(1);
    b["units"] = json!(["k", "s"]);
    b["pieces"] = json!([["k", true, 1], ["s", false, 1]]);
    b["deployment"] = json!(["k", "s"]);
    let make = |b: &Value| {
        tools::Tools::new(
            PathBuf::new(),
            library(),
            b.clone(),
            &tools::Trace::default(),
        )
    };
    let deploy = r#"{"action":"deploy","reason":"换下过渡牌，补目标主力"}"#;
    let roll = r#"{"action":"roll","amount":2,"reason":"留钱买凯尔"}"#;
    let level = r#"{"action":"level","reason":"补一个人口"}"#;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            assert!(make(&b)?.finish(deploy).await?.contains("下斯维因，上凯尔"));
            for pieces in [
                json!([["k", true, 1], ["s", false, 2]]),
                json!([["k", true, null], ["s", false, 1]]),
                json!([["k", false, 1], ["s", true, 1]]),
                json!([["k", true, 1], ["k", true, 1], ["s", false, 1]]),
            ] {
                b["pieces"] = pieces;
                assert!(make(&b)?.finish(deploy).await.is_err());
            }
            b["pieces"] = json!([]);
            b["units"] = json!([]);
            b["level"] = json!(8);
            b["gold"] = json!(74);
            b["timing"] = json!({"id":"k","max":2,"keep":54,"level":false});
            assert!(make(&b)?.finish(roll).await?.contains("找凯尔 · 70 金停"));
            let planned = make(&b)?.route.run(json!({})).await?;
            let burst = &planned.as_json().unwrap()["本轮搜牌"];
            assert_eq!(burst["找"], "凯尔");
            assert_eq!(burst["停手金币"], 70);
            assert!(make(&b)?.finish(&roll.replace(":2", ":3")).await.is_err());
            assert!(make(&b)?.finish(level).await.is_err());
            b["timing"]["id"] = json!("s");
            assert!(make(&b)?.finish(roll).await.is_err());
            b["timing"] = json!({"id":"","max":0,"keep":0,"level":true});
            assert!(make(&b)?.finish(level).await.is_ok());
            assert!(make(&b)?.finish(roll).await.is_err());
            b["gold"] = json!(73);
            assert!(make(&b)?.finish(level).await.is_err());
            Ok(())
        })
}

#[test]
fn shop_comparisons_protect_a_real_upgrade_without_counting_shelf_copies() -> Result<()> {
    let mut db = library();
    Arc::make_mut(&mut db)["comps"][0]["heroes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"heroId":"s","heroName":"斯维因","heroStarNum":3}));
    let mut b = board();
    b["gold"] = json!(60);
    b["xp"] = json!([0, 60]);
    b["shop"] = json!(["s", "s"]);
    b["buyable"] = json!(["s"]);
    let make = |b: &Value| {
        tools::Tools::new(
            PathBuf::new(),
            db.clone(),
            b.clone(),
            &tools::Trace::default(),
        )
    };
    let roll = r#"{"action":"roll","amount":1,"reason":"找凯尔补主力"}"#;
    let level = r#"{"action":"level","reason":"补一个人口"}"#;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for pieces in [
                json!([["s", true, 1]]),
                json!([["s", true, 1], ["s", false, null]]),
                json!([["s", true, 2]]),
            ] {
                b["pieces"] = pieces;
                let t = make(&b)?;
                let read = t.read.run(json!({})).await?;
                let cases = &read.as_json().unwrap()["棋盘"]["各单买一张试算"];
                assert_eq!(cases.as_array().unwrap().len(), 1);
                assert!(cases[0]["可合星"].is_null());
                assert!(t.finish(roll).await.is_ok());
            }
            b["pieces"] = json!([["s", true, 1], ["s", false, 1]]);
            let t = make(&b)?;
            let read = t.read.run(json!({})).await?;
            let option = &read.as_json().unwrap()["棋盘"]["各单买一张试算"][0];
            assert_eq!(option["可合星"], 2);
            assert_eq!(option["买后"], 58);
            assert_eq!(option["保留预算升级还差"], 52);
            assert_eq!(
                read.as_json().unwrap()["三回合规划"]["下轮复核"]["保留主力费用后可刷新"],
                0
            );
            assert!(t.finish(roll).await.is_err());
            assert!(t.finish(level).await.is_err());
            assert!(t
                .finish(r#"{"action":"buy","target":"斯维因","reason":"合两星，先不刷"}"#)
                .await
                .is_ok());
            let mut partial = b.clone();
            partial["field_count"] = json!(2);
            partial["bench_count"] = json!(2);
            for badges in [json!([2, 2]), json!([0, 2]), json!([1]), json!([])] {
                partial["unnamed_stars"] = badges;
                let t = make(&partial)?;
                let read = t.read.run(json!({})).await?;
                let offer = &read.as_json().unwrap()["棋盘"]["各单买一张试算"][0];
                assert_eq!(offer["可合星"], "可合星，买后核对最终星级");
                assert!(t.finish(roll).await.is_err());
                assert!(t.finish(level).await.is_err());
            }
            partial["unnamed_stars"] = json!([1, 2]);
            let read = make(&partial)?.read.run(json!({})).await?;
            assert_eq!(
                read.as_json().unwrap()["棋盘"]["各单买一张试算"][0]["可合星"],
                2
            );
            b["pieces"] = json!([
                ["s", true, 1],
                ["s", false, 1],
                ["s", false, 2],
                ["s", true, 2]
            ]);
            b["gold"] = json!(51);
            let read = make(&b)?.read.run(json!({})).await?;
            let option = &read.as_json().unwrap()["棋盘"]["各单买一张试算"][0];
            assert_eq!(option["可合星"], 3);
            assert_eq!(option["少息"], 1);
            b["shop"] = json!(["k"]);
            b["buyable"] = json!(["k"]);
            b["gold"] = json!(60);
            assert!(make(&b)?.finish(roll).await.is_err());
            b["gold"] = json!(64);
            assert!(make(&b)?.finish(level).await.is_ok());
            b["shop"] = json!([]);
            assert!(make(&b)?.finish(roll).await.is_ok());
            Ok(())
        })
}

#[test]
fn unlock_gates_and_special_traits_reach_agent() -> Result<()> {
    let mut lib = library();
    let db = Arc::make_mut(&mut lib);
    db["set"] = json!(19);
    db["heroes"][0]["unlock"] = json!("7级起;4个不同的【五杀乐队】或【迅击鼓手】弈子。");
    db["comps"][0]["traits"] = json!([{"name":"五杀乐队"}]);
    db["traits"][0]["rule"] = json!("战斗机制");
    db["augments"] = json!([{"id":"3","descText":"获得五杀乐队棱彩任务","name":"棱彩巡演"}]);
    let mut b = board();
    b["shop"] = json!([]);
    b["progress"] = json!({"k":"4/4 人"});
    b["augments"] = json!(["3"]);
    let create = |input: &Value| {
        tools::Tools::new(
            std::env::temp_dir().join("buddy-no-database"),
            lib.clone(),
            input.clone(),
            &tools::Trace::default(),
        )
    };
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            b["gold"] = json!(56);
            let t = create(&b)?;
            let state = t.read.run(json!({})).await?;
            let info = &state.as_json().unwrap()["棋盘"]["赛季机制"];
            assert_eq!(info["解锁任务"][0]["状态"], "解锁未确认");
            assert_eq!(info["解锁任务"][0]["当前估计"], "4/4 人");
            assert_eq!(info["羁绊"][0]["机制"], "战斗机制");
            assert_eq!(info["已选棱彩任务"][0]["强化"], "棱彩巡演");
            let roll = r#"{"action":"roll","amount":1,"reason":"搜凯尔"}"#;
            assert!(t.finish(roll).await.is_err());
            b["readings"] = json!([{"id":"k","current":3,"total":4,"stale":true}]);
            let panel = create(&b)?.read.run(json!({})).await?;
            let goal = &panel.as_json().unwrap()["棋盘"]["赛季机制"]["解锁任务"][0]["任务栏"];
            assert_eq!(goal["当前"], 3);
            assert_eq!(goal["上次读数"], true);
            for row in [
                json!({"id":"k","current":4,"total":4}),
                json!({"id":"k","current":3,"total":4,"done":true}),
                json!({"id":"k","current":9,"total":9,"done":true}),
            ] {
                b["readings"] = json!([row]);
                assert!(create(&b)?.finish(roll).await.is_err());
            }
            b["readings"] = json!([{"id":"k","done":true}]);
            assert!(create(&b)?.finish(roll).await.is_ok());
            b["readings"] = json!([]);
            b["confirmed"] = json!(["k"]);
            assert!(create(&b)?.finish(roll).await.is_ok());
            b["confirmed"] = json!([]);
            b["shop"] = json!(["k"]);
            b["choices"] = json!(["3"]);
            b["augments"] = json!([]);
            let seen = create(&b)?.read.run(json!({})).await?;
            let info = &seen.as_json().unwrap()["棋盘"]["赛季机制"];
            assert_eq!(info["解锁任务"][0]["状态"], "在商店，尚未持有");
            assert_eq!(info["候选未选"][0]["强化"], "棱彩巡演");
            assert_eq!(info["已选棱彩任务"], json!([]));
            Ok::<_, anyhow::Error>(())
        })?;
    Ok(())
}

#[test]
fn sea_bridge_rechecks_the_projected_team_and_current_positions() -> Result<()> {
    let db = Arc::new(serde_json::from_str::<Value>(include_str!(
        "../../../tests/smeech.json"
    ))?);
    let mut b = board();
    b["lock"] = json!("imported");
    b["candidates"][0]["id"] = json!("imported");
    b["level"] = json!(9);
    b["lineup"] = json!(["5564", "5567", "5553", "3559", "4559", "2556", "3557", "5559"]);
    b["smeech"] = json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554", "2553"]);
    b["units"] = json!([
        "2564", "1560", "1550", "2550", "2551", "1562", "2556", "3554", "5553", "4561", "2558",
        "2553"
    ]);
    b["pieces"] = Value::Array(
        crate::data::list(&b["units"])
            .iter()
            .enumerate()
            .map(|(i, id)| json!([id, i >= 9, 1]))
            .collect(),
    );
    b["shop"] = json!([]);
    b["buyable"] = json!([]);
    b["deployment"] = json!(["4561", "2556"]);
    b["sequence"] = json!([["4561", "2556"], ["2558", "5553"], ["2553", "3554"]]);
    let make = |input: Value| {
        tools::Tools::new(PathBuf::new(), db.clone(), input, &tools::Trace::default())
    };
    let mut wrong = b.clone();
    wrong["lineup"][7] = json!("1551");
    assert!(make(wrong).is_err());
    let mut wrong = b.clone();
    wrong["smeech"][8] = json!("3558");
    assert!(make(wrong).is_err());
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let deploy = r#"{"action":"deploy","reason":"梅尔补法师，换后重新核对"}"#;
            let tools = make(b.clone())?;
            let state = tools.read.run(json!({})).await?;
            let plan = &state.as_json().unwrap()["棋盘"]["史密奇专项"];
            assert_eq!(plan["凑齐后预计羁绊"].as_array().unwrap().len(), 10);
            assert!(plan["过渡"].as_str().unwrap().contains("艾希"));
            assert!(plan["成型搭配"]
                .as_str()
                .unwrap()
                .contains("努努和威朗普与加里奥"));
            assert!(tools.finish(deploy).await?.starts_with("下贾克斯，上梅尔"));
            for (name, val) in [
                ("sequence", json!([["4561", "2556"]])),
                (
                    "sequence",
                    json!([["4561", "2556"], ["2558", "5553"], ["2558", "3554"]]),
                ),
                ("deployment", json!(["2553", "3554"])),
                (
                    "readings",
                    json!([{"id":"7552","current":9,"total":9,"done":false}]),
                ),
            ] {
                let mut bad = b.clone();
                bad[name] = val;
                assert!(make(bad)?.finish(deploy).await.is_err(), "{name}");
            }
            let mut spare = b.clone();
            spare["pieces"]
                .as_array_mut()
                .unwrap()
                .push(json!(["2551", true, 1]));
            assert!(make(spare.clone())?.finish(deploy).await.is_ok());
            spare["pieces"][12][0] = json!("2556");
            assert!(make(spare)?.finish(deploy).await.is_err());
            let mut bad = b.clone();
            bad["pieces"][6][2] = json!(3);
            assert!(make(bad)?.finish(deploy).await.is_err());
            let mut early = b.clone();
            early["level"] = json!(6);
            early["round"] = json!("3-2");
            early["pieces"] = json!([]);
            early["units"] = json!([]);
            early["shop"] = json!(["2551", "2553", "5564"]);
            early["buyable"] = early["shop"].clone();
            early["sequence"] = json!([]);
            early["deployment"] = Value::Null;
            let opener = make(early.clone())?;
            let mut after = early.clone();
            after["shop"] = json!([]);
            after["buyable"] = json!([]);
            after["readings"] = json!([{"id":"2551","seen":true,"done":true}]);
            let read = make(after)?.read.run(json!({})).await?;
            let status = &read.as_json().unwrap()["棋盘"]["史密奇专项"]["过渡"];
            assert!(status.as_str().unwrap().contains("艾希已解锁"));
            assert!(!status.as_str().unwrap().contains("带两件装备"));
            assert!(opener
                .finish(r#"{"action":"buy","target":"艾希","reason":"过渡开海之歌"}"#)
                .await?
                .contains("艾希"));
            assert!(opener
                .finish(r#"{"action":"buy","target":"伊泽瑞尔","reason":"提前备解锁牌"}"#)
                .await
                .is_err());
            assert!(opener
                .finish(r#"{"action":"buy","target":"崔斯特","reason":"提早囤五费"}"#)
                .await
                .is_err());
            let mut late = b.clone();
            late["level"] = json!(10);
            late["units"] = json!([
                "5564", "5567", "5553", "3557", "3559", "4559", "5559", "2556", "7552", "3566"
            ]);
            late["pieces"] = Value::Array(
                crate::data::list(&late["units"])
                    .iter()
                    .enumerate()
                    .map(|(i, id)| json!([id, i >= 9, 1]))
                    .collect(),
            );
            late["deployment"] = json!(["3566", null]);
            late["sequence"] = json!([["3566", null]]);
            assert!(make(late.clone())?
                .finish(r#"{"action":"deploy","reason":"补舞者"}"#)
                .await?
                .contains("佛耶戈"));
            let mut wrong = late.clone();
            wrong["pieces"][9][0] = json!("1551");
            wrong["units"][9] = json!("1551");
            wrong["sequence"] = json!([["1551", null]]);
            wrong["deployment"] = json!(["1551", null]);
            assert!(make(wrong)?.finish(deploy).await.is_err());
            late["pieces"][5][1] = json!(true);
            assert!(make(late)?.finish(deploy).await.is_err());
            early["round"] = json!("4-5");
            early["level"] = json!(8);
            early["shop"] = json!([]);
            early["timing"] = json!({"level":true,"id":"","keep":0,"max":0});
            early["units"] =
                json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554"]);
            early["gold"] = json!(31);
            let level = r#"{"action":"level","reason":"升九后能留出伊泽瑞尔和史密奇的费用"}"#;
            assert!(make(early.clone())?.finish(level).await.is_ok());
            early["gold"] = json!(30);
            assert!(make(early.clone())?.finish(level).await.is_err());
            let mut current = (*db).clone();
            current["heroes"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|h| h["id"] == "7552")
                .unwrap()["price"] = json!(7);
            let current = Arc::new(current);
            for gold in [32, 33] {
                early["gold"] = json!(gold);
                let tools = tools::Tools::new(
                    PathBuf::new(),
                    current.clone(),
                    early.clone(),
                    &tools::Trace::default(),
                )?;
                assert_eq!(tools.finish(level).await.is_ok(), gold >= 33);
            }
            Ok(())
        })
}
