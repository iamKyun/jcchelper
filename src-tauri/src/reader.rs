use crate::{capture::Pixels, symbols::Bank};
use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    core::{h, Interface},
    Globalization::Language,
    Graphics::Imaging::*,
    Media::Ocr::OcrEngine,
    Win32::System::WinRT::IMemoryBufferByteAccess,
};
#[path = "lineup.rs"]
pub(crate) mod lineup;
#[path = "missions.rs"]
pub mod missions;
#[path = "pieces.rs"]
pub mod pieces;
#[path = "placement.rs"]
mod placement;
#[path = "poster_labels.rs"]
pub(crate) mod poster_labels;
#[path = "readouts.rs"]
pub(crate) mod readouts;
#[path = "scenes.rs"]
mod scenes;
#[path = "season_guard.rs"]
mod season_guard;
#[path = "shop.rs"]
pub mod shop;
#[path = "tracking.rs"]
mod tracking;
#[path = "vision.rs"]
pub(crate) mod vision;

#[derive(Clone, Default, Debug, Serialize, PartialEq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub round: Option<String>,
    pub combat: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replay: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<tracking::Event>,
    #[serde(skip)]
    pub strip: shop::Strip,
    #[serde(rename = "shopComplete", skip_serializing_if = "Option::is_none")]
    pub shop_complete: Option<bool>,
    pub traits: BTreeMap<String, u8>,
    pub shop: Vec<String>,
    // Local availability evidence only. Never a purchase or a held piece.
    #[serde(rename = "verifiedShop", skip_serializing_if = "Vec::is_empty")]
    pub verified_shop: Vec<String>,
    pub units: Vec<String>,
    pub economy: readouts::Economy,
    pub pieces: Vec<pieces::Piece>,
    pub items: Vec<String>,
    pub choices: Vec<String>,
    // From the OCR layout, never supplied to the model.
    #[serde(skip)]
    pub choice_centers: Option<[u16; 3]>,
    pub scout: bool,
    pub draft: bool,
    pub finished: bool,
    pub place: Option<u8>,
    #[serde(rename = "settlementId", skip_serializing_if = "Option::is_none")]
    pub settlement_id: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub picked: Vec<String>,
    #[serde(rename = "augmentIcons", skip_serializing_if = "Vec::is_empty")]
    pub augment_icons: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streak: Option<i16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<missions::Reading>,
    pub learned: usize,
    pub inferred: usize,
    pub vision: String,
    pub pc: bool,
    #[serde(rename = "match")]
    pub matched: bool,
    // An ordinary board read that lost its anchors. Do not use the same
    // grace period for menus, opponent views, replays or results.
    #[serde(skip)]
    pub board_gap: bool,
    #[serde(rename = "seasonMismatch", skip_serializing_if = "Option::is_none")]
    pub season_mismatch: Option<u64>,
    #[serde(rename = "lineupPage", skip_serializing_if = "Option::is_none")]
    pub lineup_page: Option<&'static str>,
}
#[derive(Clone)]
struct Line {
    s: String,
    x: f32,
    y: f32,
    h: f32,
}
#[derive(Clone, Copy, PartialEq)]
struct Region(u16, u16, u16, u16);
const HEAD: Region = Region(0, 0, 464, 94);
const LEFT: Region = Region(0, 75, 207, 794);
const SHOP: Region = Region(95, 931, 963, 1000);
const BOARD: Region = Region(165, 255, 833, 798);

impl Region {
    fn bounds(self, b: &Pixels) -> (usize, usize, usize, usize) {
        (
            b.width * self.0 as usize / 1000,
            b.height * self.1 as usize / 1000,
            b.width * (self.2 - self.0) as usize / 1000,
            b.height * (self.3 - self.1) as usize / 1000,
        )
    }
    // Detect changed text and icons separately for each rail. Compare against
    // the last *recognized* frame, not against a continuously drifting baseline.
    fn key(self, b: &Pixels) -> Vec<u8> {
        let (x, y, w, h) = self.bounds(b);
        let mut out = Vec::with_capacity((w / 4 + 1) * (h / 4 + 1));
        for py in (y..y + h).step_by(4) {
            for px in (x..x + w).step_by(4) {
                out.push(b.gray(px, py));
            }
        }
        out
    }
}
#[derive(Default)]
struct Cache {
    data: Frame,
    obscured_shop: bool,
    stamps: [Option<(Instant, Vec<u8>)>; 12],
    header: scenes::Cues,
    right: scenes::Cues,
    left: scenes::Cues,
    context: scenes::Cues,
    end_controls: placement::Evidence,
    settlement: Option<placement::Settlement>,
    exit_dialog: Option<placement::Dialog>,
    pc_wallet: readouts::Economy,
    classic_wallet: readouts::Economy,
    enemy_bars: bool,
    menu: bool,
    combat: bool,
    start_banner: bool,
    panels: bool,
    lineup_hint: bool,
    icon_rows: Vec<(String, u16)>,
    task_scan: missions::Scan,
    left_tasks: Vec<missions::Reading>,
    right_tasks: Vec<missions::Reading>,
}
#[derive(Clone, Copy)]
enum ScanMode {
    Game { force: bool },
    Screenshot,
}
impl ScanMode {
    // Resizing and refocusing force fresh OCR within the same game. The
    // replay toolbar can disappear while the new geometry is settling.
    fn carries_replay(self, previous: &Cache, has_shop: bool) -> bool {
        matches!(self, Self::Game { .. })
            && previous.data.replay
            && !has_shop
            // A replay's result screen can hide the toolbar for several frames.
            && (!previous.menu || previous.header.end.result())
    }
}
#[test]
fn forced_game_reads_keep_replay_isolation_but_imports_start_fresh() {
    let mut cache = Cache::default();
    let refresh = ScanMode::Game { force: true };
    assert!(!refresh.carries_replay(&cache, false));
    cache.data.replay = true;
    for force in [false, true] {
        let mode = ScanMode::Game { force };
        assert!(mode.carries_replay(&cache, false));
        assert!(!mode.carries_replay(&cache, true));
    }
    assert!(!ScanMode::Screenshot.carries_replay(&cache, false));
    cache.menu = true;
    assert!(!refresh.carries_replay(&cache, false));
    cache.header = scenes::Cues::read(
        &[Line {
            s: "对局结算".into(),
            x: 0.,
            y: 0.,
            h: 12.,
        }],
        &[],
    );
    assert!(refresh.carries_replay(&cache, false));
    cache.menu = false;
    assert!(refresh.carries_replay(&cache, false));
}
impl Cache {
    // A few pixels distinguish 84 from 64. A coarse cache key for the
    // whole HUD can miss that change, so read the small counter every frame.
    fn refresh_pc_gold(&mut self, src: &Pixels, rail: Option<shop::rail::Rail>) {
        let band = crate::viewport::Viewport::from((src.width, src.height)).shop_pixels(src);
        self.data.economy.gold = readouts::strip_gold(&band, true, rail);
    }
    fn changed(&mut self, index: usize, region: Region, b: &Pixels, force: bool) -> bool {
        let key = region.key(b);
        if !force {
            if let Some((last, old)) = &self.stamps[index] {
                if old.len() == key.len() && last.elapsed() < Duration::from_secs(12) {
                    // Recover on the first clear board after a drag, while
                    // still sharing results for byte-identical frames.
                    let overlap = index == 3 && self.data.pieces.iter().any(|p| p.overlap);
                    if overlap {
                        if *old == key {
                            return false;
                        }
                    } else if key
                        .iter()
                        .zip(old)
                        .filter(|(a, b)| a.abs_diff(**b) > 22)
                        .take(7)
                        .count()
                        < 7
                    {
                        return false;
                    }
                }
            }
        }
        self.stamps[index] = Some((Instant::now(), key));
        true
    }
}
fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !"·•.-:：|丨,，".contains(*c))
        .map(|c| c.to_ascii_uppercase())
        .collect::<String>()
        .replace('／', "/")
        .replace('＆', "&")
        .replace('＋', "+")
        .replace("羁绊", "")
        .replace("护衞", "护卫")
}
// Keep explicit costs with the card. Removing the number from “4费”
// would erase a conflicting cost or a distinguishing part of a form.
fn card_label(s: &str) -> String {
    let explicit = s.contains('费');
    s.replace(
        |c: char| (!explicit && c.is_ascii_digit()) || "★☆币￥$".contains(c),
        "",
    )
}

