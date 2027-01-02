//! Local five-slot reader. Preserve holes and duplicates here, deduplicate only
//! when converting to the roster ranker's shop list.
use super::{normalize, readouts, Line, Pixels, Reader, Region};
#[cfg(any(test, feature = "smoke"))]
use anyhow::Result;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[cfg(test)]
#[path = "shop/benchmark.rs"]
mod benchmark;
#[path = "shop/forms.rs"]
mod forms;
#[path = "shop/panel.rs"]
pub(super) mod panel;
#[path = "shop/rail.rs"]
pub(crate) mod rail;
use rail::Rail;
#[cfg(test)]
#[path = "shop/replay.rs"]
mod replay;
#[path = "shop/supplement.rs"]
mod supplement;
pub(crate) use supplement::Supplements;
use supplement::{Pending, Row};

pub(crate) struct Probe {
    pub strip: Strip,
    // A completed supplement is not a refresh. Retain only its submission
    // timestamp, never the crop or recognition job, for the local receipt.
    pub supplement: Option<Instant>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Strip {
    pub ids: [Option<String>; 5],
    pub pc: bool,
    pub gold: Option<u16>,
    #[serde(skip)]
    pub(crate) rail: Option<Rail>,
    #[serde(skip)]
    pub(crate) forms: Option<forms::Evidence>,
    // Unknown lettering is never proof of a purchase or even of an empty slot.
    #[serde(skip)]
    pub(crate) empty: [bool; 5],
}
impl Strip {
    pub(crate) fn verify_empty(&mut self, b: &Pixels, band: bool) {
        self.empty = std::array::from_fn(|i| {
            self.ids[i].is_none() && self.rail.is_some_and(|r| r.vacant(b, i, band))
        });
    }

    pub(crate) fn fully_read(&self) -> bool {
        self.ids
            .iter()
            .zip(self.empty)
            .all(|(id, empty)| id.is_some() ^ empty)
    }

    pub fn names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for id in self.ids.iter().flatten() {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
    }
}
fn grid(pc: bool) -> (usize, usize) {
    if pc {
        (290, 106)
    } else {
        (255, 122)
    }
}
pub fn center(pc: bool, i: usize) -> usize {
    let (start, pitch) = grid(pc);
    start + pitch * i + pitch / 2
}
#[derive(Default)]
pub struct Shop {
    size: (usize, usize, bool),
    last: Vec<u8>,
    strip: Strip,
    // Reuse known lettering after rolling back into a previous shop.
    known: VecDeque<(Vec<u8>, [Option<String>; 5])>,
    glyphs: VecDeque<(Vec<u8>, String)>,
    pending: Option<Pending>,
    attempts: u8,
    retry_after: Option<Instant>,
    round: Option<String>,
}
impl Shop {
    fn new_observation(&mut self) {
        self.pending = None;
        self.attempts = 0;
        self.retry_after = None;
    }

    fn reserve_read(&mut self, now: Instant) -> bool {
        if self.pending.is_some() || self.attempts >= 2 || self.retry_after.is_some_and(|t| t > now)
        {
            return false;
        }
        self.attempts += 1;
        self.retry_after = Some(now + Duration::from_millis(200));
        true
    }

    // A full read must not cancel an in-flight supplement for the very same
    // partial row. Never transfer its receipt to another round or wallet.
    fn prime(&mut self, key: Vec<u8>, mut strip: Strip, round: Option<String>) {
        if self.round != round
            || self.strip.empty != strip.empty
            || self.strip.forms != strip.forms
            || !similar(&key, &self.last)
        {
            self.new_observation();
        } else if round.is_none() || strip.gold != self.strip.gold || self.last != key {
            self.pending = None;
        } else if strip.ids != self.strip.ids {
            // Keep a completed supplemental label only for the exact same
            // crop, empty mask, wallet, and round. A contradictory ID wins
            // no such privilege, even in a different slot.
            if strip
                .ids
                .iter()
                .zip(&self.strip.ids)
                .all(|(a, b)| a.is_none() || b.is_none() || a == b)
            {
                for (id, cached) in strip.ids.iter_mut().zip(&self.strip.ids) {
                    if id.is_none() {
                        id.clone_from(cached);
                    }
                }
            }
            self.pending = None;
        }
        self.round = round;
        self.last = key;
        self.strip = strip;
    }

