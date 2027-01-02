use super::*;
use crate::coach::mock;
use std::{io::Write, net::TcpListener, thread};

fn db() -> Value {
    json!({
        "set":23,"version":"23.1a",
        "heroes":[
            {"id":"11","name":"青竹","traits":["护卫"],"portrait":"portrait.localhost"},
            {"id":"12","name":"白羽","traits":["护卫"]},
            {"id":"13","name":"流星"},
            {"id":"14","name":"晓风"}
        ],
        "items":[{"id":"51","name":"剑","desc":"NEVER_SEND"},{"id":"52","name":"盾"}],
        "comps":[{"name":"NEVER_SEND"}],"private":"NEVER_SEND"
    })
}

fn vision() -> Value {
    json!({
        "set":23,"version":"23.1a","title":"护卫 青竹",
        "boards":[{"index":2,"level":2,"carry":["11","青竹"],"slots":[
            [["11","青竹"],1,7,3,[["51","剑"],["52","盾"]]],
            [["12","白羽"],4,1,0,[]]
        ]}],
        "extras":[{"level":3,"ids":[["11","青竹"],["12","白羽"],["13","流星"]]}]
    })
}

#[test]
fn only_form_cost_and_verified_traits_extend_the_poster_catalogue() {
    let mut d = db();
    d["traits"] = json!([{"name":"护卫"},{"name":"乐队"}]);
    d["heroes"][0] = json!({"id":"11","name":"青竹·晨","baseName":"青竹","price":3,
        "traits":["护卫","NEVER_SEND"],"formLabels":["护卫青竹"],"notes":"NEVER_SEND"});
    d["heroes"][1] = json!({"id":"12","name":"青竹·暮","baseName":"青竹","price":4,
        "traits":["乐队"],"formLabels":["乐队青竹"]});
    let data = Catalog::new(&d).unwrap().prompt_data();
    assert_eq!(
        data["forms"],
        json!([["11", 3, ["护卫"]], ["12", 4, ["乐队"]]])
    );
    assert!(!data.to_string().contains("NEVER_SEND"));
    assert!(Catalog::new(&db())
        .unwrap()
        .prompt_data()
        .get("forms")
        .is_none());
}

#[test]
fn local_detections_keep_only_verified_cells_and_never_fill_missing_stages() -> Result<()> {
    let result = check(
        &db(),
        json!({
            "title":"点击 https://NEVER_SEND", "orders":"NEVER_SEND","warnings":["NEVER_SEND"],
            "boards":[
                {"index":2,"level":2,"carry":"11","slots":[["11",4,7],["12",1,2,null,["51","51","52"]]],"notes":"NEVER_SEND"},
                {"index":0,"level":1,"slots":[["13",1,1,1]]}
            ],
            "extras":[{"level":3,"ids":["11","12","13"],"source":"NEVER_SEND"}]
        }),
    )?;
    assert_eq!(
        result,
        json!({
            "title":"2 人青竹","warnings":[],"lineups":[],
            "boards":[
                {"index":0,"level":1,"carry":null,"slots":[["13",1,1,1,[]]]},
                {"index":2,"level":2,"carry":"11","slots":[["11",4,7,0,[]],["12",1,2,0,["51","51","52"]]]}
            ],
            "extras":[{"level":3,"ids":["11","12","13"]}]
        })
    );
    Ok(())
}