#[test]
fn card_label_preserves_printed_cost() {
    assert_eq!(card_label("★4费青羽"), "4费青羽");
    assert_eq!(card_label("青羽5币"), "青羽");
    assert_eq!(card_label("青羽（4费）"), "青羽（4费）");
}

#[derive(Default)]
struct Observation {
    at: Option<Instant>,
    round: Option<String>,
    gold: Option<u16>,
    level: Option<u16>,
    shop: Vec<String>,
    // Keep the five original slots for PC transactions, including duplicates.
    // The ranker's flattened shop cannot distinguish a moved card from a sale.
    strip: Option<shop::Strip>,
    pending: Option<(Instant, String)>,
    slots: Vec<usize>,
    field: Vec<(u16, u16, u8)>,
}
impl Observation {
    fn from_frame(f: &Frame) -> Self {
        // Keep the occupied slot for the board, never as a transaction
        // baseline. In particular a pending merge cannot cross a drag.
        if f.pieces.iter().any(|p| p.overlap) {
            return Self {
                round: f.round.clone(),
                ..Self::default()
            };
        }
        let slots = f.pieces.iter().filter_map(|p| p.slot).collect::<Vec<_>>();
        Self {
            at: Some(Instant::now()),
            round: f.round.clone(),
            gold: f.economy.gold,
            level: f.economy.level,
            strip: f.strip.rail.is_some().then(|| shop::Strip {
                gold: f.economy.gold,
                ..f.strip.clone()
            }),
            pending: None,
            shop: if f.strip.ids.iter().flatten().count() >= f.shop.len() {
                f.strip.ids.iter().flatten().cloned().collect()
            } else {
                f.shop.clone()
            },
            field: f
                .pieces
                .iter()
                .filter(|p| p.slot.is_none())
                .map(|p| (p.x, p.y, p.star))
                .collect(),
            slots,
        }
    }
    // An intervening reroll changes the purchase baseline without establishing
    // ownership. Only accept a complete lineup and the exact roll fee.
    fn rolled(&mut self, strip: &shop::Strip) {
        if self.gold != strip.gold
            || self.strip.as_ref().is_none_or(|old| {
                old.ids != strip.ids || old.empty != strip.empty || old.rail != strip.rail
            })
        {
            self.pending = None;
        }
        if self.round.is_none()
            || self
                .at
                .is_none_or(|at| at.elapsed() > Duration::from_secs(6))
            || self
                .gold
                .zip(strip.gold)
                .is_none_or(|(a, b)| a.checked_sub(b) != Some(2))
            || strip.ids.iter().any(Option::is_none)
        {
            return;
        }
        let next: Vec<_> = strip.ids.iter().flatten().cloned().collect();
        let changed = self.strip.as_ref().map_or_else(
            || next.iter().zip(&self.shop).filter(|(a, b)| a != b).count(),
            |old| {
                old.ids
                    .iter()
                    .zip(&strip.ids)
                    .filter(|(a, b)| a != b)
                    .count()
            },
        );
        if changed >= 2 {
            self.shop = next;
            self.strip = strip.rail.is_some().then(|| strip.clone());
            self.gold = strip.gold;
        }
    }
    // Payment alone is not a buy. Require a second, independent change to
    // the bench or verified stars before publishing anything to the coach.
    fn paid_card(&self, now: &Self, costs: &BTreeMap<String, u16>) -> Option<String> {
        if self.at?.elapsed() > Duration::from_secs(7)
            || self.round.is_none()
            || self.round != now.round
            || self.level.is_none()
            || self.level != now.level
        {
            return None;
        }
        let (before, after) = (self.strip.as_ref()?, now.strip.as_ref()?);
        if !before.fully_read() || !after.fully_read() || before.rail != after.rail {
            return None;
        }
        let mut changes = before.ids.iter().zip(&after.ids).filter(|(a, b)| a != b);
        let (Some(id), None) = changes.next()? else {
            return None;
        };
        let price = *costs.get(id)?;
        (changes.next().is_none() && price > 0 && self.gold?.checked_sub(now.gold?)? == price)
            .then(|| id.clone())
    }
    // The shop and wallet can settle before the star animation. Keep only the
    // transaction, never a guessed identity. A repeated frame cannot extend it.
    fn merge_payment(&self, now: &mut Self, costs: &BTreeMap<String, u16>) -> Option<String> {
        if self.slots.len() < now.slots.len() {
            return None;
        }
        let (at, id) = if let Some(id) = self.paid_card(now, costs) {
            (now.at?, id)
        } else {
            let (at, id) = self.pending.as_ref()?;
            if at.elapsed() > Duration::from_secs(3)
                || now.round != self.round
                || now.level != self.level
                || now.gold != self.gold
                || now.strip != self.strip
            {
                return None;
            }
            (*at, id.clone())
        };
        if self.slots == now.slots && self.field == now.field {
            now.pending = Some((at, id.clone()));
        }
        Some(id)
    }
    fn purchase(&self, now: &Self, costs: &BTreeMap<String, u16>) -> Option<(usize, String)> {
        if self.at?.elapsed() > Duration::from_secs(7)
            || self.round.is_none()
            || self.round != now.round
            || self.level != now.level
            // Buying and immediately swapping a unit can send a different
            // piece to the newly occupied bench slot. Check the sorted
            // board anchors, allowing only minor health-bar jitter.
            || self.field.is_empty()
            || self.field.len() != now.field.len()
            || self.field.iter().zip(&now.field).any(|(&(x, y, star), &(u, v, rank))| {
                x.abs_diff(u) > 8 || y.abs_diff(v) > 12 || star != rank
            })
            || self.slots.len() + 1 != now.slots.len()
            || !self.slots.iter().all(|i| now.slots.contains(i))
        {
            return None;
        }
        let slot = *now.slots.iter().find(|i| !self.slots.contains(i))?;
        if self.strip.is_some() || now.strip.is_some() {
            return Some((slot, self.paid_card(now, costs)?));
        }
        // Legacy layouts lack the PC frame and verified empty-slot marker.
        // Keep their existing bench checks, never use them for a direct merge.
        if self.shop.len() < 3 || self.shop.len() != now.shop.len() + 1 {
            return None;
        }
        let mut remaining = self.shop.clone();
        for s in &now.shop {
            let i = remaining.iter().position(|x| x == s)?;
            remaining.remove(i);
        }
        let id = remaining.pop()?;
        let price = *costs.get(&id)?;
        if price == 0 || self.gold?.checked_sub(now.gold?)? != price {
            return None;
        }
        Some((slot, id))
    }
}
#[test]
fn wrong_delta_does_not_teach_a_purchase() {
    let prev = Observation {
        round: Some("3-2".into()),
        at: Some(Instant::now()),
        gold: Some(40),
        level: Some(6),
        shop: vec!["1".into(), "2".into(), "3".into()],
        slots: vec![1],
        field: vec![(403, 536, 1), (499, 308, 2)],
        ..Default::default()
    };
    let mut after = Observation {
        round: Some("3-2".into()),
        at: Some(Instant::now()),
        gold: Some(39),
        level: Some(6),
        shop: vec!["1".into(), "2".into()],
        slots: vec![1, 2],
        field: vec![(404, 534, 1), (499, 308, 2)],
        ..Default::default()
    };
    let costs = BTreeMap::from([("3".to_string(), 2)]);
    assert_eq!(prev.purchase(&after, &costs), None);
    after.gold = Some(38);
    assert_eq!(prev.purchase(&after, &costs), Some((2, "3".into())));
    after.field[0] = (385, 298, 1);
    assert_eq!(prev.purchase(&after, &costs), None);
    after.field[0] = (403, 536, 2);
    assert_eq!(prev.purchase(&after, &costs), None);
    after.field[0] = (403, 536, 1);
    after.round = Some("3-3".into());
    assert_eq!(prev.purchase(&after, &costs), None);
    after.round = Some("3-2".into());
    after.slots = vec![0, 2];
    assert_eq!(prev.purchase(&after, &costs), None);
}
#[test]
fn one_purchase_after_a_roll_preserves_duplicates() {
    let mut a = Observation {
        at: Some(Instant::now()),
        round: Some("4-2".into()),
        level: Some(7),
        gold: Some(52),
        shop: vec!["1".into(), "2".into(), "3".into()],
        field: vec![(405, 350, 1)],
        ..Default::default()
    };
    let mut rolled = shop::Strip {
        ids: ["3", "3", "8", "9", "5"].map(|s| Some(s.into())),
        gold: Some(48),
        pc: true,
        ..Default::default()
    };
    a.rolled(&rolled);
    assert_eq!(a.gold, Some(52));
    rolled.gold = Some(50);
    a.rolled(&rolled);
    assert_eq!(a.gold, Some(50));
    let b = Observation {
        at: Some(Instant::now()),
        round: a.round.clone(),
        level: a.level,
        gold: Some(46),
        shop: vec!["3".into(), "8".into(), "9".into(), "5".into()],
        slots: vec![2],
        field: a.field.clone(),
        ..Default::default()
    };
    assert_eq!(
        a.purchase(&b, &BTreeMap::from([("3".into(), 4)])),
        Some((2, "3".into()))
    );
}
// Build these reference tables on the download thread, away from fast shop OCR.
pub(crate) struct Artwork {
    symbols: Bank,
    items: readouts::Items,
}
impl Artwork {
    pub fn load(db: &Value, icons: &Path) -> Self {
        Self {
            symbols: Bank::load(db, icons),
            items: readouts::Items::load(db, icons),
        }
    }
}