    fn complete(
        &mut self,
        gold: Option<u16>,
        current_mask: impl Fn(&Strip, usize) -> Vec<u8>,
    ) -> Option<Instant> {
        let pending = self.pending.as_ref()?;
        if pending.expired() || self.strip.gold != gold {
            self.pending = None;
            return None;
        }
        let ids = pending.result()?;
        let mut strip = self.strip.clone();
        for (i, id) in ids.iter().enumerate() {
            // The coarse scanline key tolerates a few pixels of shimmer.
            // Accept a late label only if the full ink mask of that slot
            // still matches its submission. No mask is not evidence. Do
            // this only once, when a usable answer actually arrives.
            if id.is_some()
                && strip.ids[i].is_none()
                && !strip.empty[i]
                && !strip.guarded(i)
                && !pending.masks[i].is_empty()
                && current_mask(&strip, i) == pending.masks[i]
            {
                strip.ids[i].clone_from(id);
            }
        }
        let changed = self.strip.ids != strip.ids;
        let pending = self.pending.take().unwrap();
        if changed {
            self.remember(&pending.masks, &strip);
            self.strip = strip;
            self.remember_complete();
        }
        changed.then_some(pending.submitted)
    }

    fn remember(&mut self, masks: &[Vec<u8>; 5], strip: &Strip) {
        for (slot, (mask, id)) in masks.iter().zip(&strip.ids).enumerate() {
            if strip.guarded(slot) {
                continue;
            }
            if let Some(id) = id {
                if mask.is_empty() || self.glyphs.iter().any(|(a, _)| a == mask) {
                    continue;
                }
                if self.glyphs.len() >= 128 {
                    self.glyphs.pop_front();
                }
                self.glyphs.push_back((mask.clone(), id.clone()));
            }
        }
    }