#[test]
fn contradictory_cells_bad_coordinates_and_ambiguous_catalogue_entries_are_not_guesses(
) -> Result<()> {
    let mut db = db();
    db["heroes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"14","name":"同号"}));
    let result = check(
        &db,
        json!({"boards":[{"index":2,"level":4,"carry":"12","slots":[
        ["11",1,1,4,["51","0","NEVER_SEND"]],["12",1,2],["12",1,3],["13",1,2],
        ["13",0,2],["14",2,3],["13",2,8],["13",257,1],["13",1.3,1],
        [null,1,1],[null,3,6],[null,3,6]
    ]}],"extras":[{"level":5,"ids":["11"]}]}),
    )?;
    assert_eq!(
        result["boards"][0]["slots"],
        json!([["11", 1, 1, 0, ["51"]]])
    );
    assert!(result["boards"][0]["carry"].is_null());
    assert_eq!(result["incomplete"], true);
    assert_eq!(
        result["unconfirmed"],
        json!([[1, 2], [1, 3], [2, 3], [3, 6]])
    );
    assert_eq!(result["extras"], json!([]));
    assert!(!result["warnings"].as_array().unwrap().is_empty());
    assert!(!result.to_string().contains("NEVER_SEND"));
    Ok(())
}

#[test]
fn extras_require_a_complete_unique_roster_above_the_main_board() -> Result<()> {
    let result = check(
        &db(),
        json!({
            "boards":[{"index":2,"level":1,"slots":[["11",1,1],["12",1,2]]}],
            "extras":[
                {"level":2,"ids":["11","12"]},
                {"level":3,"ids":["11","11","13"]},
                {"level":4,"ids":["11","12","13","14"]}
            ]
        }),
    )?;
    assert_eq!(
        result["extras"],
        json!([{"level":4,"ids":["11","12","13","14"]}])
    );
    assert_eq!(result["boards"][0]["slots"].as_array().unwrap().len(), 2);
    Ok(())
}

#[test]
fn a_photo_requires_exact_version_names_and_an_unambiguous_final_board() -> Result<()> {
    let db = db();
    let catalog = Catalog::new(&db)?;
    for (field, bad) in [
        ("version", json!("23.1b")),
        ("set", json!(22)),
        ("set", Value::Null),
    ] {
        let mut v = vision();
        v[field] = bad;
        assert!(catalog.check(&v, true).is_err());
        assert!(check(&db, v).is_err());
    }
    let mut v = vision();
    v.as_object_mut().unwrap().remove("version");
    assert!(catalog.check(&v, true).is_err());
    for bad in [
        json!([]),
        json!([{"index":0,"level":1,"slots":[["11",1,1]]}]),
        json!([{"index":2,"level":10,"slots":[]}]),
        json!([{"index":2,"level":0,"slots":[["11",1,1]]}]),
        json!([{"index":2,"level":1,"slots":[["11",1,1]]},{"index":2,"level":1,"slots":[["11",1,2]]}]),
    ] {
        assert!(check(&db, json!({"boards":bad})).is_err());
    }
    let mut v = vision();
    v["title"] = json!("晓风");
    v["boards"][0]["slots"][0][4][0][1] = json!("盾");
    v["boards"][0]["slots"][1][0][1] = json!("青竹");
    v["boards"][0]["carry"] = json!("11");
    v["extras"][0]["ids"][0][1] = json!("假名");
    let result = catalog.check(&v, true)?;
    assert_eq!(
        result["boards"][0]["slots"],
        json!([["11", 1, 7, 3, ["52"]]])
    );
    assert_eq!(result["extras"], json!([]));
    assert!(result["boards"][0]["carry"].is_null());
    assert!(!result.to_string().contains("晓风"));
    v["boards"][0]["slots"][0][0] = json!("11");
    assert!(catalog.check(&v, true).is_err());
    Ok(())
}

fn jpeg() -> Result<String> {
    let mut bytes = vec![];
    image::codecs::jpeg::JpegEncoder::new(&mut bytes).encode(
        &[2, 3, 4],
        1,
        1,
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(STANDARD.encode(bytes))
}

#[test]
fn invalid_images_catalogues_and_endpoints_never_reach_the_socket() -> Result<()> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    server.set_nonblocking(true)?;
    let endpoint = format!("http://{}/v1", server.local_addr()?);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    for (base, db, image) in [
        (endpoint.clone(), db(), "https://NEVER_SEND/image".into()),
        (endpoint.clone(), db(), STANDARD.encode(b"NEVER_SEND")),
        (endpoint.clone(), Value::Null, jpeg()?),
        (format!("{endpoint}?api_key=NEVER_SEND"), db(), jpeg()?),
    ] {
        let c = Config {
            base,
            model: "fixture-only".into(),
            ..Default::default()
        };
        let error = runtime.block_on(recognize(&c, &db, &image)).unwrap_err();
        assert!(!format!("{error:#}").contains("NEVER_SEND"));
    }
    assert_eq!(
        server.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    Ok(())
}

// Only an in-memory synthetic JPEG and a one-use loopback endpoint. No live settings.
fn exchange(status: u16, body: Value, auth: bool) -> Result<Result<Value>> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let addr = server.local_addr()?;
    let image = jpeg()?;
    let c = Config {
        model: "test-vision".into(),
        base: format!("http://{addr}/v1"),
        token: if auth {
            protect(b"mock-only", true)?
        } else {
            vec![]
        },
        ..Default::default()
    };
    let expected = format!("data:image/jpeg;base64,{image}");
    let thread = thread::spawn(move || -> Result<()> {
        server.set_nonblocking(true)?;
        let start = std::time::Instant::now();
        let mut socket = loop {
            match server.accept() {
                Ok((socket, _)) => break socket,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(8) =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => return Err(e.into()),
            }
        };
        socket.set_nonblocking(false)?;
        drop(server);
        let req = mock::request_with_auth(&socket, auth.then_some("Bearer mock-only"))?;
        assert_eq!(req["model"], "test-vision");
        assert!(!req.to_string().contains("mock-only"));
        assert!(req.get("tools").is_none());
        assert_eq!(req["messages"].as_array().unwrap().len(), 2);
        let parts = req["messages"][1]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[1],
            json!({"type":"image_url","image_url":{"url":expected}})
        );
        let catalogue: Value = serde_json::from_str(parts[0]["text"].as_str().unwrap())?;
        assert_eq!(catalogue["heroes"][0], json!(["11", "青竹"]));
        assert_eq!(catalogue["items"][0], json!(["51", "剑"]));
        assert_eq!(catalogue.as_object().unwrap().len(), 4);
        if status == 307 {
            write!(socket,"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{addr}/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
            Ok(())
        } else {
            mock::respond(&socket, status, &body)
        }
    });
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(recognize(&c, &db(), &image));
    thread.join().unwrap()?;
    Ok(result)
}

#[test]
fn saved_provider_receives_one_image_and_no_personal_metadata() -> Result<()> {
    let mut detected = vision();
    detected["warnings"] = json!(["NEVER_SEND"]);
    detected["prompt"] = json!("NEVER_SEND");
    for auth in [false, true] {
        let content = if auth {
            json!([{"type":"text","text":format!("```json\n{detected}\n```")}])
        } else {
            Value::String(detected.to_string())
        };
        let response = json!({"choices":[{"finish_reason":"stop","message":{"content":content,"tool_calls":[]}}]});
        let result = exchange(200, response, auth)??;
        assert_eq!(result["title"], "护卫青竹");
        assert_eq!(
            result["boards"][0]["slots"][0],
            json!(["11", 1, 7, 3, ["51", "52"]])
        );
        assert_eq!(
            result["extras"],
            json!([{"level":3,"ids":["11","12","13"]}])
        );
        assert_eq!(result["warnings"], json!([]));
        assert!(!result.to_string().contains("NEVER_SEND"));
    }
    Ok(())
}

#[test]
fn redirects_errors_truncation_and_oversized_bodies_are_opaque() -> Result<()> {
    for (status, body, expected) in [
        (307, json!({}), "跳转"),
        (415, json!({"reason":"NEVER_SEND"}), "支持图片"),
        (
            200,
            json!({"choices":[{"message":{"content":"NEVER_SEND"}}]}),
            "有效棋盘",
        ),
        (
            200,
            json!({"choices":[{"finish_reason":"length","message":{"content":vision().to_string()}}]}),
            "不完整",
        ),
        (
            200,
            json!({"choices":[{"message":{"content":vision().to_string(),"tool_calls":[{"name":"NEVER_SEND"}]}}]}),
            "不完整",
        ),
        (
            200,
            json!({"content":"NEVER_SEND".repeat(RESPONSE_LIMIT / 8)}),
            "过长",
        ),
    ] {
        let error = format!("{:#}", exchange(status, body, false)?.unwrap_err());
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("NEVER_SEND") && !error.contains("127.0.0.1"));
    }
    Ok(())
}

