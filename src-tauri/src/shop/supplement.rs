//! Windows OCR supplements only the unknown labels in the newest live strip.
//! No capture, application state, model, UI or network access on this thread.
use super::{parse, Pixels, Reader, Region, Strip};
use std::{
    sync::{mpsc, Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};
use windows::{
    core::h,
    Globalization::Language,
    Media::Ocr::OcrEngine,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

// Two normal probes, or several fast probes. A late answer must wait for the
// next full read rather than identify a slot in a later, potentially new shop.
const MAX_AGE: Duration = Duration::from_millis(450);
type Answers = [Option<String>; 5];
type Keys = [(String, String)];

pub(super) struct Row {
    pub(super) bytes: Vec<u8>,
    pub(super) width: usize,
    pub(super) bgra: bool,
    pub(super) area: Region,
    pub(super) scale: usize,
    pub(super) boost: bool,
    // Vertical bounds of the printed names within the raw cropped row.
    pub(super) retry: Option<(usize, usize)>,
}
impl Row {
    // Keep only the narrow name rows; the D3D texture is unmapped at the
    // end of the current probe. Do not retain portraits or the full board.
    pub(super) fn missing(b: &Pixels, strip: &Strip) -> Vec<Self> {
        let mut rows = Vec::with_capacity(2);
        if let Some(row) = Self::names(b, strip, true) {
            rows.push(row);
        }
        let fallback = strip
            .rail
            .map_or(Region(246, 844, 886, 998), |r| r.retry_region(true));
        for (area, scale, boost) in [
            (Region(235, 804, 899, 1000), 3750, true),
            (fallback, 4850, false),
        ] {
            if strip.rail.is_some() && boost {
                continue;
            }
            let (x, y, w, height) = area.bounds(b);
            let mut bytes = vec![0; b.width * height * 4];
            for v in 0..height {
                let from = (y + v) * b.stride + x * 4;
                let to = (v * b.width + x) * 4;
                bytes[to..to + w * 4].copy_from_slice(&b.data[from..from + w * 4]);
            }
            let retry = strip.rail.and_then(|rail| {
                let (a, z) = rail.name_band(true);
                let (_, top, _, h) = Region(0, a, 1000, z).bounds(b);
                (top >= y && top + h <= y + height).then(|| (top - y, h))
            });
            rows.push(Self {
                bytes,
                width: b.width,
                bgra: b.bgra,
                area: Region(area.0, 0, area.2, 1000),
                scale,
                boost,
                retry,
            });
        }
        rows
    }

    // Thin white strokes on gold and purple panels can merge after the
    // first luminance pass. Recover just the still-unknown names from the
    // green channel of the existing raw row, off the capture thread. Never
    // copy a neighbouring card or treat a missing label as an empty slot.
    fn contrast(&self, strip: &Strip) -> Option<Self> {
        let (top, h) = self.retry?;
        let rail = strip.rail?;
        let stride = self.width * 4;
        let mut bytes = vec![0; h * stride];
        let mut any = false;
        for (i, id) in strip.ids.iter().enumerate() {
            if id.is_some() || strip.empty[i] {
                continue;
            }
            let region = super::name_region(true, Some(rail), i, true);
            let x = self.width * region.0 as usize / 1000;
            let w = self.width * (region.2 - region.0) as usize / 1000;
            for v in 0..h {
                let start = v * stride + 4 * x;
                let offset = start + top * stride;
                for (src, dest) in self.bytes[offset..offset + 4 * w]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(bytes[start..start + 4 * w].as_chunks_mut::<4>().0)
                {
                    // Green is byte 1 in both BGRA and RGBA.
                    let value = src[1].saturating_sub(112).saturating_mul(2);
                    any |= value > 170;
                    dest[..3].fill(value);
                }
            }
        }
        any.then_some(Self {
            bytes,
            width: self.width,
            bgra: false,
            area: Region(280, 0, 870, 1000),
            scale: 4850,
            boost: false,
            retry: None,
        })
    }

    pub(super) fn read(
        &self,
        engine: &OcrEngine,
        keys: &Keys,
        strip: &mut Strip,
    ) -> anyhow::Result<()> {
        self.pass(engine, keys, strip)?;
        if !strip.fully_read() {
            if let Some(row) = self.contrast(strip) {
                row.pass(engine, keys, strip)?;
            }
        }
        Ok(())
    }
    pub(super) fn pass(
        &self,
        engine: &OcrEngine,
        keys: &Keys,
        strip: &mut Strip,
    ) -> anyhow::Result<Vec<super::Line>> {
        let image = Pixels {
            data: &self.bytes,
            width: self.width,
            height: self.bytes.len() / (4 * self.width),
            stride: self.width * 4,
            bgra: self.bgra,
        };
        let lines = Reader::ocr_text(engine, &image, self.area, self.scale, self.boost, false)?;
        parse(&lines, self.area, self.scale, strip.pc, keys, strip);
        Ok(lines)
    }
}

pub(super) struct Pending {
    pub(super) submitted: Instant,
    expires: Instant,
    answer: Arc<OnceLock<Answers>>,
    pub(super) masks: [Vec<u8>; 5],
}
impl Pending {
    pub(super) fn expired(&self) -> bool {
        Instant::now() >= self.expires
    }
    pub(super) fn result(&self) -> Option<&Answers> {
        self.answer.get()
    }
}

struct Job {
    rows: Vec<Row>,
    strip: Strip,
    keys: Arc<Keys>,
    expires: Instant,
    // Losing the reader, changing shop, game or viewport, or a conflicting
    // full read drops the sole strong reference. No future job shares its ID.
    answer: Weak<OnceLock<Answers>>,
}
impl Job {
    fn run(mut self, engine: &OcrEngine) {
        for row in self.rows {
            if self.answer.strong_count() == 0 || Instant::now() >= self.expires {
                return;
            }
            let _ = row.read(engine, &self.keys, &mut self.strip);
            if self.strip.fully_read() {
                break;
            }
        }
        if let Some(reply) = self.answer.upgrade() {
            let _ = reply.set(self.strip.ids);
        }
    }
}

struct Mailbox {
    next: Arc<Mutex<Option<Job>>>,
    wake: mpsc::SyncSender<()>,
}
impl Mailbox {
    fn start() -> Option<Self> {
        let next = Arc::new(Mutex::new(None::<Job>));
        let shared = next.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("buddy-shop-ocr".into())
            .spawn(move || {
                crate::low_priority();
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                if let Ok(engine) = Language::CreateLanguage(h!("zh-Hans-CN"))
                    .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
                {
                    while rx.recv().is_ok() {
                        let job = shared.lock().unwrap().take();
                        if let Some(job) = job {
                            job.run(&engine);
                        }
                    }
                }
                unsafe { RoUninitialize() };
            })
            .ok()?;
        Some(Self { next, wake })
    }
    fn replace(&self, job: Job) -> bool {
        *self.next.lock().unwrap() = Some(job);
        // A pending wake already covers the newly replaced job.
        !matches!(
            self.wake.try_send(()),
            Err(mpsc::TrySendError::Disconnected(_))
        )
    }
}

#[derive(Default)]
pub(crate) struct Supplements {
    worker: OnceLock<Option<Mailbox>>,
}
impl Supplements {
    #[cfg(any(test, feature = "smoke"))]
    pub(super) fn disabled() -> Self {
        Self {
            worker: OnceLock::from(None),
        }
    }
    pub(super) fn submit(
        &self,
        b: &Pixels,
        strip: &Strip,
        keys: &Keys,
        masks: [Vec<u8>; 5],
    ) -> Option<Pending> {
        let worker = self.worker.get_or_init(Mailbox::start).as_ref()?;
        let answer = Arc::new(OnceLock::new());
        let submitted = Instant::now();
        let expires = submitted + MAX_AGE;
        let job = Job {
            rows: Row::missing(b, strip),
            strip: strip.clone(),
            keys: Arc::from(keys),
            expires,
            answer: Arc::downgrade(&answer),
        };
        worker.replace(job).then_some(Pending {
            submitted,
            expires,
            answer,
            masks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Shop;
    use super::*;

    #[test]
    fn contrast_only_reads_ink_from_the_unresolved_slots() {
        let rail = super::super::Rail {
            top: 849,
            edge: 849,
            clipped: None,
            centers: [343, 449, 555, 661, 767],
        };
        let mut strip = Strip {
            pc: true,
            rail: Some(rail),
            ..Strip::default()
        };
        strip.ids[0] = Some("existing".into());
        strip.empty[1] = true;
        // Padded stride, bright lettering in the known and empty slots.
        // No fall-through OCR on the three covered slots.
        let stride = 4032;
        let mut data = vec![0u8; stride * 270];
        let (a, z) = rail.name_band(true);
        let y = 270 * (a as usize + z as usize) / 2000;
        let x = |i: usize| (rail.grid().0 + i * rail.grid().1 + 12) * 4;
        for i in 0..2 {
            data[y * stride + x(i) + 1] = 255;
        }
        let contrast = |bytes: &[u8], bgra| {
            let band = Pixels {
                data: bytes,
                width: 1000,
                height: 270,
                stride,
                bgra,
            };
            Row::missing(&band, &strip).pop().unwrap().contrast(&strip)
        };
        assert!(contrast(&data, false).is_none());
        data[y * stride + x(2) + 1] = 255;
        for bgra in [false, true] {
            let row = contrast(&data, bgra).unwrap();
            assert_eq!(row.bytes.iter().filter(|v| **v != 0).count(), 3);
            let offset = (y - 270 * a as usize / 1000) * row.width * 4 + x(2);
            assert_eq!(&row.bytes[offset..offset + 3], &[255; 3]);
        }
    }

    fn shop() -> Shop {
        let mut strip = Strip {
            gold: Some(54),
            ..Strip::default()
        };
        strip.ids[2] = Some("A".into());
        strip.empty[3] = true;
        Shop {
            strip,
            last: vec![192; 9],
            pending: Some(Pending {
                submitted: Instant::now(),
                answer: Arc::new(OnceLock::new()),
                expires: Instant::now() + Duration::from_secs(3),
                masks: std::array::from_fn(|i| vec![i as u8; 7]),
            }),
            ..Shop::default()
        }
    }

    fn queued(strip: &Shop) -> Job {
        let pending = strip.pending.as_ref().unwrap();
        Job {
            rows: vec![],
            keys: Arc::from([]),
            strip: strip.strip.clone(),
            expires: pending.expires,
            answer: Arc::downgrade(&pending.answer),
        }
    }

    fn unchanged(_: &Strip, slot: usize) -> Vec<u8> {
        vec![slot as u8; 7]
    }

    #[test]
    fn same_source_board_keeps_the_receipt_but_a_new_wallet_starts_a_bounded_retry() {
        let start = Instant::now();
        for change in 0..4 {
            let mut active = shop();
            active.attempts = 1;
            active.retry_after = Some(start + Duration::from_millis(200));
            active.round = Some("5-2".into());
            let job = queued(&active);
            let mut observed = active.strip.clone();
            let mut key = active.last.clone();
            let mut round = active.round.clone();
            match change {
                1 => observed.gold = Some(52),
                2 => round = Some("5-3".into()),
                3 => key[0] += 1,
                _ => {}
            }
            active.prime(key, observed, round);
            if change == 0 {
                job.answer
                    .upgrade()
                    .unwrap()
                    .set(["A", "B", "A", "D", "E"].map(|v| Some(v.into())))
                    .unwrap();
                assert!(active.complete(Some(54), unchanged).is_some());
                assert_eq!(active.strip.ids[1].as_deref(), Some("B"));
                assert!(active.strip.ids[3].is_none());
            } else {
                assert!(job.answer.upgrade().is_none());
                assert!(active.strip.ids[1].is_none());
                if change == 1 {
                    assert!(!active.reserve_read(start));
                    assert!(active.reserve_read(start + Duration::from_millis(200)));
                    assert!(!active.reserve_read(start + Duration::from_secs(2)));
                }
            }
        }
    }

    #[test]
    fn slow_reply_only_fills_unread_names_once() {
        let mut shop = shop();
        let reply = queued(&shop);
        let submitted = shop.pending.as_ref().unwrap().submitted;
        assert!(shop
            .complete(Some(54), |_, _| panic!("still pending"))
            .is_none());
        assert_eq!(shop.strip.names(), ["A"]);
        // The helper cannot replace an existing ID or populate a known hole.
        reply
            .answer
            .upgrade()
            .unwrap()
            .set(["B", "C", "other", "wrong", "A"].map(|v| Some(v.into())))
            .unwrap();
        assert_eq!(shop.complete(Some(54), unchanged), Some(submitted));
        assert_eq!(
            shop.strip.ids,
            [
                Some("B".into()),
                Some("C".into()),
                Some("A".into()),
                None,
                Some("A".into())
            ]
        );
        assert!(shop.strip.fully_read());
        assert_eq!(shop.known.len(), 1);
        assert!(shop
            .complete(Some(54), |_, _| panic!("already consumed"))
            .is_none());
        assert!(reply.answer.upgrade().is_none());
    }

    #[test]
    fn one_unsampled_stroke_cannot_receive_the_old_name_or_seed_a_glyph() {
        use super::super::{band_key, glyph, name_region};
        let (width, height) = (1280, 195);
        let stride = width * 4 + 8;
        let mut data = vec![0u8; stride * height];
        let mut subject = shop();
        subject.strip.pc = true;
        let area = |slot| name_region(true, None, slot, true);
        let (mut px, mut py) = (0, 0);
        for slot in [0, 1] {
            let x = width * area(slot).0 as usize / 1000 + 8;
            let y = height * area(slot).1 as usize / 1000 + 6;
            for row in y..y + 11 {
                for col in x..x + 12 + slot {
                    data[row * stride + col * 4..][..3].fill(235);
                }
            }
            if slot == 0 {
                px = x + 6;
                // The coarse key samples every other row.
                py = y + 3 + usize::from((y + 3) % 2 == (height * 805 / 1000) % 2);
            }
        }
        let frame = Pixels {
            data: &data,
            width,
            height,
            stride,
            bgra: false,
        };
        let pending = subject.pending.as_mut().unwrap();
        pending.masks = std::array::from_fn(|i| glyph(&frame, &subject.strip, i));
        let original = pending.masks[0].clone();
        assert!(!original.is_empty() && pending.masks[4].is_empty());
        let submitted = pending.submitted;
        let key = band_key(&frame);
        data[py * stride + px * 4..][..3].fill(0);
        let current = Pixels {
            data: &data,
            width,
            height,
            stride,
            bgra: false,
        };
        assert_eq!(key, band_key(&current));
        assert_ne!(original, glyph(&current, &subject.strip, 0));
        queued(&subject)
            .answer
            .upgrade()
            .unwrap()
            .set(["old", "fresh", "known", "empty", "invisible"].map(|v| Some(v.into())))
            .unwrap();
        assert_eq!(
            subject.complete(Some(54), |strip, slot| {
                assert!(slot < 2);
                glyph(&current, strip, slot)
            }),
            Some(submitted)
        );
        assert_eq!(
            subject.strip.ids,
            [None, Some("fresh".into()), Some("A".into()), None, None]
        );
        assert!(subject.pending.is_none() && subject.known.is_empty());
        assert!(subject
            .glyphs
            .iter()
            .all(|(mask, id)| mask != &original && id == "fresh"));
    }

    #[test]
    fn rejected_supplement_is_not_a_receipt_or_a_new_shop() {
        let mut subject = shop();
        subject.attempts = 1;
        let job = queued(&subject);
        job.answer
            .upgrade()
            .unwrap()
            .set([Some("old".into()), None, None, None, None])
            .unwrap();
        assert!(subject
            .complete(Some(54), |_, slot| {
                assert_eq!(slot, 0);
                vec![14; 7]
            })
            .is_none());
        assert_eq!(subject.strip.names(), ["A"]);
        assert_eq!(subject.attempts, 1);
        assert!(job.answer.upgrade().is_none());
        assert!(subject.known.is_empty() && subject.glyphs.is_empty());
    }

    #[test]
    fn expired_or_different_shops_cannot_consume_a_late_result() {
        for reason in 0..4 {
            let mut first = shop();
            let reply = queued(&first);
            let second = shop();
            if reason == 0 {
                first.pending = None; // superseded by a new strip
            } else if reason == 1 {
                first = Shop::default(); // focus, replay or layout invalidation
            } else {
                reply
                    .answer
                    .upgrade()
                    .unwrap()
                    .set(std::array::from_fn(|_| Some("unexpected".into())))
                    .unwrap();
                if reason == 2 {
                    first.pending.as_mut().unwrap().expires = Instant::now();
                }
                let gold = if reason == 3 { 56 } else { 54 };
                assert!(first
                    .complete(Some(gold), |_, _| panic!("stale reply"))
                    .is_none());
            }
            assert!(reply.answer.upgrade().is_none());
            assert!(first.strip.names().iter().all(|v| v == "A"));
            assert!(second.pending.unwrap().result().is_none());
            assert!(first.known.is_empty() && first.glyphs.is_empty());
        }
    }

    #[test]
    fn overlapping_submissions_only_keep_the_newest_strip() {
        let (wake, rx) = mpsc::sync_channel(1);
        let mailbox = Mailbox {
            next: Arc::default(),
            wake,
        };
        let first = shop();
        let last = shop();
        let old = queued(&first);
        let observer = old.answer.clone();
        let mut new = queued(&last);
        new.strip.gold = Some(52);
        assert!(mailbox.replace(old));
        drop(first);
        assert!(mailbox.replace(new));
        assert!(observer.upgrade().is_none());
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
        let job = mailbox.next.lock().unwrap().take().unwrap();
        assert_eq!(job.strip.gold, Some(52));
        assert!(job
            .answer
            .ptr_eq(&Arc::downgrade(&last.pending.unwrap().answer)));
    }
}