    fn remember_complete(&mut self) {
        if !self.strip.fully_read()
            || self.strip.forms.is_some()
            || !self.strip.ids.iter().any(Option::is_some)
            || self.known.iter().any(|(key, _)| similar(key, &self.last))
        {
            return;
        }
        if self.known.len() >= 12 {
            self.known.pop_front();
        }
        self.known
            .push_back((self.last.clone(), self.strip.ids.clone()));
    }
}
fn similar(a: &[u8], b: &[u8]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter()
            .zip(b)
            .filter(|(a, b)| a.abs_diff(**b) > 32)
            .take(5)
            .count()
            < 5
}
fn title_slot(
    line: &Line,
    area: Region,
    scale: usize,
    pc: bool,
    rail: Option<Rail>,
) -> Option<usize> {
    let (start, pitch) = rail.map_or_else(|| grid(pc), Rail::grid);
    let x = area.0 as usize + (line.x * 1000. / scale as f32).round() as usize;
    if x + 16 < start || x >= start + 5 * pitch {
        return None;
    }
    let i = (x + 16 - start) / pitch;
    (i < 5 && x <= start + i * pitch + pitch / 2).then_some(i)
}

pub(super) fn parse(
    lines: &[Line],
    area: Region,
    scale: usize,
    pc: bool,
    keys: &[(String, String)],
    out: &mut Strip,
) {
    for l in lines {
        let Some(i) = title_slot(l, area, scale, pc, out.rail) else {
            continue;
        };
        let text = super::card_label(&normalize(&l.s));
        let Some((_, id)) = keys.iter().find(|(k, _)| &text == k) else {
            continue;
        };
        if !out.empty[i] && !out.guarded(i) {
            out.ids[i].get_or_insert_with(|| id.clone());
        }
    }
}
// White names sit on colored panels. The gold gradient and sparkles can
// otherwise join the strokes, particularly on consecutive five-cost cards.
pub(super) fn name_light(b: &Pixels, x: usize, y: usize) -> u8 {
    let [r, g, z] = readouts::rgb(b, x, y);
    let l = ((3 * r as u16 + 4 * g as u16 + z as u16) / 8) as u8;
    if r > 155 && r.saturating_sub(z) > 45 {
        l.min(z.saturating_add(42))
    } else {
        l
    }
}

pub(super) fn name_region(pc: bool, rail: Option<Rail>, i: usize, band: bool) -> Region {
    let (start, pitch) = rail.map_or_else(|| grid(pc), Rail::grid);
    let left = start + i * pitch;
    if let Some(r) = rail {
        let (a, z) = r.name_band(band);
        return Region((left + 3) as u16, a, (left + pitch * 73 / 100) as u16, z);
    }
    Region(
        left as u16,
        if band { 839 } else { 957 },
        (left + pitch * 4 / 5) as u16,
        if band { 997 } else { 999 },
    )
}
// Cache only exact cropped name masks, never guess from price or portrait.
fn glyph(b: &Pixels, strip: &Strip, i: usize) -> Vec<u8> {
    let (x, y, w, h) = name_region(strip.pc, strip.rail, i, true).bounds(b);
    let (mut left, mut top, mut right, mut bottom, mut count) = (w, h, 0, 0, 0);
    for v in 0..h {
        for u in 0..w {
            if name_light(b, x + u, y + v) < 175 {
                continue;
            }
            left = left.min(u);
            right = right.max(u);
            top = top.min(v);
            bottom = bottom.max(v);
            count += 1;
        }
    }
    if count < 32 || right - left < 8 || bottom - top < 8 {
        return vec![];
    }
    let mut mask = Vec::with_capacity(4 + count / 2);
    mask.extend_from_slice(&((right - left) as u16).to_le_bytes());
    mask.extend_from_slice(&((bottom - top) as u16).to_le_bytes());
    let mut bit = 0;
    for v in top..=bottom {
        for u in left..=right {
            if bit == 0 {
                mask.push(0);
            }
            if name_light(b, x + u, y + v) >= 175 {
                *mask.last_mut().unwrap() |= 1 << bit;
            }
            bit = (bit + 1) % 8;
        }
    }
    mask
}
fn band_key(b: &Pixels) -> Vec<u8> {
    let (x, y, w, h) = Region(235, 805, 899, 997).bounds(b);
    let mut key = Vec::with_capacity(w * h / 6);
    for v in (y..y + h).step_by(2) {
        for u in (x..x + w).step_by(3) {
            let g = b.gray(u, v);
            key.push(if g < 124 { 0 } else { g });
        }
    }
    key
}

fn lower_band<'a>(b: &Pixels<'a>) -> Pixels<'a> {
    let top = b.height * 730 / 1000;
    Pixels {
        data: &b.data[top * b.stride..],
        height: b.height - top,
        ..*b
    }
}

// Snapshot the actual full capture, including when a cached OCR result was
// used. A matching five-name list alone does not establish a shared source.
pub(crate) struct Stamp(Vec<u8>, Option<forms::Evidence>);
impl Stamp {
    pub(crate) fn capture(b: &Pixels, strip: &Strip) -> Self {
        Self(band_key(&lower_band(b)), strip.forms)
    }
    pub(crate) fn matches(&self, b: &Pixels) -> bool {
        !self.0.is_empty() && self.0 == band_key(b) && !self.1.is_some_and(|proof| proof.changed(b))
    }
}
impl Reader {
    pub(crate) fn discard_transactions(&mut self) {
        self.previous = Default::default();
        self.tracks = Default::default();
    }

    pub(crate) fn reject_conflict(&mut self, strip: &Strip) {
        self.discard_transactions();
        self.fast.pending = None;
        self.fast.strip = strip.clone();
        self.fast.attempts = 2;
    }

