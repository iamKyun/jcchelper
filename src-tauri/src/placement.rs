//! End-of-game evidence. Keep only a bit mask, never raw OCR or player names.
use super::{Frame, Line, Pixels, Region};
use anyhow::Result;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;

const LABELS: [&str; 6] = [
    "本局排名",
    "最终排名",
    "本局名次",
    "最终名次",
    "对局排名",
    "对局名次",
];
const HEADINGS: [&str; 5] = ["对局结算", "本局结算", "结算详情", "对局结果", "再来一局"];

#[derive(Clone, Copy, Default)]
pub(super) struct Evidence {
    heading: bool,
    blocked: bool,
    ranks: u16,
}

fn digit(s: &str) -> Option<u8> {
    match s {
        "1" | "１" | "一" => Some(1),
        "2" | "２" | "二" => Some(2),
        "3" | "３" | "三" => Some(3),
        "4" | "４" | "四" => Some(4),
        "5" | "５" | "五" => Some(5),
        "6" | "６" | "六" => Some(6),
        "7" | "７" | "七" => Some(7),
        "8" | "８" | "八" => Some(8),
        _ => None,
    }
}

fn nearby(a: &Line, b: &Line) -> bool {
    // Coordinates and heights are relative to the same scaled OCR crop.
    let h = a.h.max(b.h);
    h > 0. && (a.x - b.x).abs() <= 5. * h && (a.y - b.y).abs() <= 2.5 * h
}

fn token(s: &str) -> &str {
    s.trim_matches([' ', '：', ':', '!', '！', '。'])
}

impl Evidence {
    fn line(&mut self, s: &str) -> bool {
        let label = LABELS.iter().find_map(|k| s.strip_prefix(k));
        let heading = HEADINGS.iter().find_map(|k| s.strip_prefix(k));
        let tail = token(label.or(heading).unwrap_or(s));
        let numbered = tail
            .strip_prefix('第')
            .and_then(|x| x.strip_suffix('名'))
            .and_then(digit);
        let direct = label.and_then(|_| digit(tail.strip_suffix('名').unwrap_or(tail)));
        // The Windows recognizer can read both 名 glyphs in the same title as 徭.
        // Only accept the full, anchored form, never arbitrary repeated suffixes.
        let noisy = ["本局排徭第", "最终排徭第"]
            .iter()
            .find_map(|k| s.strip_prefix(k)?.strip_suffix('徭').and_then(digit));
        let rank = numbered.or(direct).or(noisy);
        self.heading |= noisy.is_some()
            || ((label.is_some() || heading.is_some()) && (tail.is_empty() || rank.is_some()));
        if let Some(n) = rank {
            self.ranks |= 1 << n;
        }
        // Only incomplete fragments can be joined to the immediately adjacent line.
        (tail.is_empty() && label.is_some())
            || tail == "第"
            || tail.strip_prefix('第').and_then(digit).is_some()
    }

    pub fn read(lines: &[Line]) -> Self {
        let mut out = Self::default();
        for (i, row) in lines.iter().enumerate() {
            let s = token(&row.s);
            out.blocked |= [
                "阵容推荐",
                "阵容攻略",
                "战绩详情",
                "历史战绩",
                "对局回放",
                "回放中",
                "观战中",
            ]
            .iter()
            .any(|key| s.contains(key));
            if !out.line(s) {
                continue;
            }
            let mut joined = s.to_owned();
            let mut prev = row;
            for next in lines[i + 1..].iter().take(3) {
                if !nearby(prev, next) || next.s.len() > 9 {
                    break;
                }
                joined.push_str(token(&next.s));
                if !out.line(&joined) {
                    break;
                }
                prev = next;
            }
        }
        out
    }
    pub fn block(&mut self) {
        self.blocked = true;
    }
    // The end-of-game splash sometimes has a large rank but no title.
    // Require the actual end controls in a separate crop, never a victory caption.
    pub fn controls(lines: &[Line]) -> Self {
        let button = |s: &str| lines.iter().any(|line| token(&line.s) == s);
        let mut result = Self::read(lines);
        result.heading =
            button("再来一局") || button("分享下一步") || (button("分享") && button("下一步"));
        result
    }
    pub fn merge(self, other: Self) -> Self {
        Self {
            heading: self.heading || other.heading,
            blocked: self.blocked || other.blocked,
            ranks: self.ranks | other.ranks,
        }
    }
    pub fn result(self) -> bool {
        self.heading && !self.blocked
    }
    pub fn needs_rank(self) -> bool {
        self.result() && self.ranks == 0
    }
    pub fn retry_heading(self, lines: &[Line]) -> bool {
        !self.heading
            && !self.blocked
            && lines.iter().any(|line| {
                ["本局排", "最终排", "对局排"].iter().any(|label| {
                    line.s
                        .strip_prefix(label)
                        .is_some_and(|tail| matches!(tail, "" | "徭" | "各"))
                })
            })
    }
    pub fn place(self) -> Option<u8> {
        (!self.blocked && self.ranks.count_ones() == 1).then(|| self.ranks.trailing_zeros() as u8)
    }
}

