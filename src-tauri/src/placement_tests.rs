use super::{award, exit_result, Dialog, Evidence, Line, Settlement};
use crate::capture::Pixels;
use crate::reader::{scenes::Cues, Reader, ScanMode};
use std::time::{Duration, Instant};

fn lines(rows: &[&str]) -> Vec<Line> {
    rows.iter()
        .enumerate()
        .map(|(i, s)| Line {
            s: crate::reader::normalize(s),
            x: 25.,
            y: 8. + 24. * i as f32,
            h: 20.,
        })
        .collect()
}

fn evidence(rows: &[&str]) -> Evidence {
    Cues::read(&lines(rows), &[]).end
}

#[test]
fn labels_and_split_titles() {
    for (rows, expected) in [
        (&["本局排名 第1名"][..], 1),
        (&["对局结算", "第一名"], 1),
        (&["最终排名：第４名"], 4),
        (&["本局名次", "第", "二", "名"], 2),
        (&["最终名次", "第六", "名"], 6),
        (&["本局结算", "第", "３名"], 3),
        (&["对局排名", "五"], 5),
        (&["本局排名", "7名"], 7),
        (&["本局排名8"], 8),
        (&["再来一局", "第1名", "第一名"], 1),
    ] {
        let e = evidence(rows);
        assert!(e.result(), "{rows:?}");
        assert_eq!(e.place(), Some(expected), "{rows:?}");
    }
}

#[test]
fn no_inference_from_combat_score_guide_or_distant_number() {
    for rows in [
        &["6-3", "胜利", "第1名"][..],
        &["本回合胜利", "排名积分+1"],
        &["战绩详情", "本局排名第1名"],
        &["阵容攻略", "本局结算", "第1名"],
        &["本局排名奖励", "第2名"],
        &["本局排名积分+3"],
        &["第一名的推荐阵容"],
        &["选秀阶段", "第2名", "本局排名"],
        &["返回己方", "对局结算", "第2名"],
        &["对局回放", "再来一局", "第一名"],
    ] {
        assert!(!evidence(rows).result(), "{rows:?}");
    }
    for s in [
        "第1回合",
        "第9名",
        "第0名",
        "第18名",
        "第八名奖励",
        "3胜点",
        "积分1",
        "+1",
        "6-3",
        "胜利",
    ] {
        assert_eq!(evidence(&["对局结算", s]).place(), None, "{s}");
    }
    let mut far = lines(&["本局排名", "1"]);
    far[1].x = 400.;
    assert_eq!(Evidence::read(&far).place(), None);
    let mut far = lines(&["第", "四名"]);
    far[1].y = 350.;
    assert_eq!(Evidence::read(&far).place(), None);
}

#[test]
fn one_result_only_and_no_guesses_on_conflict() {
    let header = evidence(&["对局结算"]);
    let first = evidence(&["第一名"]);
    let second = evidence(&["第2名"]);
    assert!(!first.result());
    let mut end = Settlement::default();
    assert_eq!(end.pending_id(), None);
    let id = end.id();
    assert_ne!(id, 0);
    assert_eq!(end.resolve(header), None);
    assert_eq!(end.pending_id(), Some(id));
    end.detail = first;
    assert_eq!(end.resolve(header), Some(1));
    assert_eq!(end.pending_id(), None);
    assert_eq!(end.id(), id);
    end.detail = Evidence::default();
    assert_eq!(end.resolve(header), None);
    assert_eq!(end.pending_id(), None);
    end.detail = second;
    assert_eq!(end.resolve(header), None);
    let mut next = Settlement::default();
    assert_ne!(next.id(), id);
    assert_eq!(next.resolve(header.merge(second)), Some(2));
    let ambiguous = evidence(&["对局结算", "第一名", "第2名"]);
    let mut invalid = Settlement::default();
    invalid.id();
    assert_eq!(invalid.resolve(ambiguous), None);
    assert_eq!(invalid.pending_id(), None);
    assert_eq!(ambiguous.merge(first).place(), None);
    assert_eq!(header.merge(first).merge(second).place(), None);
}

#[test]
fn ordinary_victory_and_one_unrelated_button_are_not_result_controls() {
    let rank = evidence(&["第一名"]);
    for buttons in [
        &["分享"][..],
        &["下一步"],
        &["胜利"],
        &["再来一局攻略"],
        &["战绩详情", "分享", "下一步"],
    ] {
        assert!(
            !rank.merge(Evidence::controls(&lines(buttons))).result(),
            "{buttons:?}"
        );
    }
    for buttons in [&["分享", "下一步"][..], &["分享下一步"], &["再来一局"]] {
        let end = rank.merge(Evidence::controls(&lines(buttons)));
        assert!(end.result());
        assert_eq!(end.place(), Some(1));
    }
}