    // A confirmed full read is also a valid baseline for the next quick probe.
    // Preserve exact positions, including repeated names separated by empty slots.
    pub(super) fn prime_shop(&mut self, b: &Pixels, strip: &Strip) {
        if strip.rail.is_none() {
            return;
        }
        let band = lower_band(b);
        let size = (band.width, band.height, strip.pc);
        if self.fast.size != size || self.fast.strip.rail != strip.rail {
            self.fast = Shop {
                size,
                ..Default::default()
            };
        }
        let mut current = strip.clone();
        current.gold = self.cache.data.economy.gold;
        self.fast
            .prime(band_key(&band), current, self.cache.data.round.clone());
    }
}
impl Row {
    // Fit all five names into one Windows OCR pass, stripping out coins,
    // portrait edges and the rest of the UI before resampling.
    fn names(b: &Pixels, strip: &Strip, band: bool) -> Option<Self> {
        if strip.fully_read() {
            return None;
        }
        let rail = strip.rail?;
        let (a, z) = rail.name_band(band);
        let (_, y, _, h) = Region(0, a, 1000, z).bounds(b);
        let stride = b.width * 4;
        let mut row = vec![0u8; stride * h];
        let mut any = false;
        let mut small_gold = false;
        for (i, id) in strip.ids.iter().enumerate() {
            if id.is_some() || strip.empty[i] {
                continue;
            }
            let (x, _, w, _) = name_region(true, Some(rail), i, band).bounds(b);
            let [red, green, blue] = readouts::rgb(b, x + w - 1, y + h / 2);
            let gold = b.width < 1920 && red > 128 && green > 75 && red.saturating_sub(blue) > 95;
            small_gold |= gold;
            for v in 0..h {
                for u in x..x + w {
                    let start = v * stride + u * 4;
                    let val = if gold {
                        readouts::rgb(b, u, y + v)[1]
                            .saturating_sub(155)
                            .saturating_mul(4)
                    } else {
                        name_light(b, u, y + v)
                            .saturating_sub(112)
                            .saturating_mul(2)
                    };
                    row[start..start + 3].fill(val);
                    any |= val > 170;
                }
            }
        }
        any.then_some(Row {
            bytes: row,
            width: b.width,
            bgra: false,
            area: Region(280, 0, 870, 1000),
            scale: if small_gold { 5000 } else { 4000 },
            boost: false,
            retry: None,
        })
    }
}
impl Reader {
    pub(crate) fn suspend_for_replay(&mut self) {
        self.reset_fast_cache();
        self.archive.reset();
        self.cache = Default::default();
        self.cache.data.replay = true;
        self.previous = Default::default();
        self.tracks = Default::default();
        self.recognizer.clear_transient();
    }

    pub(crate) fn cancel_supplement(&mut self) {
        self.fast.new_observation();
        self.fast.round = None;
    }

    pub(crate) fn finish_board(&mut self, round: Option<&str>, safe: bool) {
        if !safe || round.is_none() || self.fast.round.as_deref() != round {
            self.fast.new_observation();
        }
        self.fast.round = round.map(str::to_owned);
    }

