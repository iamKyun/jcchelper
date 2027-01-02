//! Offline PC shop sequences and independent snapshots. No Windows OCR supplements, screen
//! capture or paint. Timestamps are from the input, not a live latency claim.
use super::{rail, Pixels, Reader, Strip, Supplements};
use crate::reader::{vision, Observation};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::{Duration, Instant},
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

type Slots = [String; 5];

#[derive(Deserialize)]
struct Sequence {
    set: u64,
    width: usize,
    height: usize,
    frames: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    file: String,
    ms: u64,
    // None: hidden by a sale or panel. "": confirmed vacancy. "?": obscured.
    slots: Option<Slots>,
    gold: Option<u16>,
}

#[derive(Default, Debug)]
struct Score {
    visible: usize,
    labelled_slots: usize,
    card_runs: usize,
    card_first: [Option<u64>; 5],
    found: usize,
    first_frame: usize,
    within_130: usize,
    gold_unverified: usize,
    exact: usize,
    missing: [usize; 5],
    wrong: [usize; 5],
    unverified: usize,
    unverified_named: usize,
    unverified_empty: usize,
    covered: usize,
    residual: usize,
    gold_labels: usize,
    gold_missing: usize,
    gold_wrong: usize,
    vacant_transitions: usize,
    possible_debits: usize,
    runs: usize,
    // Source time to first exact set of five, one sample per distinct visible
    // run. Runs with no exact observation are counted but not timed.
    first: Vec<u64>,
    start: u64,
    settled: bool,
}

impl Score {
    fn record(&mut self, row: &Sample, previous: Option<&Slots>, result: &Strip) {
        let Some(slots) = &row.slots else {
            self.covered += 1;
            self.residual +=
                usize::from(result.ids.iter().any(Option::is_some) || result.empty.contains(&true));
            return;
        };

        if let Some(expected) = row.gold {
            self.gold_labels += 1;
            self.gold_missing += usize::from(result.gold.is_none());
            self.gold_wrong += usize::from(result.gold.is_some_and(|g| g != expected));
        } else if result.gold.is_some() {
            self.gold_unverified += 1;
        }
        let mut exact = true;
        for (i, label) in slots.iter().enumerate() {
            let got = result.ids[i].as_deref();
            let empty = result.empty[i];
            let unknown = got.is_none() && !empty;
            if label != "?" {
                self.labelled_slots += 1;
            }
            if !label.is_empty() && label != "?" {
                if previous.is_none_or(|s| s[i] != *label) {
                    self.card_runs += 1;
                    self.card_first[i] = Some(row.ms);
                }
                if !empty && got == Some(label.as_str()) {
                    if let Some(start) = self.card_first[i].take() {
                        self.found += 1;
                        self.first_frame += usize::from(start == row.ms);
                        self.within_130 += usize::from(row.ms - start <= 130);
                    }
                }
            }
            if label == "?" {
                self.unverified += usize::from(!unknown);
                self.unverified_named += usize::from(got.is_some());
                self.unverified_empty += usize::from(empty);
                exact = false;
            } else if (label.is_empty() && empty && got.is_none())
                || (!empty && got == Some(label.as_str()))
            {
                continue;
            } else {
                exact = false;
                if unknown {
                    self.missing[i] += 1;
                } else {
                    self.wrong[i] += 1;
                }
            }
        }
        // Exclude drag transitions from both the streak and time denominator.
        if slots.iter().any(|label| label == "?") {
            return;
        }
        self.visible += 1;
        if previous != Some(slots) {
            self.runs += 1;
            self.start = row.ms;
            self.settled = false;
        }
        self.exact += usize::from(exact);
        if exact && !self.settled {
            self.first.push(row.ms - self.start);
            self.settled = true;
        }
    }
}

fn pixels(image: &image::RgbaImage) -> Pixels<'_> {
    Pixels {
        data: image.as_raw(),
        width: image.width() as usize,
        height: image.height() as usize,
        stride: image.width() as usize * 4,
        bgra: false,
    }
}

fn locate(reader: &mut Reader, src: &Pixels) {
    reader.cache.data.width = src.width;
    reader.cache.data.height = src.height;
    let row = rail::locate(src);
    reader.cache.obscured_shop = row.is_some_and(rail::Rail::labels_cut);
    reader.cache.data.strip.rail = row.filter(|_| !reader.cache.obscured_shop);
    reader.reset_fast_cache();
}