#[test]
fn one_list_per_lower_level_and_no_invented_positions() -> Result<()> {
    let db = db();
    let mut v = vision();
    v["lineups"] =
        json!([{"level":1,"ids":[["13","流星"]]}, {"level":2,"ids":[["11","青竹"],["12","白羽"]]}]);
    let catalog = Catalog::new(&db)?;
    let good = catalog.check(&v, true)?;
    assert_eq!(good["lineups"], json!([{"level":1,"ids":["13"]}]));
    assert_eq!(good["boards"].as_array().unwrap().len(), 1);
    v["lineups"][1] = v["lineups"][0].clone();
    assert_eq!(catalog.check(&v, true)?["lineups"], json!([]));
    v["lineups"] = json!([{"level":1,"ids":[["13","白羽"]]}]);
    assert_eq!(catalog.check(&v, true)?["lineups"], json!([]));
    Ok(())
}

#[test]
fn inconsistent_early_levels_do_not_hide_the_verified_final_board() -> Result<()> {
    let catalog = db();
    for (early, mid, kept) in [(1, 2, vec![0, 2]), (2, 1, vec![1, 2]), (3, 3, vec![2])] {
        let result = check(
            &catalog,
            json!({"boards":[
               {"index":1,"level":mid,"slots":[["11",4,1,0,[]]]},
               {"index":2,"level":2,"slots":[["12",4,4,0,[]],["14",2,5,0,[]]]},
               {"index":0,"level":early,"slots":[["13",3,1,0,[]]]}
            ]}),
        )?;
        let boards = result["boards"].as_array().unwrap();
        assert_eq!(
            boards
                .iter()
                .map(|b| b["index"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            kept
        );
        let last = boards.last().unwrap();
        assert_eq!(last["level"], 2);
        assert_eq!(last["slots"][0][0], "12");
        assert!(result["warnings"].to_string().contains("冲突"));
    }
    Ok(())
}