    // Only the capture thread owns the cache. A reply is read here, under a
    // fresh, matching strip, never posted from a Windows OCR callback.
    pub(crate) fn quick_probe(&mut self, b: &Pixels, pc: bool, queue: &Supplements) -> Probe {
        if self.cache.obscured_shop {
            self.fast = Shop::default();
            return Probe {
                strip: Strip {
                    pc,
                    ..Default::default()
                },
                supplement: None,
            };
        }
        let size = (b.width, b.height, pc);
        let rail = self.cache.data.strip.rail.filter(|_| {
            pc && self.cache.data.width == b.width
                && self.cache.data.height - self.cache.data.height * 730 / 1000 == b.height
        });
        if size != self.fast.size || rail != self.fast.strip.rail {
            self.fast = Shop {
                size,
                ..Default::default()
            };
        }
        let key = band_key(b);
        let gold = readouts::strip_gold(b, pc, rail);
        let mut strip = Strip {
            pc,
            gold,
            rail,
            ..Default::default()
        };
        strip.verify_empty(b, true);
        let same = similar(&key, &self.fast.last)
            && strip.empty == self.fast.strip.empty
            && !self.fast.strip.forms.is_some_and(|proof| proof.changed(b));
        if same {
            let supplement = self
                .fast
                .complete(gold, |strip, slot| glyph(b, strip, slot));
            self.fast.strip.gold = gold;
            // A full OCR miss, an expired receipt or a wallet animation can
            // leave a static shop partially read. Retry at most once, on a
            // later matching capture. Never poll or wait for OCR here.
            if !self.fast.strip.fully_read()
                && key.iter().filter(|&&v| v > 160).take(9).count() >= 9
                && self.fast.reserve_read(Instant::now())
            {
                let masks = std::array::from_fn(|i| glyph(b, &self.fast.strip, i));
                self.fast.pending = queue.submit(b, &self.fast.strip, &self.hero_keys, masks);
            }
            return Probe {
                strip: self.fast.strip.clone(),
                supplement,
            };
        }
        self.fast.new_observation();
        if let Some((_, ids)) = self
            .fast
            .known
            .iter()
            .rev()
            .find(|(old, _)| similar(&key, old))
        {
            strip.ids = ids.clone();
        }
        if key.iter().filter(|&&v| v > 160).take(9).count() >= 9 {
            let masks: [Vec<u8>; 5] = std::array::from_fn(|i| glyph(b, &strip, i));
            for (i, mask) in masks.iter().enumerate() {
                if let Some((_, id)) = self.fast.glyphs.iter().find(|(a, _)| a == mask) {
                    strip.ids[i] = Some(id.clone());
                }
            }
            self.local.fill_shop(b, &mut strip, &self.hero_keys, true);
            for (i, empty) in strip.empty.iter().enumerate() {
                if *empty {
                    strip.ids[i] = None;
                }
            }
            self.fast.remember(&masks, &strip);
            if !strip.fully_read() && self.fast.reserve_read(Instant::now()) {
                self.fast.pending = queue.submit(b, &strip, &self.hero_keys, masks);
            }
        }
        self.fast.last = key;
        self.fast.strip = strip.clone();
        self.fast.remember_complete();
        Probe {
            strip,
            supplement: None,
        }
    }

    // The sample-only helper waits for all labels in a single frozen image.
    // Live reads always use quick_probe, and never wait for the supplement.
    #[cfg(any(test, feature = "smoke"))]
    pub fn probe(&mut self, b: &Pixels, pc: bool) -> Result<Strip> {
        let mut strip = self.quick_probe(b, pc, &Supplements::disabled()).strip;
        if !strip.fully_read() && self.fast.last.iter().filter(|&&v| v > 160).take(9).count() >= 9 {
            for row in Row::missing(b, &strip) {
                self.calls += 1;
                row.read(&self.engine, &self.hero_keys, &mut strip)?;
                if strip.fully_read() {
                    break;
                }
            }
            self.fast.strip = strip.clone();
            self.fast.remember_complete();
        }
        Ok(strip)
    }

