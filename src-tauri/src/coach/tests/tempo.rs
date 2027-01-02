use super::*;

fn make(input: Value) -> Result<tools::Tools> {
    let mut db = (*library()).clone();
    db["set"] = json!(19);
    db["hex"] = json!({"30009":"投资++","20009":"投资+","3008":"升级咯！","30028":"上进心","1003":"花到上头"});
    db["augments"] =
        json!([{"id":"30009","name":"投资++","descText":"每满10金币获得1次永久的刷新"}]);
    tools::Tools::new(
        PathBuf::new(),
        Arc::new(db),
        input,
        &tools::Trace::default(),
    )
}
#[test]
fn checked_action_cannot_carry_an_extra_spend_in_its_explanation() -> Result<()> {
    tokio::runtime::Builder::new_current_thread().build()?.block_on(async {
        let mut input = board();
        input["level"] = json!(8);
        input["hp"] = json!(28);
        input["gold"] = json!(85);
        input["augments"] = json!(["30009"]);
        let buy = make(input.clone())?;
        let answer = buy.finish(r#"{"action":"buy","target":"凯尔","reason":"现在连续刷五次再升九，搜到两星为止。"}"#).await?;
        assert!(answer.starts_with("拿下凯尔 · 4 金\n"));
        assert!(answer.contains("剩 81 金") && answer.contains("投资的 80 金"));
        assert!(!answer.contains(['刷','搜','升']));
        for reason in ["主力已有合适装备，刷新会错过这张。", "先不刷，买后核对星级和备战席。"] {
            let raw = json!({"action":"buy","target":"凯尔","reason":reason});
            assert_eq!(buy.finish(&raw.to_string()).await?, format!("拿下凯尔 · 4 金\n{reason}"));
        }
        let hold = buy.finish(r#"{"action":"hold","reason":"先花钱升人口。"}"#).await?;
        assert!(hold.starts_with("先留钱，不刷新\n"));
        assert!(hold.contains("80 金还差") && !hold.contains("先花钱"));

        input["gold"] = json!(45);
        input["shop"] = json!([]);
        input["augments"] = json!([]);
        let plain = make(input.clone())?.finish(r#"{"action":"roll","amount":1,"reason":"还可以再刷五次。"}"#).await?;
        assert!(plain.starts_with("最多刷新 1 次 · 留 43 金\n") && plain.contains("43 金停手"),"{plain}");
        input["timing"] = json!({"level":false,"id":"k","max":3,"keep":39});
        for extra in ["现在就刷五次，再升九级。","保到 39 金，继续刷。","再Ｄ５次","先不刷，直接上9。","不要刷新。",
            "如果这轮没来，继续搜到两星。","这轮连按F升级","再买一张斯维因","冲八后继续 d 到 20 金"] {
            let raw = json!({"action":"roll","amount":1,"reason":format!("主力还差一张。{extra}")});
            let text = make(input.clone())?.finish(&raw.to_string()).await?;
            assert!(text.starts_with("最多 D 1 次找凯尔 · 43 金停\n主力还差一张。"),"{text}");
            assert!(text.contains("最多花 2 金") && text.contains("43 金停手") && !text.contains(extra),"{text}");
        }
        let roll = make(input)?;
        for reason in ["凯尔只差一张，见牌就停。","前排不足，等血量变化后再核对升级预算。","有对子且同行多，先不刷，等来牌复核。"] {
            let raw = json!({"action":"hold","reason":reason});
            assert_eq!(roll.finish(&raw.to_string()).await?,format!("先留钱，不刷新\n{reason}"));
        }
        for extra in ["立即拉八","马上买凯尔","再 D 两次","先刷再存钱"] {
            let raw = json!({"action":"hold","reason":extra});
            let text = roll.finish(&raw.to_string()).await?;
            assert!(!text.contains(extra) && text.contains("45 金"),"{text}");
        }
        // A safe reason cannot make an invalid action valid.
        assert!(roll.finish(r#"{"action":"roll","amount":4,"reason":"有对子且同行多。"}"#).await.is_err());
        Ok::<_,anyhow::Error>(())
    })
}
#[test]
fn coach_protects_investments_on_every_spend_path() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for (gold, xp, cost, threshold, ok) in [
                (108, [4, 60], 56, 136, false),
                (81, [33, 60], 28, 108, false),
                (136, [4, 60], 56, 136, true),
            ] {
                let mut input = board();
                input["augments"] = json!(["30009"]);
                input["gold"] = json!(gold);
                input["xp"] = json!(xp);
                input["shop"] = json!([]);
                input["timing"] = json!({"level":true,"max":0,"keep":0,"id":""});
                let tools = make(input)?;
                let budget = tools.money.run(json!({})).await?;
                let money = budget.as_json().unwrap();
                assert_eq!(money["升级目标金币"], threshold);
                assert_eq!(money["升下一级预计费用"], cost);
                assert_eq!(money["本轮可升级"], ok);
                assert_eq!(
                    tools
                        .finish(r#"{"action":"level","reason":"升一级补前排"}"#)
                        .await
                        .is_ok(),
                    ok
                );
                let compare = tools.tempo.run(json!({})).await?;
                let facts = compare.as_json().unwrap();
                assert_eq!(facts["当前局势"]["投资"]["保留金币"], 80);
                assert_eq!(facts["升一级"]["现可执行"], ok);
                assert_eq!(facts["守息"]["利息"], 5);
                if !ok {
                    let line = tools
                        .finish(r#"{"action":"hold","reason":"立即花钱升人口"}"#)
                        .await?;
                    assert!(!line.contains("立即花钱"));
                    assert!(line.contains(&format!("80 金还差 {} 金", threshold - gold)));
                }
            }
            let mut input = board();
            input["investment_group"] = json!(true);
            input["gold"] = json!(83);
            let t = make(input.clone())?;
            let state = t.read.run(json!({})).await?;
            let checked = &state.as_json().unwrap()["棋盘"];
            assert_eq!(checked["局势"]["投资"]["同图标档位待核对"], true);
            assert_eq!(checked["已选强化"], json!([]));
            assert_eq!(checked["阵容与过渡可拿"], json!([]));
            let mut resolved = input.clone();
            resolved["augments"] = json!(["30009"]);
            let state = make(resolved)?.read.run(json!({})).await?;
            let invest = &state.as_json().unwrap()["棋盘"]["局势"]["投资"];
            assert_eq!(invest["同图标档位待核对"], false);
            assert_eq!(invest["保留金币"], 80);
            assert!(t
                .finish(r#"{"action":"buy","target":"凯尔","reason":"牌来了"}"#)
                .await
                .is_err());
            assert!(
                t.tempo.run(json!({"buy":"凯尔"})).await?.as_json().unwrap()["错误"].is_string()
            );
            input["gold"] = json!(84);
            assert!(make(input.clone())?
                .finish(r#"{"action":"buy","target":"凯尔","reason":"买完还留80"}"#)
                .await
                .is_ok());
            input["shop"] = json!([]);
            input["gold"] = json!(78);
            let t = make(input.clone())?;
            assert!(t
                .finish(r#"{"action":"level","reason":"提前升人口"}"#)
                .await
                .is_err());
            assert!(t
                .finish(r#"{"action":"roll","amount":2,"reason":"搜两下"}"#)
                .await
                .is_err());
            assert!(!t
                .finish(r#"{"action":"hold","reason":"立即花钱升人口"}"#)
                .await?
                .contains("立即花钱"));
            input["investment_group"] = json!(false);
            input["choices"] = json!(["30009"]);
            let choice = make(input.clone())?.read.run(json!({})).await?;
            assert!(choice.as_json().unwrap()["棋盘"]["局势"]["投资"].is_null());
            input["choices"] = json!([]);
            input["augments"] = json!(["3008", "30028", "1003"]);
            input["xp"] = json!([2, 20]);
            let budget = make(input)?.money.run(json!({})).await?;
            let amount = budget.as_json().unwrap();
            assert_eq!(amount["常规利息"], 0);
            assert_eq!(amount["升下一级预计费用"], 9);
            Ok::<_, anyhow::Error>(())
        })
}

#[test]
fn next_personal_stage_only_validates_the_owned_fill() -> Result<()> {
    let mut db = library();
    for n in 1..=4 {
        Arc::make_mut(&mut db)["heroes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":n.to_string(),"name":format!("弈子{n}"),"price":1}));
    }
    let mut input = board();
    input["lock"] = json!("imported");
    input["lineup"] = json!(["k"]);
    input["candidates"][0]["id"] = json!("imported");
    input["units"] = json!(["k", "1", "2", "3", "4", "s"]);
    input["pieces"] = json!([
        ["k", false, 1],
        ["s", true, 1],
        ["1", false, 1],
        ["2", false, 1],
        ["3", false, 1],
        ["4", false, 1]
    ]);
    input["field_count"] = json!(5);
    input["shop"] = json!([]);
    input["level"] = json!(5);
    input["gold"] = json!(40);
    input["round"] = json!("2-5");
    input["streak"] = json!(3);
    input["xp"] = json!([2, 20]);
    input["timing"] = json!({"level":true,"id":"","max":0,"keep":0,"rush":true,"fill":"s",
        "fill_formation":{"index":1,"level":6,"carry":"s","slots":[["s",2,3,2,[]]]}});
    let make =
        |b: Value| tools::Tools::new(PathBuf::new(), db.clone(), b, &tools::Trace::default());
    let rt = tokio::runtime::Builder::new_current_thread().build()?;
    let level = r#"{"action":"level","reason":"保连胜，补斯维因"}"#;
    let t = make(input.clone())?;
    let result = rt.block_on(t.tempo.run(json!({})))?;
    assert_eq!(result.as_json().unwrap()["升一级"]["补位"], "斯维因");
    assert!(rt.block_on(t.finish(level)).is_ok());
    assert!(rt
        .block_on(t.finish(r#"{"action":"deploy","reason":"现在上场"}"#))
        .is_err());
    for (path, bad) in [
        ("/timing/fill_formation/level", json!(7)),
        ("/timing/fill_formation/index", json!(2)),
        ("/timing/fill_formation/slots/0/1", json!(7)),
        ("/pieces/1/2", json!(null)),
        ("/pieces/1/1", json!(false)),
        ("/timing/fill_formation", Value::Null),
        ("/gold", json!(39)),
        ("/streak", json!(-3)),
    ] {
        let mut b = input.clone();
        *b.pointer_mut(path).unwrap() = bad;
        assert!(rt.block_on(make(b)?.finish(level)).is_err(), "{path}");
    }
    Ok(())
}

#[test]
fn only_recent_anonymous_observations_can_justify_a_burst() -> Result<()> {
    tokio::runtime::Builder::new_current_thread().build()?.block_on(async{
        let mut db=(*library()).clone();
        for n in 1..=4{
            db["heroes"].as_array_mut().unwrap().push(json!({"id":n.to_string(),"name":format!("弈子{n}"),"price":1}));
        }
        let db=Arc::new(db);
        let new=|input|tools::Tools::new(PathBuf::new(),db.clone(),input,&tools::Trace::default());
        let mut b=board();
        b["units"]=json!(["k","1","2","3","4","s"]);
        b["level"]=json!(6);
        b["gold"]=json!(40);
        b["hp"]=json!(61);
        b["shop"]=json!([]);
        b["field_count"]=json!(6);
        b["pieces"]=json!([["k",false,1],["k",true,1],["1",false,1],["2",false,1],["3",false,1],["4",false,1],["s",false,1]]);
        b["timing"]=json!({"level":false,"id":"k","max":3,"keep":34,"stabilize":true});
        b["prior_turns"]=json!([
            {"round":"4-1","level":6,"hp":70,"action":"hold","ai":"hold","note":"NEVER_SEND","at":"4-2","goal":7,"mode":"check"},
            {"round":"4-3","level":6,"hp":70,"action":"hold","ai":"NEVER_SEND"},
            {"round":"4-1","level":6,"action":"NEVER_SEND"}]);
        let seen=json!({"field":6,"known":6,"strong":3,"round":"4-1","name":"NEVER_SEND","overlap":[["k",3],["NEVER_SEND",8]]});
        b["scouts"]=json!([seen,seen,{"field":6,"known":6,"strong":5,"round":"3-3"}]);
        b["history"]=json!([
            {"round":"3-1","level":4},{"round":"3-7","level":5,"hp":70,"gold":28},
            {"round":"4-1","level":6,"hp":101,"gold":1000},
            {"round":"4-3","level":6},{"round":"65535-1","level":6},
            {"round":"4-2","level":6},{"round":"NEVER_SEND","level":6}]);
        let t=new(b.clone())?;
        let context=t.read.run(json!({})).await?;
        let history=&context.as_json().unwrap()["三回合规划"]["已观测回合"];
        assert_eq!(history,&json!([
            {"阶段":"3-7","等级":5,"血量":70,"金币":28},
            {"阶段":"4-1","等级":6,"血量":null,"金币":null}]));
        assert!(t.compare_before_deciding());
        let data=t.tempo.run(json!({})).await?;
        let report=data.as_json().unwrap();
        assert!(!report.to_string().contains("NEVER_SEND"));
        assert_eq!(report["当前局势"]["可比且人数或星级占优的对手数"],2);
        assert_eq!(report["当前局势"]["近三轮建议非执行记录"].as_array().unwrap().len(),1);
        assert_eq!(report["有限刷新"]["上限"],3);
        let action=r#"{"action":"roll","amount":3,"reason":"有对子且对手星级更高"}"#;
        assert!(t.finish(action).await.is_ok());
        for invalid in ["4-3","3-3","4-0","04-2","11-1","65535-7",""] {
            b["scouts"][0]["round"]=json!(invalid);
            assert!(new(b.clone())?.finish(action).await.is_err(),"{invalid}");
        }
        b["streak"]=json!(-3);
        b["hp"]=json!(50);
        assert!(new(b.clone())?.finish(action).await.is_ok());
        b["pieces"][1][2]=json!(null);
        assert!(new(b)?.finish(action).await.is_err());
        Ok::<_,anyhow::Error>(())
    })
}