fn warm(reader: &mut Reader, src: &Pixels) -> Result<()> {
    let rail = reader
        .cache
        .data
        .strip
        .rail
        .context("first frame needs a visible PC shop")?;
    // Warm up the same way as a full scan, then throw away every read. No
    // labels, inferred names or wallet from warm-up go into the rapid cache.
    let mut tmp = Strip {
        pc: true,
        rail: Some(rail),
        ..Default::default()
    };
    reader
        .local
        .fill_shop(src, &mut tmp, &reader.hero_keys, false);
    let mut status = String::new();
    reader.local.status(&mut status);
    ensure!(status.contains("卡名 CNN"), "missing season name model");
    reader.reset_fast_cache();
    Ok(())
}

// Independent snapshots have no preceding cards, purchase events or timings.
// Report all five positions, including unverified and covered observations,
// so comparisons cannot silently drop detection failures.
#[derive(Default, serde::Serialize)]
struct SnapshotScore {
    frames: usize,
    no_rail: usize,
    no_rail_visible: usize,
    no_rail_correct: usize,
    cards: usize,
    correct: usize,
    wrong: usize,
    missing: usize,
    false_empty: usize,
    vacant: usize,
    vacant_correct: usize,
    vacant_wrong: usize,
    vacant_missing: usize,
    unknown: usize,
    unverified: usize,
    unverified_named: usize,
    unverified_empty: usize,
    covered: usize,
    covered_read: usize,
    gold_labels: usize,
    gold_missing: usize,
    gold_wrong: usize,
    gold_unverified: usize,
    complete: usize,
    exact: usize,
}

impl SnapshotScore {
    fn record_gold(&mut self, expected: Option<u16>, got: Option<u16>) {
        if let Some(amount) = expected {
            self.gold_labels += 1;
            self.gold_missing += usize::from(got.is_none());
            self.gold_wrong += usize::from(got.is_some_and(|value| value != amount));
        } else {
            self.gold_unverified += usize::from(got.is_some());
        }
    }