    #[cfg(test)]
    pub fn shop_frame(&mut self, b: &Pixels, pc: bool) -> Result<Strip> {
        let top = b.height * 730 / 1000;
        let band = Pixels {
            data: &b.data[top * b.stride..],
            height: b.height - top,
            ..*b
        };
        self.probe(&band, pc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_static_shop_retries_once_without_rearming_on_full_reads() {
        let start = Instant::now();
        let mut shop = Shop::default();
        let mut partial = Strip {
            gold: Some(58),
            ..Default::default()
        };
        partial.ids[1] = Some("A".into());
        let key = vec![190; 45];
        let round = Some("5-2".to_owned());
        shop.prime(key.clone(), partial.clone(), round.clone());
        assert!(shop.reserve_read(start));
        partial.gold = Some(56);
        shop.prime(key.clone(), partial.clone(), round.clone());
        assert!(!shop.reserve_read(start + Duration::from_millis(199)));
        assert!(shop.reserve_read(start + Duration::from_millis(200)));
        for second in 1..=5 {
            shop.prime(key.clone(), partial.clone(), round.clone());
            assert!(!shop.reserve_read(start + Duration::from_secs(second)));
        }
        // A newly observed name band, or the next round, has its own budget.
        shop.prime(vec![0; 45], partial.clone(), round);
        assert!(shop.reserve_read(start + Duration::from_secs(6)));
        shop.prime(vec![0; 45], partial, Some("5-3".into()));
        assert!(shop.reserve_read(start + Duration::from_secs(6)));
    }

    #[test]
    fn supplemental_names_require_identical_full_read_evidence() {
        let mut complete = Strip {
            gold: Some(58),
            ..Default::default()
        };
        complete.ids[1] = Some("A".into());
        complete.ids[3] = Some("B".into());
        let key = vec![190; 45];
        for change in 0..6 {
            let mut shop = Shop::default();
            let mut round = Some("5-2".to_owned());
            shop.prime(key.clone(), complete.clone(), round.clone());
            let mut partial = complete.clone();
            partial.ids[3] = None;
            let mut fresh = key.clone();
            match change {
                1 => fresh[3] += 1,
                2 => partial.gold = None,
                3 => partial.empty[3] = true,
                4 => partial.ids[1] = Some("C".into()),
                5 => round = Some("5-3".into()),
                _ => {}
            }
            shop.prime(fresh, partial, round);
            assert_eq!(shop.strip.ids[3].is_some(), change == 0);
        }
    }

    #[test]
    fn known_holes_and_unknown_names_are_distinct() {
        let mut strip = Strip {
            ids: [
                Some("k".into()),
                None,
                Some("k".into()),
                None,
                Some("y".into()),
            ],
            empty: [false, true, false, false, false],
            ..Default::default()
        };
        assert!(!strip.fully_read());
        let keys = vec![("凯尔".to_owned(), "k".to_owned())];
        let lines = [(405, "凯尔"), (620, "凯尔")].map(|(x, s)| Line {
            s: s.into(),
            x: x as f32,
            y: 0.,
            h: 14.,
        });
        parse(
            &lines,
            Region(0, 0, 1000, 1000),
            1000,
            true,
            &keys,
            &mut strip,
        );
        assert!(strip.ids[1].is_none());
        assert_eq!(strip.ids[3].as_deref(), Some("k"));
        assert!(strip.fully_read());
        strip.empty[3] = true;
        assert!(!strip.fully_read());
    }

    #[test]
    #[ignore = "requires private PC and replay shop fixtures, S19 library and Windows OCR"]
    fn native_slots_and_async_names() -> Result<()> {
        use std::{
            path::Path,
            time::{Duration, Instant},
        };
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let dir = Path::new("../.work/sync-test");
        let db = crate::data::load(dir).unwrap();
        let mut reader = Reader::new(&db, &dir.join("img"))?;
        let queue = Supplements::default();
        for (src, hole) in [
            ("pc-reference", Some(3)),
            ("pc-reference-1", Some(0)),
            ("pc-reference-2", None),
            ("pc-reference-3", None),
            ("pc_replay/s22-before", None),
            ("pc_replay/s22-after", Some(2)),
        ] {
            let img = image::open(format!("../.work/{src}.png"))?.to_rgba8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let full = Pixels {
                data: img.as_raw(),
                width: w,
                height: h,
                stride: w * 4,
                bgra: false,
            };
            let band = crate::viewport::Viewport::from((w, h)).shop_pixels(&full);
            let mut strip = Strip {
                pc: true,
                rail: rail::locate(&full),
                ..Default::default()
            };
            assert!(strip.rail.is_some());
            let expected: [bool; 5] = std::array::from_fn(|i| Some(i) == hole);
            strip.verify_empty(&full, false);
            assert_eq!(strip.empty, expected, "{src} full");
            strip.verify_empty(&band, true);
            assert_eq!(strip.empty, expected, "{src} strip");
            assert_eq!(
                readouts::replay_in_strip(&band, h),
                src.starts_with("pc_replay"),
                "{src}"
            );
            if src == "pc-reference-3" {
                // A real rescan can move on while the old labels are still
                // being read. Even a late completion cannot cross stores.
                reader.cache.data.strip = strip.clone();
                let first = reader.quick_probe(&band, true, &queue);
                assert!(first.supplement.is_none());
                let covered = vec![24u8; band.stride * band.height];
                let black = Pixels {
                    data: &covered,
                    ..band
                };
                let unknown = reader.quick_probe(&black, true, &queue);
                assert!(unknown.strip.names().is_empty() && !unknown.strip.fully_read());
                assert!(reader.fast.pending.is_none());
                // Round trips to a previous board must start a new job.
                let second = reader.quick_probe(&band, true, &queue);
                assert!(second.supplement.is_none());
                assert!(reader.fast.pending.is_some());
                // A newly clipped full frame invalidates even a perfect
                // match with the previous cached strip and its OCR job.
                reader.cache.obscured_shop = true;
                let skipped = reader.quick_probe(&band, true, &queue);
                assert!(skipped.supplement.is_none() && !skipped.strip.fully_read());
                assert!(skipped.strip.names().is_empty() && skipped.strip.gold.is_none());
                assert!(reader.fast.pending.is_none() && reader.fast.last.is_empty());
                reader.cache.obscured_shop = false;
                let visible = reader.quick_probe(&band, true, &queue);
                assert!(visible.supplement.is_none() && reader.fast.pending.is_some());
                reader.suspend_for_replay();
                assert!(reader.cache.data.replay);
                assert!(reader.fast.pending.is_none() && reader.fast.last.is_empty());
            }
            if src == "pc-reference-2" {
                // A cold reader cannot lazily load a model in the live fast path.
                // Seed one known glyph; the other four require real background OCR.
                reader.cache.data.width = w;
                reader.cache.data.height = h;
                reader.cache.data.strip = strip.clone();
                reader.fast.size = (w, band.height, true);
                reader.fast.strip.rail = strip.rail;
                let mask = glyph(&band, &strip, 2);
                assert!(!mask.is_empty());
                reader.fast.glyphs.push_back((mask, "3559".into()));
                let start = Instant::now();
                let first = reader.quick_probe(&band, true, &queue);
                let first_at = start.elapsed();
                assert_eq!(first.strip.ids[2].as_deref(), Some("3559"));
                assert_eq!(first.strip.ids.iter().flatten().count(), 1);
                assert_eq!(reader.calls, 0);
                assert!(reader.fast.pending.is_some());
                let later = loop {
                    std::thread::sleep(Duration::from_millis(10));
                    let next = reader.quick_probe(&band, true, &queue);
                    if next.supplement.is_some() || reader.fast.pending.is_none() {
                        break next;
                    }
                };
                assert!(
                    later.supplement.is_some(),
                    "no labels after {:?}",
                    start.elapsed()
                );
                let expected =
                    ["2554", "2560", "3559", "4553", "5566"].map(|s| Some(s.to_string()));
                assert_eq!(later.strip.ids, expected);
                assert_eq!(reader.calls, 0);
                println!(
                    "ready glyph {:?}, async names {:?}: {:?}",
                    first_at,
                    start.elapsed(),
                    later.strip.ids
                );
                reader.reset_fast_cache();
            }
        }
        Ok(())
    }

    #[test]
    fn preserve_holes_and_duplicates() {
        let keys = vec![
            ("凯尔".to_string(), "k".to_string()),
            ("蔚".into(), "v".into()),
        ];
        let lines =
            [(295, "凯尔"), (507, "凯尔4"), (717, "蔚"), (398, "其他")].map(|(x, s)| Line {
                s: s.to_string(),
                x: x as f32,
                y: 0.,
                h: 21.,
            });
        let mut out = Strip::default();
        parse(
            &lines,
            Region(0, 0, 1000, 1000),
            1000,
            true,
            &keys,
            &mut out,
        );
        assert_eq!(
            out.ids,
            [
                Some("k".into()),
                None,
                Some("k".into()),
                None,
                Some("v".into())
            ]
        );
        assert_eq!(out.names(), ["k", "v"]);
        assert_eq!(center(true, 4), 767);
        assert_eq!(center(false, 0), 316);
    }
}