#[derive(Default)]
pub(super) struct Settlement {
    pub detail: Evidence,
    observed: u16,
    id: Option<u64>,
}

impl Settlement {
    pub fn resolve(&mut self, primary: Evidence) -> Option<u8> {
        let current = primary.merge(self.detail);
        self.observed |= current.ranks;
        // A later frame may fill a missing result, never resolve a conflicting scoreboard.
        current.place().filter(|_| self.observed.count_ones() == 1)
    }
    pub fn id(&mut self) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        *self
            .id
            .get_or_insert_with(|| NEXT.fetch_add(1, Ordering::Relaxed))
    }

    // A conflicting scoreboard also has no place. It cannot be filled later.
    pub fn pending_id(&self) -> Option<u64> {
        self.id.filter(|_| self.observed == 0)
    }
}

// An older layout labels the final placement in the middle of the screen
// and offers one explicit exit button. Neither region is evidence by itself.
const AWARD: Region = Region(315, 270, 685, 490);
const EXIT: Region = Region(357, 814, 643, 944);
pub(super) const DIALOG_SCALE: usize = 2000;

fn award(lines: &[Line]) -> Option<Evidence> {
    let mut evidence = Evidence::read(lines);
    if evidence.blocked || evidence.ranks.count_ones() > 1 {
        return None;
    }
    let mut titled = false;
    for (i, row) in lines.iter().enumerate() {
        let Some(tail) = token(&row.s).strip_prefix("您获得了") else {
            continue;
        };
        let mut rank = token(tail).to_owned();
        let mut prev = row;
        for next in lines[i + 1..].iter().take(3) {
            if rank.ends_with('名') || !nearby(prev, next) || next.y < prev.y - prev.h * 0.5 {
                break;
            }
            rank.push_str(token(&next.s));
            prev = next;
        }
        let n = rank
            .strip_prefix('第')
            .and_then(|s| s.strip_suffix('名'))
            .and_then(digit)?;
        titled = true;
        evidence.ranks |= 1 << n;
    }
    // Require a title-rank pair even when another line already had a rank.
    (titled && evidence.place().is_some()).then_some(evidence)
}

fn exit_result(mut award: Evidence, controls: &[Line]) -> Option<Evidence> {
    if !controls.iter().any(|row| token(&row.s) == "现在退出") {
        return None;
    }
    award = award.merge(Evidence::read(controls));
    award.heading = true;
    (award.result() && award.place().is_some()).then_some(award)
}

// Only armed by a recent, live own board. No polling in lobbies, menus or previews.
pub(super) struct Dialog {
    started: Instant,
    checked: Option<Instant>,
    remaining: u8,
    key: Vec<u8>,
    last: Option<Evidence>,
}

impl Dialog {
    pub fn clear_of_board(frame: &Frame, cues: Evidence) -> bool {
        !cues.blocked
            && !frame.replay
            && !frame.scout
            && frame.round.is_none()
            && frame.economy.gold.is_none()
            && frame.shop.is_empty()
            && frame.strip.ids.iter().all(Option::is_none)
            && frame.traits.is_empty()
            && frame.pieces.is_empty()
    }

    pub fn new(now: Instant) -> Self {
        Self {
            started: now,
            checked: None,
            remaining: 4,
            key: Vec::new(),
            last: None,
        }
    }

    // Cheap contrast checks precede OCR. A blank transition, the plain board,
    // and ordinary menus should not consume one of the four attempts.
    fn text_on_panel(src: &Pixels, region: Region, minimum: usize) -> bool {
        let (x, y, w, h) = region.bounds(src);
        let (mut dark, mut light, mut edges) = (0, 0, 0);
        for i in 0..48 {
            let px = x + w * i / 48;
            let mut last = src.gray(px, y);
            for j in 0..18 {
                let here = src.gray(px, y + h * j / 18);
                dark += usize::from(here <= 105);
                light += usize::from(here >= 155);
                edges += usize::from(last.abs_diff(here) > 60);
                last = here;
            }
        }
        dark >= 480 && light >= minimum && edges >= minimum
    }

    pub fn probe(
        &mut self,
        src: &Pixels,
        now: Instant,
        mut ocr: impl FnMut(Region) -> Result<Vec<Line>>,
    ) -> Result<Option<Evidence>> {
        if now.duration_since(self.started) > Duration::from_secs(30)
            || !Self::text_on_panel(src, Region(395, 360, 605, 470), 25)
            || !Self::text_on_panel(src, Region(392, 830, 608, 930), 8)
            || !Self::text_on_panel(src, Region(400, 270, 600, 370), 3)
        {
            return Ok(None);
        }
        let mut key = AWARD.key(src);
        key.extend(EXIT.key(src));
        if self.key == key {
            return Ok(self.last);
        }
        if self.remaining == 0
            || self
                .checked
                .is_some_and(|then| now.duration_since(then) < Duration::from_millis(650))
        {
            return Ok(None);
        }
        self.checked = Some(now);
        self.remaining -= 1;
        self.last = match award(&ocr(AWARD)?) {
            Some(rank) => exit_result(rank, &ocr(EXIT)?),
            None => None,
        };
        self.key = key;
        Ok(self.last)
    }
}