#[test]
fn unclear_header_only_requests_a_retry_and_cannot_record_a_result() {
    for s in ["本局排徭", "最终排各", "对局排"] {
        let rows = lines(&[s]);
        let candidate = Evidence::read(&rows);
        assert!(candidate.retry_heading(&rows));
        assert!(!candidate.result());
        assert!(!candidate.merge(evidence(&["第1名"])).result());
        assert!(candidate.merge(evidence(&["本局排名"])).result());
    }
    for s in ["本局排名", "本局排位第3回合", "对局排队", "本局排名积分+1"] {
        let rows = lines(&[s]);
        assert!(!Evidence::read(&rows).retry_heading(&rows));
    }
}

#[test]
fn legacy_dialog_requires_unique_title_rank_pair_and_exit() {
    let reward = award(&lines(&["您获得了", "第二名"])).unwrap();
    assert!(!reward.result());
    let ok = exit_result(reward, &lines(&["现在退出"])).unwrap();
    assert!(ok.result());
    assert_eq!(ok.place(), Some(2));
    for rows in [
        &["您获得了第一名"][..],
        &["您获得了", "第１名"],
        &["您获得了", "第", "一", "名"],
    ] {
        assert_eq!(award(&lines(rows)).and_then(|e| e.place()), Some(1));
    }
    for rows in [
        &["第二名"][..],
        &["胜利", "第二名"],
        &["您获得了", "2积分"],
        &["您获得了", "第2名奖励"],
        &["您获得了", "第2名", "第3名"],
        &["您获得了", "第2名", "战绩详情"],
        &["您获得了", "第2名", "对局回放"],
    ] {
        assert!(award(&lines(rows)).is_none(), "{rows:?}");
    }
    let mut far = lines(&["您获得了", "第2名"]);
    far[1].y += 500.;
    assert!(award(&far).is_none());
    for rows in [&["退出"][..], &["现在退出比赛"], &["现在退出", "第一名"]] {
        assert!(exit_result(reward, &lines(rows)).is_none());
    }
}

#[test]
fn legacy_probe_skips_active_controls_and_live_board_hints() {
    let blank = crate::reader::Frame::default();
    assert!(Dialog::clear_of_board(&blank, Evidence::default()));
    assert!(!Dialog::clear_of_board(&blank, evidence(&["战绩详情"])));
    for reason in 0..7 {
        let mut frame = blank.clone();
        match reason {
            0 => frame.scout = true,
            1 => frame.replay = true,
            2 => frame.round = Some("6-3".into()),
            3 => frame.economy.gold = Some(0),
            4 => frame.shop.push("hero".into()),
            5 => frame.strip.ids[1] = Some("hero".into()),
            _ => {
                frame.traits.insert("trait".into(), 1);
            }
        }
        assert!(!Dialog::clear_of_board(&frame, Evidence::default()));
    }
}

#[test]
fn legacy_probe_is_bounded_even_when_the_backdrop_animates() -> anyhow::Result<()> {
    let now = Instant::now();
    let mut probe = Dialog::new(now);
    let mut frame = image::RgbaImage::new(768, 432);
    assert!(probe
        .probe(&px(&frame), now, |_| panic!("empty screen"))?
        .is_none());
    let mut calls = 0;
    for i in 0..20 {
        for (_, y, pixel) in frame.enumerate_pixels_mut() {
            *pixel = image::Rgba([if y % 5 == 0 { 245 } else { i }; 4]);
        }
        let time = now + Duration::from_millis(i as u64 * 200);
        assert!(probe
            .probe(&px(&frame), time, |_| {
                calls += 1;
                Ok(lines(&["本回合胜利"]))
            })?
            .is_none());
        assert!(calls <= 1 + i as usize / 4);
    }
    assert_eq!(calls, 4);
    Ok(())
}

fn px(im: &image::RgbaImage) -> Pixels<'_> {
    Pixels {
        data: im.as_raw(),
        width: im.width() as usize,
        height: im.height() as usize,
        stride: im.width() as usize * 4,
        bgra: false,
    }
}