pub struct Reader {
    library_set: u64,
    mismatch: Option<u64>,
    engine: OcrEngine,
    fast: shop::Shop,
    local: vision::Local,
    catalog: missions::Catalog,
    symbols: Bank,
    items: readouts::Items,
    recognizer: crate::appearance::Index,
    previous: Observation,
    tracks: tracking::Tracks,
    costs: BTreeMap<String, u16>,
    augments: Vec<(String, String)>,
    cache: Cache,
    trait_keys: Vec<(String, String)>,
    hero_keys: Vec<(String, String)>,
    form_ids: BTreeSet<String>,
    form_bases: BTreeSet<String>,
    field_copies: Vec<&'static str>,
    count: Regex,
    round: Regex,
    menu: Regex,
    panels: Regex,
    pub calls: usize,
    pub(crate) archive: lineup::Watch,
}
impl Reader {
    pub(crate) fn update_art(&mut self, data: Artwork) {
        self.symbols = data.symbols;
        self.items = data.items;
        // A refresh of the catalogue must not throw away the shop baseline,
        // replay isolation, opponent state or a pending one-shot target scan.
        self.cache.stamps[1] = None;
        self.cache.stamps[7] = None;
        self.cache.icon_rows.clear();
        self.archive.refresh_art();
    }

    pub fn new(db: &Value, icons: &Path) -> Result<Self> {
        let lang = Language::CreateLanguage(h!("zh-Hans-CN"))?;
        let engine = OcrEngine::TryCreateFromLanguage(&lang)
            .context("缺少简体中文 OCR，请安装 Windows 中文文字识别")?;
        let mut trait_keys = Vec::new();
        let mut hero_keys = Vec::new();
        let mut form_ids = BTreeSet::new();
        let mut form_bases = BTreeSet::new();
        for t in db["traits"].as_array().context("缺少羁绊")? {
            let name = t["name"].as_str().context("羁绊名称缺失")?;
            trait_keys.push((normalize(name), name.to_owned()));
            let alias = match name {
                "8比特音乐" => "8比特",
                "K/DA" => "KDA",
                "爵士乐" => "爵士",
                _ => continue,
            };
            trait_keys.push((alias.to_owned(), name.to_owned()));
        }
        for h in db["heroes"].as_array().context("缺少英雄")? {
            let name = normalize(h["name"].as_str().context("英雄名称缺失")?);
            let id = h["id"].as_str().context("英雄编号缺失")?;
            let forms = crate::data::list(&h["formLabels"]);
            if name.chars().count() > 5
                && forms.is_empty()
                && !h["name"].as_str().is_some_and(|s| s.contains('·'))
            {
                hero_keys.push((name.chars().take(3).collect(), id.to_owned()));
            }
            if !forms.is_empty() {
                form_ids.insert(id.to_owned());
                if let Some(base) = h["baseName"]
                    .as_str()
                    .map(normalize)
                    .filter(|s| !s.is_empty())
                {
                    form_bases.insert(base);
                }
            }
            for label in forms.iter().filter_map(Value::as_str) {
                hero_keys.push((normalize(label), id.to_owned()));
            }
            hero_keys.push((name, id.to_owned()));
        }
        trait_keys.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
        // Normalization can collapse an abbreviated full name and a printed
        // form. Conflicting spellings must never be resolved by iteration order.
        hero_keys.sort_unstable();
        hero_keys.dedup();
        let mut counts = BTreeMap::new();
        for (k, _) in &hero_keys {
            *counts.entry(k.clone()).or_insert(0usize) += 1;
        }
        hero_keys.retain(|(k, _)| !k.is_empty() && counts[k] == 1);
        hero_keys.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
        Ok(Self {
            library_set: db["set"].as_u64().unwrap_or_default(),
            mismatch: None,
            engine,
            fast: shop::Shop::default(),
            local: vision::Local::open(icons, db),
            catalog: missions::Catalog::new(db),
            trait_keys,
            hero_keys,
            form_ids,
            form_bases,
            field_copies: crate::season_rules::field_copies(db),
            cache: Cache::default(),
            symbols: Bank::load(db, icons),
            items: readouts::Items::load(db, icons),
            recognizer: crate::appearance::Index::open(db, icons),
            previous: Observation::default(),
            tracks: tracking::Tracks::default(),
            costs: crate::data::list(&db["heroes"])
                .iter()
                .filter_map(|h| Some((h["id"].as_str()?.to_owned(), h["price"].as_u64()? as u16)))
                .collect(),
            augments: db["hex"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, s)| Some((normalize(s.as_str()?), id.clone())))
                .collect(),
            calls: 0,
            archive: lineup::Watch::new(icons),
            count: Regex::new(r"(?:^|[^0-9])([1-9]|1[0-5])[/\\][0-9]{1,2}")?,
            round: Regex::new(r"(?:^|\D)([1-9])[—一~–]?([1-7])(?:\D|$)")?,
            menu: Regex::new("设置|基础战斗|商城|藏品|排位赛|阵容推荐|战绩详情|对局结算|快捷键")?,
            panels: Regex::new("阵容编辑|模拟器|英雄图鉴|阵容详情|赛季图鉴")?,
        })
    }
    fn read_text(
        &mut self,
        src: &Pixels,
        region: Region,
        target: usize,
        boost: bool,
    ) -> Result<Vec<Line>> {
        self.calls += 1;
        Self::ocr_text(&self.engine, src, region, target, boost, false)
    }
    fn ocr_text(
        engine: &OcrEngine,
        src: &Pixels,
        region: Region,
        target: usize,
        boost: bool,
        original: bool,
    ) -> Result<Vec<Line>> {
        let (x, y, w, h) = region.bounds(src);
        let scale = (target as f64 / src.width as f64)
            .min(3600. / h as f64)
            .min(3500. / w as f64);
        let (tw, th) = ((w as f64 * scale) as usize, (h as f64 * scale) as usize);
        ensure!(tw >= 8 && th >= 8, "识别区域太小");
        // Write directly into WinRT's 8-bit bitmap, without creating BGRA crop copies.
        let bit = SoftwareBitmap::Create(BitmapPixelFormat::Gray8, tw as i32, th as i32)?;
        {
            let bytes = bit.LockBuffer(BitmapBufferAccessMode::Write)?;
            let plane = bytes.GetPlaneDescription(0)?;
            let reference = bytes.CreateReference()?;
            let access: IMemoryBufferByteAccess = reference.cast()?;
            let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
            unsafe {
                access.GetBuffer(&mut ptr, &mut len)?;
            }
            ensure!(
                !ptr.is_null()
                    && plane.StartIndex >= 0
                    && plane.Stride >= tw as i32
                    && plane.StartIndex as usize + (th - 1) * plane.Stride as usize + tw
                        <= len as usize,
                "无效图像缓冲"
            );
            let out = unsafe { std::slice::from_raw_parts_mut(ptr, len as usize) };
            let coords = |n: usize, max: usize| -> (usize, usize, u32) {
                let v =
                    (((n as f64 + 0.5) / scale - 0.5).clamp(0., (max - 1) as f64) * 256.) as usize;
                (v >> 8, ((v >> 8) + 1).min(max - 1), (v & 255) as u32)
            };
            let xs: Vec<_> = (0..tw).map(|j| coords(j, w)).collect();
            let mut row0 = vec![0u32; tw];
            let mut row1 = vec![0u32; tw];
            let mut last = usize::MAX;
            let interpolate = |row: &mut [u32], py| {
                for (k, &(a, b, fx)) in xs.iter().enumerate() {
                    row[k] = src.gray(x + a, y + py) as u32 * (256 - fx)
                        + src.gray(x + b, y + py) as u32 * fx;
                }
            };
            for i in 0..th {
                let (a, b, fy) = coords(i, h);
                if a != last {
                    if last != usize::MAX && a == last + 1 {
                        std::mem::swap(&mut row0, &mut row1);
                    } else {
                        interpolate(&mut row0, a);
                    }
                    interpolate(&mut row1, b);
                    last = a;
                }
                let start = plane.StartIndex as usize + i * plane.Stride as usize;
                let row = &mut out[start..start + tw];
                for j in 0..tw {
                    let l = ((row0[j] * (256 - fy) + row1[j] * fy + 32768) >> 16) as i32;
                    row[j] = if boost {
                        ((174 - l) * 3).clamp(0, 255) as u8
                    } else {
                        l as u8
                    };
                }
            }
            drop(access);
            reference.Close()?;
            bytes.Close()?;
        }
        let result = engine.RecognizeAsync(&bit)?.get()?;
        bit.Close()?;
        let mut lines = Vec::new();
        for line in result.Lines()? {
            let words = line.Words()?;
            if words.Size()? == 0 {
                continue;
            }
            let mut rect = words.GetAt(0)?.BoundingRect()?;
            if words.Size()? > 1 {
                let n = words.Size()? as f32;
                rect.Y = 0.;
                rect.Height = 0.;
                for word in words {
                    let r = word.BoundingRect()?;
                    rect.Y += r.Y / n;
                    rect.Height += r.Height / n;
                }
            }
            let text = line.Text()?.to_string();
            lines.push(Line {
                s: if original {
                    text.split_whitespace().collect()
                } else {
                    normalize(&text)
                },
                x: rect.X,
                y: rect.Y,
                h: rect.Height,
            });
        }
        Ok(lines)
    }
    fn number(&self, s: &str) -> Option<u8> {
        let t = s.replace('I', "1").replace('O', "0");
        self.count.captures(&t).and_then(|cap| cap[1].parse().ok())
    }
    fn replay_counts(
        &self,
        src: &Pixels,
        left: &[Line],
        bar: Region,
        scale: usize,
        traits: &mut BTreeMap<String, u8>,
    ) {
        for line in left {
            let Some((_, name)) = self.trait_keys.iter().find(|(key, _)| key == &line.s) else {
                continue;
            };
            let Some(n) = traits.get_mut(name).filter(|n| **n == 0) else {
                continue;
            };
            let x = bar.0 + (line.x * 1000. / scale as f32).round() as u16;
            let y = bar.1
                + ((line.y + line.h) * 1000. * src.width as f32 / (scale * src.height) as f32)
                    .round() as u16;
            if let Some(value) = readouts::replay_counter(src, x, y) {
                *n = value;
            }
        }
    }
    fn find_traits(&self, lines: &[Line], out: &mut BTreeMap<String, u8>) {
        for line in lines {
            if line.s.chars().count() > 18 {
                continue;
            }
            let Some((key, name)) = self.trait_keys.iter().find(|(k, _)| line.s.contains(k)) else {
                continue;
            };
            let rest = line.s.replace(key, "");
            let n = self
                .number(&rest)
                .or_else(|| rest.parse::<u8>().ok().filter(|n| *n > 0 && *n <= 15))
                .or_else(|| {
                    lines
                        .iter()
                        .filter(|a| {
                            a.y > line.y + line.h * 0.45
                                && a.y < line.y + line.h * 2.15
                                && (a.x - line.x).abs() < line.h * 3.
                        })
                        .find_map(|a| self.number(&a.s))
                })
                .unwrap_or(0);
            if rest.chars().count() > 7 && n == 0 {
                continue;
            }
            let cell = out.entry(name.clone()).or_default();
            if *cell == 0 {
                *cell = n;
            }
        }
    }
    fn find_heroes(&self, mut lines: Vec<Line>, out: &mut Vec<String>, shop: bool) {
        lines.sort_by(|a, b| a.x.total_cmp(&b.x));
        for line in lines {
            let mut text = card_label(&line.s);
            if !shop {
                text = text
                    .trim_start_matches("英雄")
                    .trim_start_matches("弈子")
                    .trim_end_matches(['星', '级'])
                    .to_string();
            }
            // Do not let stripping another card turn a partial form into a match.
            let whole = text.as_str();
            let mut rest = whole.to_owned();
            for (key, id) in &self.hero_keys {
                let found = if self.form_ids.contains(id) {
                    whole == key
                } else {
                    rest == *key || (shop && key.chars().count() >= 2 && rest.contains(key))
                };
                if found {
                    if !out.contains(id) {
                        out.push(id.clone());
                    }
                    rest = rest.replace(key, "");
                }
            }
        }
    }
    fn pc_health(&mut self, src: &Pixels, desktop: bool) -> Result<Option<u16>> {
        let rows = self.read_text(src, Region(853, 85, 966, 710), 2650, true)?;
        self.cache.right = scenes::Cues::read(&rows, &self.augments);
        self.cache.right_tasks = self.catalog.parse(&rows);
        if !self.cache.right_tasks.is_empty() {
            return Ok(None);
        }
        if rows.iter().any(|l| l.s.contains("伤害")) {
            return Ok(None);
        }
        if desktop {
            return Ok(readouts::desktop_health(src));
        }
        let mut numbers = rows
            .iter()
            .filter_map(|l| {
                let n = l.s.parse::<u16>().ok()?;
                if n > 100 || l.h < 12. {
                    return None;
                }
                Some((l, n))
            })
            .collect::<Vec<_>>();
        if numbers.len() == 1
            && rows.len() >= 4
            && numbers[0].0.h > 28.
            && rows.iter().filter(|l| l.h * 1.22 < numbers[0].0.h).count() >= 3
        {
            return Ok(Some(numbers[0].1));
        }
        if numbers.len() < 2 {
            return Ok(None);
        }
        numbers.sort_by(|a, b| b.0.h.total_cmp(&a.0.h));
        if numbers[0].0.h > numbers[1].0.h * 1.16 {
            return Ok(Some(numbers[0].1));
        }
        numbers.retain(|(l, _)| {
            !rows.iter().any(|name| {
                name.s.parse::<u32>().is_err() && name.y < l.y && l.y - name.y < l.h * 2.35
            })
        });
        Ok(if numbers.len() == 1 {
            Some(numbers[0].1)
        } else {
            None
        })
    }
    fn choices(&mut self, src: &Pixels) -> Result<Vec<String>> {
        self.cache.data.choice_centers = None;
        let pc = !pieces::titles_visible(src);
        if pc && !pieces::pc_titles(src) {
            return Ok(vec![]);
        }
        let mut result = vec![];
        let centers = if pc { [277, 500, 723] } else { [237, 500, 763] };
        for x in centers {
            let area = if pc {
                Region(x - 108, 318, x + 108, 637)
            } else {
                Region(x - 106, 329, x + 106, 389)
            };
            let mut found = String::new();
            for (scale, boost) in [(2800, true), (3400, false)] {
                let text = self
                    .read_text(src, area, scale, boost)?
                    .into_iter()
                    .filter(|l| !pc || l.s.chars().count() <= 16)
                    .map(|l| l.s)
                    .collect::<String>();
                if let Some((_, id)) = self
                    .augments
                    .iter()
                    .filter(|(n, _)| {
                        !n.is_empty()
                            && (text == *n || (n.chars().count() >= 2 && text.contains(n)))
                    })
                    .max_by_key(|(n, _)| n.len())
                {
                    found = id.clone();
                    break;
                }
            }
            result.push(found);
        }
        if result.iter().filter(|v| !v.is_empty()).count() >= 2 {
            self.cache.data.choice_centers = Some(centers);
            Ok(result)
        } else {
            Ok(vec![])
        }
    }
    // A pasted frame may come from a recording with a small HUD and playback
    // controls overlapping the shop. Only retry incomplete fields, never in
    // the periodic capture loop or on a menu or augment screen.
    pub fn screenshot(&mut self, src: Pixels) -> Result<Frame> {
        let src = crate::viewport::Viewport::detect(&src).pixels(&src);
        let mut frame = self.scan_frame(Pixels { ..src }, ScanMode::Screenshot, None, false)?;
        if frame.replay || !frame.matched || !frame.pc || !frame.choices.is_empty() {
            return Ok(frame);
        }
        let stage = readouts::compact_stage(&src);
        if stage.is_some() && frame.economy.xp.is_none() {
            readouts::compact_wallet(&src, &mut frame.economy);
        }
        if frame.round.is_none() {
            frame.round = stage;
        }
        if frame.shop.len() < 3 {
            let (band, scale, boost) = if src.width < 2000 {
                (Region(303, 911, 827, 992), 5470, false)
            } else {
                (Region(303, 958, 827, 992), 5500, true)
            };
            if let Ok(mut lines) = self.read_text(&src, band, scale, boost) {
                // The upper lines list traits, even if the OCR returns a valid hero name.
                let names_start = f32::from(955u16.saturating_sub(band.1))
                    * (scale * src.height) as f32
                    / (1000 * src.width) as f32;
                lines.retain(|l| l.y + l.h >= names_start);
                let mut retry = Vec::new();
                self.find_heroes(lines, &mut retry, true);
                for id in frame.shop {
                    if !retry.contains(&id) {
                        retry.push(id);
                    }
                }
                retry.truncate(5);
                frame.shop = retry;
            }
        }
        if frame.missions.is_empty()
            && !self.cache.task_scan.panel_visible()
            && !frame.traits.is_empty()
            && frame.traits.values().all(|&n| n == 0)
        {
            self.compact_traits(&src, &mut frame.traits);
        }
        Ok(frame)
    }
    fn compact_traits(&mut self, src: &Pixels, traits: &mut BTreeMap<String, u8>) {
        let bar = Region(55, 140, 145, 724);
        let scale = 5750;
        if let Ok(lines) = self.read_text(src, bar, scale, true) {
            self.find_traits(&lines, traits);
            let mut rows = Vec::new();
            for l in &lines {
                if let Some((_, name)) = self.trait_keys.iter().find(|(k, _)| k == &l.s) {
                    let y = bar.1
                        + ((l.y + l.h) * src.width as f32 * 1000. / (scale * src.height) as f32)
                            .round() as u16;
                    rows.push((name, y));
                    let x = bar.0 + (l.x * 1000. / scale as f32).round() as u16;
                    if let Some(n) = readouts::compact_counter(src, x, y) {
                        if let Some(v) = traits.get_mut(name).filter(|v| **v == 0) {
                            *v = n;
                        }
                    }
                }
            }
            // A dim icon can resemble a different trait. Prefer a clear label
            // on the same row. Keep other rows even when their text is faint.
            if rows.len() >= 3 {
                for (name, y) in &self.cache.icon_rows {
                    if rows.iter().any(|(v, _)| *v == name) || traits.get(name) != Some(&0) {
                        continue;
                    }
                    if rows.iter().any(|(_, v)| v.abs_diff(*y) <= 16) {
                        traits.remove(name);
                    } else if let Some(n) = readouts::compact_counter(src, 82, *y) {
                        traits.insert(name.clone(), n);
                    }
                }
            }
        }
    }
    pub(crate) fn reset_fast_cache(&mut self) {
        self.fast = shop::Shop::default();
    }
    pub fn observe_roll(&mut self, strip: &shop::Strip) {
        self.previous.rolled(strip);
    }
    pub fn scan(&mut self, src: Pixels, force: bool) -> Result<Frame> {
        self.scan_game(src, force, None, false)
    }
    pub(crate) fn pending_settlement(&self) -> Option<u64> {
        self.cache.settlement.as_ref()?.pending_id()
    }
    fn read_result(
        &mut self,
        src: &Pixels,
        mode: ScanMode,
        output: &mut Frame,
        primary: placement::Evidence,
        previous: Option<placement::Settlement>,
    ) -> Result<()> {
        if output.replay || !primary.result() || self.cache.lineup_hint {
            return Ok(());
        }
        // Both page headers and centre banners can appear before the rank animates in.
        // Re-read just the title panel when it changes. Never cache a rank on a board.
        let panel = Region(275, 48, 725, 425);
        let refresh = self.cache.changed(9, panel, src, previous.is_none());
        let mut end = previous.unwrap_or_default();
        if refresh {
            let lines = self.read_text(src, panel, 1800, true)?;
            end.detail = scenes::Cues::read(&lines, &[]).end;
            if primary.merge(end.detail).needs_rank() {
                let raw = self.read_text(src, panel, 1800, false)?;
                end.detail = end.detail.merge(scenes::Cues::read(&raw, &[]).end);
            }
        }
        if !primary.merge(end.detail).result() {
            return Ok(());
        }
        self.finish_result(mode, output, primary, end);
        Ok(())
    }

    fn finish_result(
        &mut self,
        mode: ScanMode,
        output: &mut Frame,
        primary: placement::Evidence,
        mut end: placement::Settlement,
    ) {
        output.finished = true;
        output.place = end.resolve(primary);
        if matches!(mode, ScanMode::Game { .. }) {
            output.settlement_id = Some(end.id());
            self.cache.settlement = Some(end);
        }
    }
    pub(crate) fn scan_game(
        &mut self,
        src: Pixels,
        force: bool,
        archive_db: Option<&Value>,
        targeted: bool,
    ) -> Result<Frame> {
        self.scan_frame(src, ScanMode::Game { force }, archive_db, targeted)
    }
    fn scan_frame(
        &mut self,
        src: Pixels,
        mode: ScanMode,
        archive_db: Option<&Value>,
        targeted: bool,
    ) -> Result<Frame> {
        let force = match mode {
            ScanMode::Game { force } => force,
            ScanMode::Screenshot => true,
        };
        let (w, h) = (src.width, src.height);
        ensure!(
            w >= 480 && h >= 270 && w >= h && w <= 16384 && h <= 8192,
            "请选择完整横屏对局截图"
        );
        // A hidden replay toolbar or a jump between rounds must not turn a
        // replay into a paid live session. Exit on a real shop or a menu.
        let controls = readouts::replay_controls(&src);
        let rail = if controls {
            None
        } else {
            shop::rail::locate(&src)
        };
        let obscured = rail.is_some_and(shop::rail::Rail::labels_cut);
        let rail = rail.filter(|_| !obscured);
        let replay = controls
            || readouts::replay_icon(&src)
            || mode.carries_replay(&self.cache, rail.is_some());
        let hidden_shop = obscured || replay && rail.is_none();
        let changed_mode = replay != self.cache.data.replay;
        if changed_mode {
            self.fast = shop::Shop::default();
            self.recognizer.clear_transient();
        }
        if changed_mode || force || self.cache.data.width != w || self.cache.data.height != h {
            self.cache = Cache::default();
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
        }
        // A non-result, a forced read or any early return ends the previous sequence.
        let previous_end = self.cache.settlement.take();
        let pending_dialog = self.cache.exit_dialog.take();
        let mut output = Frame {
            replay,
            width: w,
            height: h,
            ..Default::default()
        };
        self.cache.data.width = w;
        self.cache.data.height = h;
        self.cache.data.replay = replay;
        self.cache.obscured_shop = hidden_shop;
        let layout_changed = self.cache.data.strip.rail.is_some() != rail.is_some();
        if self.cache.changed(0, HEAD, &src, force || layout_changed) {
            let lines = self.read_text(&src, HEAD, 2800, false)?;
            self.cache.lineup_hint = lineup::hint(&lines);
            self.cache.header = scenes::Cues::read(&lines, &self.augments);
            if !replay
                && rail.is_none()
                && !self.cache.lineup_hint
                && self.cache.header.end.retry_heading(&lines)
            {
                let retry = self.read_text(&src, HEAD, 1800, true)?;
                self.cache.header.end = self
                    .cache
                    .header
                    .end
                    .merge(scenes::Cues::read(&retry, &[]).end);
            }
            self.cache.menu = lines.iter().any(|l| self.menu.is_match(&l.s));
            self.cache.combat = lines.iter().any(|l| {
                ["战斗环节", "战斗阶段", "战斗中", "对战阶段"]
                    .iter()
                    .any(|k| l.s.contains(k))
            });
            self.cache.data.round = if controls {
                lines
                    .iter()
                    .filter(|l| l.x < 150. && l.y < 110.)
                    .find_map(|l| {
                        let text = l.s.replace('．', "");
                        let cap = self.round.captures(&text)?;
                        Some(format!("{}-{}", &cap[1], &cap[2]))
                    })
                    .or_else(|| readouts::replay_stage(&src))
            } else {
                (rail.is_some() || replay)
                    .then(|| readouts::desktop_stage(&src))
                    .flatten()
                    .or_else(|| readouts::stage(&src))
                    .or_else(|| readouts::pc_stage(&src))
                    .or_else(|| readouts::compact_stage(&src))
                    .or_else(|| {
                        lines
                            .iter()
                            .filter(|l| l.x > 660. && l.x < 1410.)
                            .find_map(|l| {
                                self.round
                                    .captures(&l.s)
                                    .map(|c| format!("{}-{}", &c[1], &c[2]))
                            })
                    })
            };
        }
        // A PC drawer can cover only part of the live board. Never feed its
        // guide portraits to ownership tracking, training or AI.
        if force || changed_mode {
            self.archive.reset();
        }
        let allow_page = !replay
            && !self.cache.header.end.result()
            && !self.cache.header.scout
            && !self.cache.header.draft
            && self.mismatch.is_none();
        let status = if let Some(db) = archive_db.filter(|_| {
            allow_page
                && (targeted
                    || (rail.is_none() && !self.cache.combat && self.cache.data.round.is_none()))
        }) {
            self.archive
                .observe(&self.engine, &src, db, self.cache.lineup_hint, targeted)
                .then(|| self.archive.status())
        } else {
            self.archive.reset();
            (allow_page && lineup::covered(&src)).then_some("covered")
        };
        if let Some(status) = status {
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
            self.recognizer.clear_transient();
            output.lineup_page = Some(status);
            self.cache.data = output.clone();
            self.cache.stamps[1..].fill(None);
            return Ok(output);
        }
        if self.cache.header.end.result() || self.cache.menu {
            if self.mismatch.take().is_some() {
                self.cache.stamps[1] = None;
            }
            self.read_result(&src, mode, &mut output, self.cache.header.end, previous_end)?;
            if output.finished && output.place.is_none() {
                self.cache.exit_dialog = pending_dialog;
            }
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
            self.recognizer.clear_transient();
            return Ok(output);
        }
        if hidden_shop {
            self.cache.data.pc = true;
            // A cropped shop and an expanded replay timeline both hide
            // the title strip. Neither can prove a refresh or a purchase.
            // Do not leave a prior visible shop in the preview or its caches.
            self.cache.data.shop.clear();
            self.cache.data.strip = Default::default();
            self.fast = shop::Shop::default();
            self.cache.data.economy = readouts::Economy {
                hp: self.cache.data.economy.hp,
                ..Default::default()
            };
            self.cache.stamps[2] = None;
            self.cache.stamps[4] = None;
        } else if self.cache.changed(
            4,
            Region(136, 746, 572, 869),
            &src,
            force || self.cache.data.strip.rail.map(|r| r.edge) != rail.map(|r| r.edge),
        ) {
            readouts::wallet(&src, &mut self.cache.classic_wallet);
            self.cache.pc_wallet = readouts::pc_wallet(&src);
            if self.cache.pc_wallet.xp.is_none() && readouts::compact_stage(&src).is_some() {
                readouts::compact_wallet(&src, &mut self.cache.pc_wallet);
            }
            if let Some(r) = rail {
                readouts::desktop_level_xp(&src, r, &mut self.cache.pc_wallet);
            }
            let a = &self.cache.classic_wallet;
            let p = &self.cache.pc_wallet;
            let pc = rail.is_some()
                || (p.level.is_some() && p.gold.is_some())
                    && (a.level.is_none() || a.gold.is_none() || p.xp.is_some() && a.xp.is_none());
            if pc != self.cache.data.pc {
                self.cache.stamps[5] = None;
                self.cache.stamps[1] = None;
            }
            self.cache.data.pc = pc;
            let hp = self.cache.data.economy.hp;
            self.cache.data.economy = if pc { p.clone() } else { a.clone() };
            self.cache.data.economy.hp = hp;
        }
        let pc = self.cache.data.pc;
        // The wide scan can still identify the layout. Without a measured
        // rail, only the centred, plain numeric label can authorize spending.
        if pc
            && !hidden_shop
            && (rail.is_some() || (matches!(mode, ScanMode::Game { .. }) && !replay))
        {
            self.cache.refresh_pc_gold(&src, rail);
        }
        if self
            .cache
            .changed(5, Region(853, 81, 995, 823), &src, force || layout_changed)
        {
            self.cache.data.economy.hp = if replay {
                readouts::desktop_health(&src)
            } else if pc {
                self.pc_health(&src, rail.is_some())?
            } else {
                self.cache.right_tasks.clear();
                self.cache.right = scenes::Cues::default();
                readouts::health(&src)
            };
        }
        self.cache.data.economy.timer = if controls {
            None
        } else if rail.is_some() {
            readouts::desktop_timer(&src)
        } else if pc {
            readouts::pc_timer(&src)
        } else {
            readouts::timer(&src)
        };
        if self
            .cache
            .changed(6, Region(125, 318, 875, 637), &src, force)
        {
            self.cache.data.choices = self.choices(&src)?;
        }
        if !self.cache.data.choices.is_empty() && self.mismatch.is_none() {
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
            output.choices = self.cache.data.choices.clone();
            output.choice_centers = self.cache.data.choice_centers;
            output.round = self.cache.data.round.clone();
            output.matched = true;
            return Ok(output);
        }
        if self.cache.changed(1, LEFT, &src, force) {
            let bar = if replay {
                Region(35, 135, 133, 750)
            } else if pc {
                Region(58, 126, 210, 773)
            } else {
                Region(0, 75, 166, 794)
            };
            let scale = match (replay, w) {
                (true, ..1600) => 2600,
                (true, _) => 4000,
                _ => 4300,
            };
            let left = self.read_text(&src, bar, scale, true)?;
            let mut evidence = season_guard::Evidence::default();
            if self.library_set == 19 {
                evidence.add(&left);
            }
            self.cache.left = scenes::Cues::read(&left, &self.augments);
            self.cache.left_tasks = self.catalog.parse(&left);
            self.cache.panels = left.iter().any(|l| self.panels.is_match(&l.s));
            let mut traits = BTreeMap::new();
            if self.cache.left_tasks.is_empty() {
                self.find_traits(&left, &mut traits);
                if replay {
                    self.replay_counts(&src, &left, bar, scale, &mut traits);
                }
            }
            if traits.len() < 3 || traits.values().any(|v| *v == 0) {
                let raw_scale = if replay { 3500 } else { 3650 };
                let raw = self.read_text(
                    &src,
                    if pc { bar } else { Region(0, 75, 148, 794) },
                    raw_scale,
                    false,
                )?;
                if self.library_set == 19 {
                    evidence.add(&raw);
                }
                if self.cache.left_tasks.is_empty() {
                    self.cache.left_tasks = self.catalog.parse(&raw);
                }
                if self.cache.left_tasks.is_empty() {
                    self.find_traits(&raw, &mut traits);
                    if replay {
                        self.replay_counts(&src, &raw, bar, raw_scale, &mut traits);
                    }
                }
            }
            let mismatch = evidence.suspect(self.library_set, self.mismatch, &traits);
            if self.mismatch != mismatch {
                self.mismatch = mismatch;
                self.fast = shop::Shop::default();
                self.previous = Observation::default();
                self.tracks = tracking::Tracks::default();
                self.recognizer.clear_transient();
                // Reuse only the trait stamp while blocked. Never carry a matching shop or
                // a partially learned board across the transition, even at identical resolution.
                if mismatch.is_some() {
                    let stamp = self.cache.stamps[1].take();
                    self.cache = Cache::default();
                    self.cache.stamps[1] = stamp;
                    self.cache.data.width = w;
                    self.cache.data.height = h;
                    self.cache.data.pc = pc;
                    self.cache.data.replay = replay;
                    self.cache.obscured_shop = hidden_shop;
                }
            }
            if self.mismatch.is_some() {
                output.season_mismatch = self.mismatch;
                return Ok(output);
            }
            // Replay nameplates are farther left. An icon from the ordinary
            // layout may overlap a different trait, so prefer the printed name.
            if !replay {
                self.cache.icon_rows = self.symbols.matches(&src);
                for (name, _) in &self.cache.icon_rows {
                    traits.entry(name.clone()).or_default();
                }
            }
            if pc
                && !replay
                && traits.values().all(|&n| n == 0)
                && !traits.is_empty()
                && self.cache.left_tasks.is_empty()
                && !self.cache.panels
                && readouts::compact_stage(&src).is_some()
            {
                self.compact_traits(&src, &mut traits);
            }
            self.cache.data.traits = traits;
        }
        if self.mismatch.is_some() {
            output.season_mismatch = self.mismatch;
            return Ok(output);
        }
        if !hidden_shop
            && (self.cache.changed(
                2,
                SHOP,
                &src,
                force
                    || self.cache.data.strip.rail != rail
                    || self.cache.data.strip.changed_form(&src),
            ) || self.cache.data.strip.pc != pc)
        {
            let mut strip = shop::Strip {
                pc,
                rail,
                ..Default::default()
            };
            let mut shop = Vec::new();
            if rail.is_some() {
                self.pc_names(&src, &mut strip)?;
            } else {
                let boosted = self.read_text(&src, Region(95, 940, 963, 1000), 3750, true)?;
                shop::parse(
                    &boosted,
                    Region(95, 940, 963, 1000),
                    3750,
                    pc,
                    &self.hero_keys,
                    &mut strip,
                );
                self.find_heroes(boosted, &mut shop, true);
            }
            if shop.len() < 5 && strip.ids.iter().any(Option::is_none) {
                let (area, res) = if let Some(r) = rail {
                    (r.retry_region(false), 4850)
                } else {
                    (SHOP, 3600)
                };
                let lines = self.read_text(&src, area, res, false)?;
                shop::parse(&lines, area, res, pc, &self.hero_keys, &mut strip);
                self.find_heroes(lines, &mut shop, true);
                // Unpositioned text cannot undo a rejected form or add a
                // second variant when we have an anchored PC shop.
                if rail.is_some() {
                    shop.retain(|id| !self.form_ids.contains(id));
                }
            }
            let hud = self.cache.data.economy.level.is_some()
                && self.cache.data.economy.gold.is_some()
                && (self.cache.data.round.is_some() || !self.cache.data.traits.is_empty());
            if !self.cache.panels
                && !self.cache.menu
                && (!shop.is_empty() || strip.ids.iter().any(Option::is_some) || hud)
            {
                self.local
                    .fill_shop(&src, &mut strip, &self.hero_keys, false);
            }
            for id in strip.names() {
                if !shop.contains(&id) {
                    shop.push(id);
                }
            }
            shop.truncate(5);
            self.cache.data.shop = shop;
            strip.verify_empty(&src, false);
            self.prime_shop(&src, &strip);
            self.cache.data.strip = strip;
        }
        // A missing shop alone is never a scout or an end-of-game signal.
        // Restrict fallback text recognition to a small header when ordinary controls are gone.
        if self.cache.data.shop.is_empty() && self.cache.data.economy.gold.is_none() {
            let region = Region(280, 20, 755, 240);
            if self.cache.changed(8, region, &src, force) {
                let lines = self.read_text(&src, region, 2100, true)?;
                self.cache.context = scenes::Cues::read(&lines, &[]);
                if !replay && rail.is_none() && self.cache.context.end.retry_heading(&lines) {
                    let retry = self.read_text(&src, region, 1800, true)?;
                    self.cache.context.end = self
                        .cache
                        .context
                        .end
                        .merge(scenes::Cues::read(&retry, &[]).end);
                }
            }
        } else {
            self.cache.context = scenes::Cues::default();
            self.cache.stamps[8] = None;
        }
        let cues = [
            &self.cache.header,
            &self.cache.right,
            &self.cache.left,
            &self.cache.context,
        ];
        let mut end = cues
            .iter()
            .fold(placement::Evidence::default(), |acc, c| acc.merge(c.end));
        if !replay
            && rail.is_none()
            && !self.cache.combat
            && !self.cache.lineup_hint
            && !self.cache.panels
            && self.cache.data.round.is_none()
            && !end.result()
            && end.place().is_some()
            && self.cache.context.end.place().is_some()
        {
            // A detached rank in the centre is not enough. The narrow button
            // row is scanned only after the shop, gold and stage have gone.
            let buttons = Region(292, 837, 964, 978);
            let mut controls = self.cache.end_controls;
            if self.cache.changed(11, buttons, &src, force) {
                let rows = self.read_text(&src, buttons, 2100, true)?;
                controls = placement::Evidence::controls(&rows);
                self.cache.end_controls = controls;
            }
            end = end.merge(controls);
        } else {
            self.cache.stamps[11] = None;
        }
        if end.result() {
            self.read_result(&src, mode, &mut output, end, previous_end)?;
            if output.finished && output.place.is_none() {
                self.cache.exit_dialog = pending_dialog;
            }
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
            self.recognizer.clear_transient();
            return Ok(output);
        }
        let cues = [
            &self.cache.header,
            &self.cache.right,
            &self.cache.left,
            &self.cache.context,
        ];
        if cues.iter().any(|c| c.draft) {
            output.draft = true;
            output.round = self.cache.data.round.clone();
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
            return Ok(output);
        }
        let scout = cues.iter().any(|c| c.scout);
        self.cache.data.picked = cues
            .iter()
            .flat_map(|c| c.picked.iter().cloned())
            .take(3)
            .collect();
        if scout != self.cache.data.scout {
            self.cache.data.scout = scout;
            self.cache.stamps[3] = None;
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
        }
        let changed =
            self.cache
                .changed(3, Region(165, 110, 833, 798), &src, force || layout_changed);
        if changed {
            let style = if replay || rail.is_some() {
                pieces::BarStyle::Desktop
            } else if pc {
                pieces::BarStyle::CompactPc
            } else {
                pieces::BarStyle::Classic
            };
            self.cache.data.pieces = pieces::detect(&src, style);
            self.cache.enemy_bars = pieces::enemy_bars(&src);
        }
        let was_combat = self.cache.data.combat;
        // The native transition banner is below the stage bar. Gate OCR by
        // its blue plate, and only re-read that small crop when it changes.
        let banner = Region(448, 113, 556, 155);
        if !pc || self.cache.combat || self.cache.enemy_bars || !readouts::blue_banner(&src) {
            self.cache.start_banner = false;
            self.cache.stamps[10] = None;
        } else if self.cache.changed(10, banner, &src, force) {
            self.cache.start_banner = self
                .read_text(&src, banner, 3850, false)?
                .iter()
                .any(|l| l.s.contains("战斗开始"));
        }
        self.cache.data.combat =
            self.cache.combat || self.cache.enemy_bars || self.cache.start_banner;
        let changed = changed || was_combat != self.cache.data.combat;
        let c = &self.cache.data;
        output.matched = !self.cache.panels
            && (c.traits.len() >= 2
                || (c.traits.len() == 1
                    && (c.round.is_some()
                        || !c.shop.is_empty()
                        || c.traits.values().any(|&n| n > 0)))
                || c.shop.len() >= 2
                || (c.economy.level.is_some()
                    && c.economy.gold.is_some()
                    && (c.round.is_some() || c.pieces.len() >= 2 || c.economy.hp.is_some())));
        output.scout = scout;
        if !output.matched {
            output.board_gap = !self.cache.panels && !scout && !replay && self.mismatch.is_none();
            if output.board_gap
                && matches!(mode, ScanMode::Game { force: false })
                && !targeted
                && !self.cache.lineup_hint
                && !hidden_shop
                && rail.is_none()
                // The old blue results panel looks like a battle banner.
                // Only an explicit combat header vetoes an otherwise empty screen.
                && !self.cache.combat
                && placement::Dialog::clear_of_board(c, end)
            {
                if let Some(mut dialog) = pending_dialog {
                    if let Some(detail) = dialog.probe(&src, Instant::now(), |region| {
                        self.read_text(&src, region, placement::DIALOG_SCALE, true)
                    })? {
                        let primary = end.merge(detail);
                        if primary.result() && primary.place().is_some() {
                            let mut result = previous_end.unwrap_or_default();
                            result.detail = Default::default();
                            self.finish_result(mode, &mut output, primary, result);
                            output.board_gap = false;
                            self.recognizer.clear_transient();
                        }
                    }
                    self.cache.exit_dialog = Some(dialog);
                }
            }
            self.previous = Observation::default();
            self.tracks = tracking::Tracks::default();
            self.cache.data.units.clear();
            self.cache.task_scan = missions::Scan::default();
            self.cache.data.missions.clear();
            self.cache.stamps[3] = None;
            return Ok(output);
        }
        if !scout
            && !replay
            && !targeted
            && matches!(mode, ScanMode::Game { .. })
            && self.cache.data.round.is_some()
        {
            self.cache.exit_dialog = Some(placement::Dialog::new(Instant::now()));
        }
        let panel_was_visible = self.cache.task_scan.panel_visible();
        let mut tasks = self.missions(&src, force);
        for t in self.cache.left_tasks.iter().chain(&self.cache.right_tasks) {
            if !tasks.iter().any(|r| r.id == t.id) {
                tasks.push(t.clone());
            }
        }
        let changed = changed || panel_was_visible != self.cache.task_scan.panel_visible();
        self.cache.data.missions = tasks;
        if self.cache.changed(7, Region(0, 95, 58, 782), &src, force) {
            self.cache.data.items = self.items.read(&src);
        }
        self.cache.data.events.clear();
        if changed && !self.cache.data.combat && !scout && !self.cache.task_scan.panel_visible() {
            self.local.refine(&src, &mut self.cache.data.pieces, force);
        }
        let own_board = !replay
            && !scout
            && !self.cache.data.combat
            && !self.cache.task_scan.panel_visible()
            && matches!(mode, ScanMode::Game { .. });
        let mut observation = if !own_board {
            self.tracks = tracking::Tracks::default();
            Observation::default()
        } else {
            Observation::from_frame(&self.cache.data)
        };
        let purchase = self.previous.purchase(&observation, &self.costs);
        let merge_payment = self.previous.merge_payment(&mut observation, &self.costs);
        if self
            .previous
            .round
            .as_deref()
            .is_some_and(|r| !r.starts_with('1'))
            && observation
                .round
                .as_deref()
                .is_some_and(|r| r.starts_with('1'))
        {
            self.recognizer.clear_transient();
            self.tracks = tracking::Tracks::default();
        }
        self.previous = observation;
        if changed {
            let mut units = Vec::new();
            let scales = if w < 1600 {
                [(2180, true), (2700, false)]
            } else {
                [(2336, true), (2180, false)]
            };
            // Avoid scanning the animated center if only models are visible.
            let labels = !self.cache.data.combat
                && (self.cache.data.pieces.is_empty() || pieces::has_labels(&src));
            for (t, b) in scales.into_iter().take(if labels { 2 } else { 0 }) {
                let mut lines = self.read_text(&src, BOARD, t, b)?;
                // The quest overlay also prints card names. It is not a board piece.
                lines.retain(|l| {
                    !self.cache.task_scan.covers(l, t, &src)
                        && (self.cache.task_scan.panel_visible()
                            || !self.catalog.is_task_label(&l.s, &self.cache.data.missions))
                });
                for line in &lines {
                    if let Some((_, id)) = self
                        .hero_keys
                        .iter()
                        .find(|(k, _)| k == &line.s && k.chars().count() >= 2)
                    {
                        let x = BOARD.0 as f32 + 1000. * (line.x + line.h) / t as f32;
                        let y = BOARD.1 as f32 + 1000. * line.y * w as f32 / (t * h) as f32;
                        let mut candidates = self.cache.data.pieces.iter_mut().filter(|p| {
                            (p.x as f32 - x).abs() < 34.
                                && (-36.0..=145.).contains(&(y - p.y as f32))
                        });
                        if let Some(one) = candidates.next() {
                            if !one.overlap && candidates.next().is_none() {
                                one.name = Some(id.clone());
                                one.confidence = 98;
                            }
                        }
                    }
                }
                // PC reward animations show card names over the board.
                // Keep only labels anchored to a piece in this layout.
                if !replay && rail.is_none() {
                    self.find_heroes(lines, &mut units, false);
                }
                if !units.is_empty() {
                    break;
                }
            }
            if units.len() > 12 {
                units.clear();
            }
            let board = &mut self.cache.data;
            if !board.combat {
                if !scout && !replay {
                    self.recognizer.observe_labels(&mut board.pieces);
                }
                self.recognizer.classify(&mut board.pieces);
            }
            if own_board {
                // Resolve existing names first. A payment must not train the
                // new bench portrait when a same-star swap occurred in place.
                let purchase = purchase.filter(|(slot, id)| {
                    let Some(index) = self.tracks.purchase_slot(board, *slot, id) else {
                        return false;
                    };
                    let piece = &mut board.pieces[index];
                    self.recognizer.remember(piece, id);
                    piece.name.as_ref() == Some(id)
                });
                if self
                    .previous
                    .pending
                    .as_ref()
                    .is_some_and(|(_, id)| !self.tracks.unchanged_pair(&board.pieces, id))
                {
                    self.previous.pending = None;
                }
                self.tracks.update(
                    board,
                    purchase
                        .as_ref()
                        .map(|(_, id)| tracking::Payment::Bench(id))
                        .or_else(|| {
                            merge_payment
                                .as_deref()
                                .map(tracking::Payment::PossibleMerge)
                        }),
                    &self.costs,
                );
            }
            // Last source only. No learned labels, temporal propagation or purchase events.
            if !board.combat
                && !scout
                && (rail.is_some() || replay)
                && (1280..=4096).contains(&w)
                && crate::viewport::wide(w, h)
            {
                let scan = &self.cache.task_scan;
                self.local.identify(&mut board.pieces, w >= 2400, |p| {
                    !scan.covers_piece(p.x, p.y)
                });
            }
            board.learned = self.recognizer.initial;
            board.inferred = self.recognizer.entries.len() - self.recognizer.initial;
            board.vision = self.recognizer.status();
            self.local.status(&mut board.vision);
            for p in &board.pieces {
                if let Some(id) = &p.name {
                    if !units.contains(id) {
                        units.push(id.clone());
                    }
                }
            }
            board.units = units;
        }
        let own_rail = rail.filter(|_| !replay && !scout && !self.cache.data.combat && pc);
        self.cache.data.streak = own_rail.and_then(|r| readouts::streak(&src, r));
        self.cache.data.augment_icons = if own_rail.is_some() && self.cache.data.round.is_some() {
            self.local.augment_icons(&src)
        } else {
            Vec::new()
        };
        self.cache.data.strip.gold = self.cache.data.economy.gold;
        self.cache.data.shop_complete =
            (matches!(mode, ScanMode::Game { .. }) && !replay && !scout && !self.cache.data.combat)
                .then(|| own_board && self.cache.data.strip.fully_read());
        self.cache.data.matched = true;
        let mut frame = self.cache.data.clone();
        tracking::guard_field_copies(&mut frame, &self.field_copies);
        Ok(frame)
    }
}