    fn record(&mut self, expected: Option<&Slots>, got: &Slots, located: bool) {
        self.frames += 1;
        self.no_rail += usize::from(!located);
        let Some(slots) = expected else {
            self.covered += 1;
            self.covered_read += usize::from(got.iter().any(|id| id != "?"));
            return;
        };
        self.no_rail_visible += usize::from(!located);
        if !slots.iter().any(|id| id == "?") {
            self.complete += 1;
            self.exact += usize::from(slots == got);
        }
        for (want, read) in slots.iter().zip(got) {
            match want.as_str() {
                "?" => {
                    self.unknown += 1;
                    self.unverified += usize::from(read != "?");
                    self.unverified_named += usize::from(!matches!(read.as_str(), "" | "?"));
                    self.unverified_empty += usize::from(read.is_empty());
                }
                "" => {
                    self.vacant += 1;
                    match read.as_str() {
                        "" => self.vacant_correct += 1,
                        "?" => self.vacant_missing += 1,
                        _ => self.vacant_wrong += 1,
                    }
                }
                _ => {
                    self.cards += 1;
                    if read == want {
                        self.correct += 1;
                        self.no_rail_correct += usize::from(!located);
                    } else if read == "?" {
                        self.missing += 1;
                    } else {
                        self.wrong += 1;
                        self.false_empty += usize::from(read.is_empty());
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "independent local PC shop snapshots, season library and vision pack"]
fn pc_shop_snapshots() -> Result<()> {
    replay(true)
}

#[test]
#[ignore = "local masked PC shop sequence, season library and vision pack"]
fn pc_shop_sequence() -> Result<()> {
    replay(false)
}

fn replay(snapshots: bool) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let work = Path::new("../.work");
    ensure!(!work.join("profile").try_exists()?);
    let group = std::env::var("BUDDY_SHOP_REPLAY")?;
    let root = vision::named_experiment(&work.join("ml/shop-replay"), &group)?;
    let read = |file: &str| -> Result<_> {
        let path = root.join(file).canonicalize()?;
        ensure!(path.parent() == Some(&root) && path.is_file());
        Ok(path)
    };
    let batch: Sequence = serde_json::from_slice(&fs::read(read("labels.json")?)?)?;
    ensure!(
        !batch.frames.is_empty()
            && (1280..=4096).contains(&batch.width)
            && (snapshots || batch.frames[0].slots.is_some())
            && crate::viewport::wide(batch.width, batch.height)
    );
    let dir = work.join("datatft-test");
    let db = crate::data::load(&dir).context("missing season data")?;
    ensure!(db["set"] == batch.set);
    let labels: BTreeSet<_> = crate::data::list(&db["heroes"])
        .iter()
        .filter_map(|h| h["id"].as_str())
        .collect();
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    reader.select_replay_identity()?;
    let mut seen = BTreeSet::new();
    let mut score = Score::default();
    let mut independent = SnapshotScore::default();
    let mut full = image::RgbaImage::new(batch.width as u32, batch.height as u32);
    let mut model = String::new();
    let mut cpu = Vec::<Duration>::new();
    let mut last: Option<Strip> = None;
    let queue = Supplements::disabled();
    let trace = std::env::var("BUDDY_SHOP_TRACE").as_deref() == Ok("1");
    for (i, row) in batch.frames.iter().enumerate() {
        ensure!(
            row.file.ends_with(".png")
                && row
                    .file
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
                && seen.insert(&row.file)
        );
        ensure!(snapshots || i == 0 || batch.frames[i - 1].ms < row.ms);
        ensure!(row
            .slots
            .iter()
            .flatten()
            .all(|s| s == "?" || s.is_empty() || labels.contains(s.as_str())));
        let img = image::open(read(&row.file)?)?.to_rgba8();
        let band = pixels(&img);
        ensure!(
            band.width == batch.width && band.height == batch.height - batch.height * 730 / 1000
        );
        if snapshots || i == 0 {
            full.as_mut()[band.stride * (batch.height - band.height)..].copy_from_slice(band.data);
            let src = pixels(&full);
            locate(&mut reader, &src);
            if !snapshots {
                warm(&mut reader, &src)?;
            }
        }
        if i == 0 {
            model = reader.local.select_replay_names(work)?;
            println!("shop replay {group} model {model}");
        }
        if snapshots {
            let strip = reader.quick_probe(&band, true, &queue).strip;
            ensure!(!strip
                .ids
                .iter()
                .zip(strip.empty)
                .any(|(id, empty)| empty && id.is_some()));
            let got: Slots = std::array::from_fn(|j| {
                strip.ids[j]
                    .as_deref()
                    .unwrap_or(if strip.empty[j] { "" } else { "?" })
                    .to_owned()
            });
            let located = strip.rail.is_some();
            independent.record(row.slots.as_ref(), &got, located);
            independent.record_gold(row.gold, strip.gold);
            println!(
                "snapshot {}",
                serde_json::json!({
                    "group":group, "model":model, "frame":i+1, "file":row.file,
                    "rail":located, "expected":row.slots, "got":got,
                    "expectedGold":row.gold, "gold":strip.gold
                })
            );
            continue;
        }
        let now = Instant::now();
        let result = reader.quick_probe(&band, true, &queue).strip;
        cpu.push(now.elapsed());
        let previous = i
            .checked_sub(1)
            .and_then(|n| batch.frames[n].slots.as_ref());
        score.record(row, previous, &result);
        if let Some(old) = &last {
            if old
                .ids
                .iter()
                .zip(result.empty)
                .any(|(id, empty)| id.is_some() && empty)
            {
                score.vacant_transitions += 1;
                score.possible_debits +=
                    usize::from(shop_only_transition(old, &result, &reader.costs)?);
            }
        }
        if trace && (last.as_ref() != Some(&result) || previous != row.slots.as_ref()) {
            println!(
                "probe {i} {} {:?} {:?} {:?}",
                row.ms, result.ids, result.empty, result.gold
            );
        }
        last = Some(result);
    }
    ensure!(
        reader.local.identity_calls == 0,
        "shop probe requested piece identities"
    );
    if snapshots {
        ensure!(independent.frames == batch.frames.len());
        ensure!(
            independent.unverified == independent.unverified_named + independent.unverified_empty
        );
        ensure!(independent.cards == independent.correct + independent.wrong + independent.missing);
        ensure!(
            independent.vacant
                == independent.vacant_correct
                    + independent.vacant_wrong
                    + independent.vacant_missing
        );
        ensure!(
            independent.cards + independent.vacant + independent.unknown
                == 5 * (independent.frames - independent.covered)
        );
        println!(
            "snapshots {}",
            serde_json::json!({"group":group, "model":model, "score":independent})
        );
        return Ok(());
    }
    cpu.sort_unstable();
    println!(
        "sequence {} frames cpu_p95_us {} {score:?}",
        cpu.len(),
        cpu[(cpu.len() * 95).div_ceil(100) - 1].as_micros()
    );
    ensure!(score.runs > 0 && score.exact > 0, "no verified shop run");
    ensure!(score.unverified == score.unverified_named + score.unverified_empty);
    ensure!(
        score.wrong == [0; 5] && score.residual == 0 && score.gold_wrong == 0,
        "review shop disagreements"
    );
    Ok(())
}

#[test]
fn snapshots_distinguish_missed_cards_from_vacancies_and_hidden_shops() {
    let labels = ["a", "a", "", "", "b"].map(str::to_owned);
    let partial = ["?", "a", "", "a", "b"].map(str::to_owned);
    let observed = ["a", "", "b", "?", "?"].map(str::to_owned);
    let silent = ["?"; 5].map(str::to_owned);
    let mut score = SnapshotScore::default();
    score.record(Some(&labels), &labels, true);
    score.record(Some(&labels), &observed, false);
    score.record(Some(&partial), &labels, true);
    score.record(None, &observed, true);
    score.record(None, &silent, false);
    for (expected, got) in [
        (Some(0), Some(0)),
        (Some(27), None),
        (Some(30), Some(3)),
        (None, Some(7)),
        (None, None),
    ] {
        score.record_gold(expected, got);
    }
    assert_eq!(
        (
            score.gold_labels,
            score.gold_missing,
            score.gold_wrong,
            score.gold_unverified
        ),
        (3, 1, 1, 1)
    );
    assert_eq!((score.frames, score.covered, score.covered_read), (5, 2, 1));
    assert_eq!((score.complete, score.exact), (2, 1));
    assert_eq!(
        (score.no_rail, score.no_rail_visible, score.no_rail_correct),
        (2, 1, 1)
    );
    assert_eq!((score.unknown, score.unverified), (1, 1));
    assert_eq!(
        (
            score.cards,
            score.correct,
            score.wrong,
            score.missing,
            score.false_empty
        ),
        (9, 6, 2, 1, 2)
    );
    assert_eq!(
        (
            score.vacant,
            score.vacant_correct,
            score.vacant_wrong,
            score.vacant_missing
        ),
        (5, 3, 1, 1)
    );
}

#[test]
fn unlabelled_drag_gaps_are_counted_separately_from_card_names() {
    let row = Sample {
        file: String::new(),
        ms: 0,
        slots: Some(["?", "?", "?", "?", "a"].map(str::to_owned)),
        gold: None,
    };
    let read = Strip {
        ids: [None, Some("b"), None, None, Some("a")].map(|id| id.map(str::to_owned)),
        empty: [true, false, false, true, false],
        ..Default::default()
    };
    let mut sequence = Score::default();
    sequence.record(&row, None, &read);
    let mut snapshot = SnapshotScore::default();
    let slots = ["", "b", "?", "", "a"].map(str::to_owned);
    snapshot.record(row.slots.as_ref(), &slots, true);
    assert_eq!(snapshot.unknown, 4);
    assert_eq!((snapshot.complete, sequence.visible), (0, 0));
    assert_eq!((snapshot.cards, sequence.labelled_slots), (1, 1));
    assert_eq!((snapshot.correct, sequence.found), (1, 1));
    assert_eq!((snapshot.vacant, sequence.vacant_transitions), (0, 0));
    for (total, named, empty) in [
        (
            snapshot.unverified,
            snapshot.unverified_named,
            snapshot.unverified_empty,
        ),
        (
            sequence.unverified,
            sequence.unverified_named,
            sequence.unverified_empty,
        ),
    ] {
        assert_eq!((total, named, empty), (3, 1, 2));
    }
}

#[test]
fn timeline_keeps_missed_cards_holes_and_covered_shops_separate() {
    fn sample(ms: u64, labels: Option<[&str; 5]>, gold: Option<u16>) -> Sample {
        Sample {
            file: String::new(),
            ms,
            slots: labels.map(|s| s.map(str::to_owned)),
            gold,
        }
    }
    let slots = ["a", "a", "", "b", "c"];
    let rows = [
        sample(0, Some(slots), Some(9)),
        sample(65, Some(slots), Some(9)),
        sample(130, Some(["a", "?", "", "b", "c"]), None),
        sample(195, None, None),
        sample(260, Some(slots), Some(7)),
        sample(425, Some(slots), Some(7)),
    ];
    let full = Strip {
        ids: [Some("a"), Some("a"), None, Some("b"), Some("c")].map(|v| v.map(str::to_owned)),
        empty: [false, false, true, false, false],
        gold: Some(9),
        ..Default::default()
    };
    let mut bad = full.clone();
    bad.ids[0] = Some("b".into());
    bad.empty[2] = false;
    bad.gold = Some(7);
    let mut score = Score::default();
    let next = Strip {
        gold: Some(7),
        ..full.clone()
    };
    let mut prev = None;
    for (row, read) in rows.iter().zip([
        Strip::default(),
        full.clone(),
        full.clone(),
        full,
        bad,
        next,
    ]) {
        score.record(row, prev, &read);
        prev = row.slots.as_ref();
    }
    assert_eq!(
        (
            score.card_runs,
            score.found,
            score.first_frame,
            score.within_130
        ),
        (8, 8, 3, 7)
    );
    assert_eq!((score.runs, score.visible, score.exact), (2, 4, 2));
    assert_eq!(score.first, [65, 165]);
    assert_eq!((score.covered, score.residual, score.unverified), (1, 1, 1));
    assert_eq!(score.missing, [1, 1, 2, 1, 1]);
    assert_eq!(score.wrong, [1, 0, 0, 0, 0]);
    assert_eq!(
        (
            score.gold_labels,
            score.gold_missing,
            score.gold_wrong,
            score.gold_unverified
        ),
        (4, 1, 0, 1)
    );
}

// Negative control only. Keep the same synthetic field, bench, round and
// level while feeding real, consecutive shop probes to the transaction path.
// Without an independent change to holdings this must never confirm a buy.
fn shop_only_transition(
    before: &Strip,
    after: &Strip,
    costs: &std::collections::BTreeMap<String, u16>,
) -> Result<bool> {
    let observation = |shop: &Strip| Observation {
        at: Some(Instant::now()),
        round: Some("3-2".into()),
        level: Some(6),
        gold: shop.gold,
        strip: Some(shop.clone()),
        field: vec![(300, 400, 1)],
        slots: vec![0],
        ..Observation::default()
    };
    let a = observation(before);
    let b = observation(after);
    ensure!(
        a.purchase(&b, costs).is_none(),
        "shop alone confirmed a purchase"
    );
    let paid = a.paid_card(&b, costs);
    if before.gold == after.gold {
        ensure!(paid.is_none(), "vacancy alone counted as payment");
    }
    Ok(paid.is_some())
}

#[test]
fn returning_a_dragged_card_cannot_confirm_a_purchase() -> Result<()> {
    let mut before = Strip {
        pc: true,
        ids: ["11", "11", "12", "13", "14"].map(|s| Some(s.to_owned())),
        rail: Some(rail::Rail {
            top: 612,
            edge: 850,
            clipped: None,
            centers: [351, 458, 565, 672, 779],
        }),
        gold: Some(20),
        ..Default::default()
    };
    let costs = std::collections::BTreeMap::from([("11".to_owned(), 2)]);
    let mut dragging = before.clone();
    dragging.ids[1] = None;
    dragging.empty[1] = true;
    assert!(!shop_only_transition(&before, &dragging, &costs)?);
    assert!(!shop_only_transition(&dragging, &before, &costs)?);
    // Verified debit may match a card, but still cannot identify a purchase.
    dragging.gold = Some(18);
    assert!(shop_only_transition(&before, &dragging, &costs)?);
    before.gold = None;
    assert!(!shop_only_transition(&before, &dragging, &costs)?);
    Ok(())
}