#[test]
#[ignore = "requires an external, pre-labelled older result screen and Windows Chinese OCR"]
fn legacy_exit_dialog() -> anyhow::Result<()> {
    use std::path::Path;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    let old = image::open("../.work/result_2nd.jpg.png")?.to_rgba8();
    let cold = reader.scan(px(&old), true)?;
    assert!(!cold.finished && cold.settlement_id.is_none());
    let start = Instant::now();
    let mut probe = Dialog::new(start);
    let count = reader.calls;
    let result = probe.probe(&px(&old), start, |region| {
        reader.read_text(&px(&old), region, super::DIALOG_SCALE, true)
    })?;
    assert_eq!(result.and_then(|e| e.place()), Some(2));
    assert_eq!(reader.calls - count, 2);
    let now = start + Duration::from_secs(2);
    let cached = probe.probe(&px(&old), now, |_| panic!("duplicate crop"))?;
    assert_eq!(cached.and_then(|e| e.place()), Some(2));
    let expired = probe.probe(&px(&old), start + Duration::from_secs(31), |_| {
        panic!("expired")
    })?;
    assert!(expired.is_none());
    // Prime the live sequence only, without resizing or manufacturing board pixels.
    reader.cache.exit_dialog = Some(Dialog::new(Instant::now()));
    let live = reader.scan(px(&old), false)?;
    assert!(live.finished && live.place == Some(2) && live.settlement_id.is_some());
    let repeat = reader.scan(px(&old), false)?;
    assert_eq!(repeat.settlement_id, live.settlement_id);
    assert_eq!(repeat.place, Some(2));
    let shot = reader.scan_frame(px(&old), ScanMode::Screenshot, None, false)?;
    assert!(!shot.finished && shot.settlement_id.is_none());
    // A resampled cross-source transition checks geometry and cache lifetimes only.
    // It is not a real PC result or a second positive sample.
    let board = image::open("../.work/pc-reference-2.png")?.to_rgba8();
    let page = image::imageops::resize(
        &old,
        board.width(),
        board.height(),
        image::imageops::FilterType::Triangle,
    );
    let own = reader.scan(px(&board), true)?;
    assert!(own.matched && own.round.is_some() && !own.scout && !own.replay);
    let done = reader.scan(px(&page), false)?;
    assert!(done.finished && done.place == Some(2) && done.settlement_id.is_some());
    let sample = image::open("../.work/task-placement.png")?.to_rgba8();
    let label = image::imageops::crop_imm(&sample, 80, 18, 156, 74).to_image();
    let mut pending = image::RgbaImage::from_pixel(2560, 1440, image::Rgba([16, 35, 53, 255]));
    image::imageops::replace(&mut pending, &label, 1090, 172);
    reader.scan(px(&board), true)?;
    let incomplete = reader.scan(px(&pending), false)?;
    assert!(incomplete.finished && incomplete.place.is_none());
    let late = reader.scan(px(&page), false)?;
    assert_eq!(late.place, Some(2));
    assert_eq!(late.settlement_id, incomplete.settlement_id);
    reader.scan(px(&board), true)?;
    let resized = reader.scan(px(&old), false)?;
    assert!(!resized.finished && resized.settlement_id.is_none());
    Ok(())
}

#[test]
#[ignore = "requires tools/task-fixtures.ps1 and Windows Chinese OCR"]
fn settlement_sequence() -> anyhow::Result<()> {
    use image::{
        imageops::{crop_imm, replace},
        Rgba, RgbaImage,
    };
    use std::path::Path;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    // Reuse only the generated heading. No account IDs or player captures are needed.
    let sample = image::open("../.work/task-placement.png")?.to_rgba8();
    let label = crop_imm(&sample, 80, 18, 156, 74).to_image();
    let rank = crop_imm(&sample, 237, 18, 111, 74).to_image();
    let empty = RgbaImage::from_pixel(2560, 1440, Rgba([16, 35, 53, 255]));
    let mut page = empty.clone();
    replace(&mut page, &label, 1090, 172);
    let start = reader.scan(px(&page), true)?;
    assert!(start.finished && start.place.is_none() && start.settlement_id.is_some());
    assert_eq!(reader.pending_settlement(), start.settlement_id);
    replace(&mut page, &rank, 1140, 434);
    let drawn = reader.scan(px(&page), false)?;
    assert!(drawn.finished);
    assert_eq!(drawn.place, Some(3));
    assert_eq!(drawn.settlement_id, start.settlement_id);
    assert_eq!(reader.pending_settlement(), None);
    let cached = reader.scan(px(&page), false)?;
    assert_eq!(cached.settlement_id, drawn.settlement_id);
    assert_eq!(cached.place, drawn.place);
    let clear = reader.scan(px(&empty), false)?;
    assert!(!clear.finished && clear.place.is_none() && clear.settlement_id.is_none());
    assert_eq!(reader.pending_settlement(), None);
    let restarted = reader.scan(px(&page), false)?;
    assert_eq!(restarted.place, Some(3));
    assert_ne!(restarted.settlement_id, start.settlement_id);
    let forced = reader.scan(px(&page), true)?;
    assert_ne!(forced.settlement_id, restarted.settlement_id);
    let preview = reader.scan_frame(px(&page), ScanMode::Screenshot, None, false)?;
    assert!(preview.settlement_id.is_none());
    assert_eq!(reader.pending_settlement(), None);
    reader.cache.data.replay = true;
    for _ in 0..2 {
        let replay = reader.scan(px(&page), false)?;
        assert!(
            replay.replay
                && !replay.finished
                && replay.place.is_none()
                && replay.settlement_id.is_none()
        );
    }
    Ok(())
}
