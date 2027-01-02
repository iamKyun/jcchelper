//! High-contrast coach panel and local icons. Only the HUD thread owns this cache.
use super::canvas::bitmap;
use super::canvas::coach_label as label;
use super::*;
use crate::board_mark::BoardMark;
use std::{collections::VecDeque, io::Read, path::PathBuf, rc::Rc};
use tiny_skia::Pixmap;

// Preserve the familiar default typography at 100% window size.
const TYPE_RATIO: f32 = 0.86;
const GOLD: Ink = 0xffdf9a;
const WHITE: Ink = 0xfffbed;
const AQUA: Ink = 0xaaf7dc;

struct Skin {
    scale: f32,
    corgi: Pixmap,
}

impl Skin {
    fn at(u: f32) -> Option<Self> {
        let decode = |png: &[u8], w: f32, h: f32| {
            let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
                .ok()?
                .into_rgba8();
            let px = |n: f32| (n * u).round() as u32;
            bitmap(img, px(w), px(h))
        };
        Some(Self {
            scale: u,
            corgi: decode(include_bytes!("../../assets/overlay/corgi.png"), 40., 40.)?,
        })
    }
}

struct Icon {
    key: String,
    size: u32,
    pixels: Option<Rc<Pixmap>>,
    read_at: Instant,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Spot {
    pub x: i32,
    pub y: i32,
    pub radius: i32,
    pub id: String,
}
impl Spot {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (dx, dy) = (x.abs_diff(self.x), y.abs_diff(self.y));
        let r = self.radius as u32;
        dx <= r && dy <= r && dx * dx + dy * dy <= r * r
    }
}
#[derive(Default)]
pub(super) struct Art {
    dir: PathBuf,
    icons: VecDeque<Icon>,
    skin: Option<Skin>,
    panel: Option<(Option<Frost>, bool, Pixmap)>,
    pub focused: bool,
    pub spots: Vec<Spot>,
    pub scout_token: Option<super::scout::Token>,
}
impl Art {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            ..Default::default()
        }
    }
    pub fn reset_panel(&mut self) {
        self.panel = None;
        self.focused = false;
        self.spots.clear();
    }
    fn skin(&mut self, u: f32) -> Option<&Skin> {
        if self.skin.as_ref().is_none_or(|s| s.scale != u) {
            self.panel = None;
            self.skin = Skin::at(u);
        }
        self.skin.as_ref()
    }
    fn draw_panel(&mut self, c: &mut Canvas, v: &View, u: f32) {
        let height = v.panel_height();
        let frost = v
            .frost
            .as_ref()
            .filter(|sample| sample.height == height && sample.zoom == v.zoom);
        if self.panel.as_ref().is_none_or(|(f, focused, pixels)| {
            f.as_ref() != frost || *focused != self.focused || pixels.height() != c.h as u32
        }) {
            self.panel = glass::plate(u, frost, height, self.focused)
                .map(|p| (frost.cloned(), self.focused, p));
        }
        if let Some((_, _, p)) = &self.panel {
            c.blit(p, 0., 0.);
        }
    }
    pub(super) fn icon(&mut self, season: u16, kind: char, id: &str, u: f32) -> Option<Rc<Pixmap>> {
        if self.dir.as_os_str().is_empty()
            || !(1..=999).contains(&season)
            || !crate::data::valid_id(id)
        {
            return None;
        }
        let key = format!("{season}-{kind}{id}.png");
        let size = (match kind {
            'h' => 31.,
            'i' => 27.,
            _ => 22.,
        } * u)
            .round() as u32;
        if let Some(hit) = self.icons.iter().find(|i| {
            i.key == key
                && i.size == size
                && (i.pixels.is_some() || i.read_at.elapsed() < Duration::from_secs(30))
        }) {
            return hit.pixels.clone();
        }
        let pixels = self.read_icon(&key, size, kind).map(Rc::new);
        if self.icons.len() >= 32 {
            self.icons.pop_front();
        }
        self.icons.push_back(Icon {
            key,
            size,
            pixels: pixels.clone(),
            read_at: Instant::now(),
        });
        pixels
    }
    fn read_icon(&self, key: &str, size: u32, kind: char) -> Option<Pixmap> {
        let mut bytes = Vec::new();
        std::fs::File::open(self.dir.join(key))
            .ok()?
            .take(512 * 1024)
            .read_to_end(&mut bytes)
            .ok()?;
        let reader =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
        let (w, h) = reader.into_dimensions().ok()?;
        if !(8..=512).contains(&w) || !(8..=512).contains(&h) {
            return None;
        }
        let mut image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .ok()?
            .into_rgba8();
        for (x, y, p) in image.enumerate_pixels_mut() {
            if kind == 'h' {
                let dx = (x as f32 + 0.5) / w as f32 - 0.5;
                let dy = (y as f32 + 0.5) / h as f32 - 0.5;
                let coverage = ((14.5 / 31. - dx.hypot(dy)) * size as f32 + 0.5).clamp(0., 1.);
                p[3] = (p[3] as f32 * coverage).round() as u8;
            } else if kind == 't' {
                p.0[..3].copy_from_slice(&[130, 249, 229]);
            }
        }
        bitmap(image, size, size)
    }
}

// Logical coordinates before scaling. Keep space around both portrait rows.
const LEFT: f32 = 80.;
const RIGHT: f32 = glass::WIDTH - 26.;
const DIAL: f32 = glass::WIDTH - 55.;

pub(super) struct Caption<'a> {
    line: &'a str,
    scale: f32,
    pub width: i32,
    pub height: i32,
}

impl<'a> Caption<'a> {
    pub fn new(v: &'a View, w: i32, f: i32) -> Option<Self> {
        let p = &v.plan;
        let line = [&p.ai, &p.step, &p.watch]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .or_else(|| {
                (!p.heading.is_empty() || !p.title.is_empty()).then_some("核对本轮局势…")
            })?;
        let scale = v.zoom.scale(w, f);
        Some(Self {
            line,
            scale,
            width: (glass::WIDTH * scale).round() as i32,
            height: (v.panel_height() * scale).round() as i32,
        })
    }
    pub fn paint(&self, c: &mut Canvas, v: &View, art: &mut Art, above: bool) {
        art.spots.clear();
        art.scout_token = None;
        let p = &v.plan;
        let u = self.scale;
        let font = u * TYPE_RATIO;
        let mid = if above {
            v.panel_height() - glass::MID_Y
        } else {
            glass::MID_Y
        };
        let top_y = mid - 23.;
        let bottom_y = mid + 23.;
        art.skin(u);
        art.draw_panel(c, v, u);
        if v.detailed {
            briefing::paint(c, p, u, font, above);
        }
        if let Some(skin) = &art.skin {
            c.blit(&skin.corgi, (glass::HANDLE_X - 20.) * u, (mid - 25.) * u);
        }
        // The small grip marks the draggable column in both modes.
        for dx in [-6., 0., 6.] {
            for dy in [-35., -30.] {
                let x = (glass::HANDLE_X + dx) * u;
                let y = (mid + dy) * u;
                let r = (1.35 * u).max(0.9);
                c.poly(
                    &[
                        (x - r, y - r),
                        (x + r, y - r),
                        (x + r, y + r),
                        (x - r, y + r),
                    ],
                    0xe1effa,
                    if art.focused { 205 } else { 130 },
                );
            }
        }
        // The chevron and the hit target follow the corgi.
        let direction = if v.detailed && !above { -1. } else { 1. };
        let chevron = [
            (-6., -1.),
            (-4.5, -2.5),
            (0., 0.5),
            (4.5, -2.5),
            (6., -1.),
            (0., 3.5),
        ]
        .map(|(x, y)| ((glass::HANDLE_X + x) * u, (mid + 19. + y * direction) * u));
        c.poly(&chevron, 0x7ac6ff, 255);
        let half = 32.;
        c.poly(
            &[
                (63. * u, (mid - half) * u),
                (64. * u, (mid - half) * u),
                (64. * u, (mid + half) * u),
                (63. * u, (mid + half) * u),
            ],
            0xffffff,
            50,
        );
        let offer = p.focus.offer.as_ref();
        let right = if offer.is_some() { DIAL - 48. } else { RIGHT };
        let heading = match &p.progress {
            Some(m) => m.heading(),
            _ if !p.banner.is_empty() => p.banner.clone(),
            _ if !p.heading.trim().is_empty() => p.heading.clone(),
            _ if !p.title.trim().is_empty() => p.title.clone(),
            _ if !p.round.is_empty() => p.round.clone(),
            _ => "AI 教练".into(),
        };
        if let (Some(mission::Cue::Move { add, off, .. }), Some(m)) = (&p.cue, &p.tactics.change) {
            let slot = format!("备战席 {}", m.slot);
            let badge = fit(&slot, 16., 88. * u, font);
            let title = fit(
                &heading,
                18.,
                (RIGHT - LEFT - 14.) * u - badge.width(),
                font,
            );
            c.write(&title, LEFT * u, (top_y + 3.) * u, WHITE);
            c.write(
                &badge,
                RIGHT * u - badge.width(),
                (top_y + 3.) * u,
                if p.board_mark.is_some() { AQUA } else { GOLD },
            );
            let mut row = Row {
                c,
                x: LEFT,
                y: bottom_y,
                end: RIGHT,
                u,
                font,
            };
            row.transfer(p, art, m, off, add);
            return;
        }
        let budget = (right - LEFT) * u;
        let pace = p.tactics.pace.as_ref().filter(|_| offer.is_none());
        if let Some(deal) = offer {
            shop_dial(c, deal.slots, mid, u, font);
        }
        // The two action rows are identical in both modes.
        let outline = matches!(
            pace,
            Some(tactics::Pace::Plan { .. } | tactics::Pace::Bank { .. })
        ) && p.tactics.change.is_none()
            && p.progress.is_none()
            && (!p.ai.is_empty() || !p.step.is_empty());
        // Show the checked mark first. Reserve the other line for the spending limit.
        if !p.mark_line.is_empty()
            && p.banner.is_empty()
            && p.progress.is_none()
            && !p.transfer
            && offer.is_none()
            && p.tactics.change.is_none()
            && !matches!(
                pace,
                Some(tactics::Pace::Roll { .. } | tactics::Pace::Level { now: true, .. })
            )
        {
            if let Some(mark) = &p.board_mark {
                let mut row = Row {
                    c,
                    x: LEFT,
                    y: top_y + 2.,
                    end: right,
                    u,
                    font,
                };
                let face = art.icon(p.season, 'h', mark.id(), u);
                let room = budget - if face.is_some() { 40. * u } else { 0. };
                if let Some(line) = whole(&p.mark_line, 19. * font, room)
                    .or_else(|| whole(&p.mark_line, 16. * font, budget))
                {
                    let badge = match mark {
                        BoardMark::Bench { .. } => Some(Glyph::Keep),
                        BoardMark::Position { .. } => Some(Glyph::Move),
                        BoardMark::Equip { .. } => Some(Glyph::Equip),
                        _ => None,
                    };
                    let separate = line.width() + 29. * u <= room;
                    if let Some(glyph) = badge.filter(|_| separate) {
                        row.glyph(glyph, 23.);
                    }
                    if let Some(icon) = face.filter(|_| line.width() <= room) {
                        row.face(art, mark.id(), &icon, AQUA, badge.filter(|_| !separate));
                        row.x += 9.;
                    }
                    row.c.write(&line, row.x * u, row.y * u, AQUA);
                    row.x = LEFT;
                    row.y = bottom_y;
                    if let Some(pace) = pace {
                        row.pace(pace, p, art, None, None);
                    } else {
                        let advice = fit(self.line, 20., budget, font);
                        row.c.write(&advice, LEFT * u, bottom_y * u, WHITE);
                    }
                    return;
                }
            }
        }
        // The native roll banner normally carries the target and reservation.
        // Leave it in place if replacing it would lose the name or portrait.
        let insight = if !outline && !p.brief.insight.is_empty() {
            whole(&p.brief.insight, 17. * font, budget)
        } else {
            None
        };
        let reserved = match pace {
            Some(tactics::Pace::Roll { id, max, keep, .. }) if insight.is_some() => {
                p.targets.iter().find(|t| t.id == *id).and_then(|t| {
                    let portrait = art.icon(p.season, 'h', id, u).is_some();
                    if !portrait && !p.brief.insight.contains(&t.name) {
                        return None;
                    }
                    let room = budget - if portrait { 41. * u } else { 0. };
                    roll_reserve(*max, *keep, p.pair_reserve.unwrap_or(t.price), room, font)
                })
            }
            _ => None,
        };
        let insight = insight.filter(|_| p.banner.is_empty() || reserved.is_some());
        let moves = p.banner.is_empty()
            && !outline
            && Row {
                c,
                x: LEFT,
                y: if pace.is_some() || offer.is_some() {
                    top_y
                } else {
                    bottom_y
                },
                end: right,
                u,
                font,
            }
            .moves(p, art);
        let mut row = Row {
            c,
            x: LEFT,
            y: bottom_y,
            end: right,
            u,
            font,
        };
        let watch_only = !p.watch.is_empty() && self.line == p.watch;
        if !moves || pace.is_none() && offer.is_none() {
            let mut top = Row {
                c: row.c,
                x: LEFT,
                y: top_y,
                end: right,
                u,
                font,
            };
            let glance = insight.is_none()
                && p.banner.is_empty()
                && p.progress.is_none()
                && !moves
                && offer.is_none()
                && (pace.is_none() || matches!(pace, Some(tactics::Pace::Save { .. })))
                && !watch_only
                && !v.combat
                && !p.transfer
                && !p.step.is_empty()
                && (p.ai.is_empty() || matches!(pace, Some(tactics::Pace::Save { .. })));
            if !glance || !top.watch(p, art) {
                if insight.is_some() {
                    art.scout_token = p.scout_token;
                }
                let title = if outline {
                    fit(self.line, 18., budget, font)
                } else {
                    insight.unwrap_or_else(|| fit(&heading, 17., budget, font))
                };
                top.c.write(
                    &title,
                    LEFT * u,
                    (top_y + 3.) * u,
                    if p.progress.is_some() { GOLD } else { 0xe6e6e9 },
                );
            }
        }
        if let Some(pace) = pace {
            row.pace(pace, p, art, v.strip.gold.filter(|_| outline), reserved);
            return;
        }
        if let Some(deal) = offer {
            let line = if deal.buy {
                self.line.to_owned()
            } else {
                format!("留意{}", self.line)
            };
            row.shop(p, art, deal, &line, 22.);
            return;
        }
        if moves || watch_only && row.watch(p, art) {
            return;
        }
        let y = (row.y - 1.) * u;
        if matches!(p.board_mark, Some(BoardMark::Augment { .. })) {
            if let Some(line) = whole(self.line, 22. * font, budget - 31. * u) {
                row.glyph(Glyph::Augment, 26.);
                bold(row.c, &line, row.x * u, y, GOLD, u);
                return;
            }
        }
        let trait_icon = art.icon(p.season, 't', &p.focus.trait_icon, u);
        // Colour an exchange only when its two IDs were checked by the planner.
        if let Some((out, into)) = self
            .line
            .split_once('，')
            .filter(|(a, b)| p.transfer && a.starts_with('下') && b.starts_with('上'))
        {
            let space = budget - 42. * u;
            let left = fit(out, 23., space * 0.52, font);
            let right = fit(into, 29., space - left.width(), font);
            c.write(&left, LEFT * u, y, 0xffc2a6);
            let x = LEFT * u + left.width();
            Glyph::Next.draw(c, x + 21. * u, y, 23. * u);
            bold(c, &right, x + 42. * u, y, AQUA, u);
        } else if let (Some(icon), Some((verb, name))) = (trait_icon, self.line.split_once("，补"))
        {
            let suffix = fit(name, 20., budget * 0.40, font);
            let run = fit(verb, 29., budget - suffix.width() - 43. * u, font);
            bold(c, &run, LEFT * u, y, WHITE, u);
            let x = LEFT * u + run.width();
            c.blit(&icon, x + 15. * u, y - 11. * u);
            c.write(&suffix, x + 43. * u, y, 0x9effee);
        } else {
            let action = fit(self.line, 24., budget, font);
            let tint = if p.ai.is_empty() { WHITE } else { 0xe2fffc };
            bold(c, &action, LEFT * u, y, tint, u);
        }
    }
}

// Coordinates are relative to the glass panel. The cursor advances by
// measured glyph widths, so the gold stop always precedes optional details.
const ARROW: f32 = 30.;
const ITEM_GAP: f32 = 6.;
struct Loadout<'a> {
    gear: &'a tactics::Gear,
    face: Rc<Pixmap>,
    items: Vec<Rc<Pixmap>>,
    mode: Option<Rc<canvas::Run>>,
}
impl Loadout<'_> {
    fn width(&self, u: f32) -> f32 {
        let mode = self
            .mode
            .as_ref()
            .map_or(0., |label| label.width() / u + 8.);
        mode + self.items.len() as f32 * (27. + ITEM_GAP) - ITEM_GAP + ARROW + 31.
    }
}
struct Row<'a> {
    c: &'a mut Canvas,
    x: f32,
    y: f32,
    end: f32,
    u: f32,
    font: f32,
}
impl Row<'_> {
    fn word(&mut self, s: &str, px: f32, ink: Ink) {
        let run = label(
            s,
            px * self.font,
            Face::Action,
            (self.end - self.x).max(0.) * self.u,
        );
        self.c.write(&run, self.x * self.u, self.y * self.u, ink);
        self.x += run.width() / self.u + 5.;
    }
    fn image(&mut self, img: &Pixmap, size: f32) {
        self.c.blit(
            img,
            (self.x + size / 2.) * self.u - img.width() as f32 / 2.,
            self.y * self.u - img.height() as f32 / 2.,
        );
        self.x += size;
    }
    fn glyph(&mut self, glyph: Glyph, side: f32) {
        glyph.draw(
            self.c,
            (self.x + side * 0.5) * self.u,
            self.y * self.u,
            side * self.u,
        );
        self.x += side + 5.;
    }
    fn arrow(&mut self) {
        Glyph::Next.draw(
            self.c,
            (self.x + ARROW * 0.5) * self.u,
            self.y * self.u,
            21. * self.u,
        );
        self.x += ARROW;
    }
    fn divide(&mut self, gap: f32) {
        self.x += (gap - 1.) / 2.;
        let x = self.x * self.u;
        let y = self.y * self.u;
        self.c.poly(
            &[
                (x, y - 9. * self.u),
                (x + self.u, y - 9. * self.u),
                (x + self.u, y + 9. * self.u),
                (x, y + 9. * self.u),
            ],
            0xf1f1f1,
            106,
        );
        self.x += (gap + 1.) / 2.;
    }
    fn face(&mut self, art: &mut Art, id: &str, img: &Pixmap, tint: Ink, badge: Option<Glyph>) {
        let u = self.u;
        art.spots.push(Spot {
            x: ((self.x + 15.5) * u).round() as i32,
            y: (self.y * u).round() as i32,
            radius: (16. * u).round() as i32,
            id: id.into(),
        });
        self.c.pill(
            [self.x * u, self.y * u, 31. * u, 15.5 * u],
            [0x161618; 2],
            [tint; 2],
            1.5 * u,
        );
        self.image(img, 31.);
        if let Some(glyph) = badge {
            glyph.draw(self.c, (self.x - 3.) * u, (self.y + 9.) * u, 18. * u);
        }
    }
    // These are verified watch targets, not offers or units on the board.
    fn watch(&mut self, p: &Plan, art: &mut Art) -> bool {
        if p.watch_ids.is_empty() {
            return false;
        }
        let Some(faces) = p
            .watch_ids
            .iter()
            .map(|id| art.icon(p.season, 'h', id, self.u))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        if let Some(tactics::Pace::Save { level, .. }) = &p.tactics.pace {
            self.word(&format!("{level} 级过渡"), 17., WHITE);
            self.divide(24.);
        }
        self.word("留意", 17., 0xd1d3db);
        for (id, img) in p.watch_ids.iter().zip(faces) {
            self.x += 10.;
            self.face(art, id, &img, 0xc2c8d3, None);
        }
        true
    }
    fn shop(&mut self, p: &Plan, art: &mut Art, offer: &Offer, line: &str, px: f32) {
        let id = &p.focus.portrait;
        let tint = if offer.buy { AQUA } else { WHITE };
        let u = self.u;
        let glyph = if offer.buy {
            Glyph::Buy
        } else if p.targets.iter().any(|t| t.id == *id && t.priority) {
            Glyph::Carry
        } else {
            Glyph::Gem
        };
        // At long names and swap instructions the action moves onto the
        // portrait. Never shorten the instruction just to fit a decoration.
        let portrait = art.icon(p.season, 'h', id, u);
        let room = self.end - self.x - if portrait.is_some() { 43. } else { 0. };
        let separate = whole(line, px * self.font, (room - 31.) * u).is_some();
        if separate {
            self.glyph(glyph, 24.);
        }
        if let Some(img) = portrait {
            self.face(
                art,
                id,
                &img,
                if offer.buy { AQUA } else { GOLD },
                (!separate).then_some(glyph),
            );
            self.x += 12.;
        }
        let run = fit(line, px, (self.end - self.x) * u, self.font);
        bold(self.c, &run, self.x * u, self.y * u, tint, u);
    }
    // Text remains explicit even when portraits are missing. Reserve space
    // for both names and the direction before painting either end.
    fn transfer(&mut self, p: &Plan, art: &mut Art, m: &tactics::Change, off: &str, add: &str) {
        let a = art.icon(p.season, 'h', &m.add, self.u);
        let z = if off.is_empty() {
            None
        } else {
            art.icon(p.season, 'h', &m.off, self.u)
        };
        let space = self.end
            - self.x
            - if off.is_empty() { 0. } else { ARROW }
            - 39. * (usize::from(a.is_some()) + usize::from(z.is_some())) as f32;
        let total = if off.is_empty() {
            add.chars().count() + 3
        } else {
            off.chars().count() + add.chars().count() + 2
        };
        let px = (space / (total as f32 * 1.04)).clamp(15., 22.);
        let mut draw = |id: &str, face: Option<Rc<Pixmap>>, word: String, on: bool| {
            let color = if on { AQUA } else { 0xffb59a };
            let back = on && matches!(p.cue, Some(mission::Cue::Move { back: true, .. }));
            let action = if back {
                Glyph::Back
            } else if on {
                Glyph::Up
            } else {
                Glyph::Down
            };
            if let Some(img) = face {
                self.face(art, id, &img, color, Some(action));
                self.x += 8.;
            } else if space - total as f32 * px >= 54. {
                self.glyph(action, 21.);
            }
            let run = fit(&word, px, (self.end - self.x) * self.u, self.font);
            bold(
                self.c,
                &run,
                self.x * self.u,
                self.y * self.u,
                color,
                self.u,
            );
            self.x += run.width() / self.u;
            if !on {
                self.arrow();
            }
        };
        if !off.is_empty() {
            draw(&m.off, z, format!("下{off}"), false);
        }
        let verb = if off.is_empty() { "补位上" } else { "上" };
        draw(&m.add, a, format!("{verb}{add}"), true);
    }
    fn moves(&mut self, p: &Plan, art: &mut Art) -> bool {
        use tactics::Mode;
        let scale = self.u;
        let start = self.x;
        if let Some(m) = &p.tactics.change {
            let Some(on) = art.icon(p.season, 'h', &m.add, scale) else {
                return false;
            };
            if !m.off.is_empty() {
                let Some(off) = art.icon(p.season, 'h', &m.off, scale) else {
                    return false;
                };
                self.face(art, &m.off, &off, 0xffad92, Some(Glyph::Down));
                self.arrow();
            } else {
                self.word("上", 18., AQUA);
            }
            self.face(art, &m.add, &on, AQUA, Some(Glyph::Up));
        }
        // Keep multiple items for one recipient together. A loan and a
        // final handoff always remain separate even if their IDs match.
        let mut groups: Vec<Loadout<'_>> = Vec::new();
        for g in &p.tactics.gear {
            let Some(item) = art.icon(p.season, 'i', &g.item, scale) else {
                continue;
            };
            if let Some(group) = groups
                .iter_mut()
                .find(|it| it.gear.to == g.to && it.gear.mode == g.mode)
            {
                group.items.push(item);
                continue;
            }
            let Some(face) = art.icon(p.season, 'h', &g.to, scale) else {
                continue;
            };
            let mode = match g.mode {
                Mode::Loan => Some("代"),
                Mode::Save => Some("留"),
                Mode::After | Mode::Give => None,
            }
            .map(|s| label(s, 16. * self.font, Face::Action, 24. * scale));
            groups.push(Loadout {
                gear: g,
                face,
                items: vec![item],
                mode,
            });
        }
        // Reserve the entire group before drawing a divider. Overflow stays
        // in the coach log, without squeezing the remaining arrows or icons.
        let mut used = self.x;
        let mut gaps = 0;
        let mut count = 0;
        for group in &groups {
            let gap = usize::from(used > start);
            let width = group.width(scale);
            if used + width + 18. * (gaps + gap) as f32 > self.end {
                break;
            }
            used += width;
            gaps += gap;
            count += 1;
        }
        let gap = ((self.end - used) / gaps.max(1) as f32).clamp(18., 36.);
        for group in groups.iter().take(count) {
            if self.x > start {
                self.divide(gap);
            }
            if let Some(mode) = &group.mode {
                self.c.write(mode, self.x * scale, self.y * scale, GOLD);
                self.x += mode.width() / scale + 8.;
            }
            for (i, item) in group.items.iter().enumerate() {
                if i > 0 {
                    self.x += ITEM_GAP;
                }
                self.image(item, 27.);
            }
            self.arrow();
            let g = group.gear;
            self.face(
                art,
                &g.to,
                &group.face,
                if g.mode == Mode::Save { GOLD } else { AQUA },
                (g.mode == Mode::After).then_some(Glyph::Up),
            );
        }
        self.x > start
    }
    fn pace(
        &mut self,
        pace: &tactics::Pace,
        p: &Plan,
        art: &mut Art,
        bank_gold: Option<u16>,
        reserved: Option<Rc<canvas::Run>>,
    ) {
        use tactics::{Outlook, Pace};
        let hero = |row: &mut Self, art: &mut Art, id: &str, badge: Option<Glyph>| {
            if let Some(img) = art.icon(p.season, 'h', id, row.u) {
                row.face(art, id, &img, GOLD, badge);
                row.x += 10.;
            } else if let Some(t) = p.targets.iter().find(|t| t.id == id) {
                row.word(&t.name, 16., WHITE);
            }
        };
        let coins = |row: &mut Self, gold: u16| {
            row.glyph(Glyph::Coin, 25.);
            row.word(&gold.to_string(), 21., GOLD);
            row.x += 5.;
        };
        let show_fill = |row: &mut Self, art: &mut Art, id: &str| {
            if id.is_empty() || row.end - row.x < 60. {
                return;
            }
            if let Some(face) = art.icon(p.season, 'h', id, row.u) {
                row.word("补", 17., AQUA);
                row.face(art, id, &face, AQUA, Some(Glyph::Up));
            } else if let Some(name) = p
                .next_fill
                .as_ref()
                .filter(|n| n.id == id)
                .map(|n| &n.name)
                .or_else(|| p.targets.iter().find(|t| t.id == id).map(|t| &t.name))
            {
                row.word(&format!("补{name}"), 17., AQUA);
            }
        };
        match pace {
            Pace::Bank { at } => {
                self.glyph(Glyph::Guard, 23.);
                if let Some(current) = bank_gold.filter(|g| g < at) {
                    self.word("还差", 18., WHITE);
                    coins(self, at - current);
                } else {
                    self.word("投资存到", 18., WHITE);
                    coins(self, *at);
                }
                self.divide(29.);
                self.word("先不花钱", 19., AQUA);
            }
            Pace::Plan {
                level,
                round,
                mode,
                fill,
            } => {
                if fill.is_empty() || matches!(mode, Outlook::Push) {
                    self.glyph(
                        if matches!(mode, Outlook::Push) {
                            Glyph::Level
                        } else {
                            Glyph::Wait
                        },
                        22.,
                    );
                }
                self.word(round, 20., GOLD);
                self.x += 7.;
                let action = match mode {
                    Outlook::Wait => "暂缓升",
                    Outlook::Push => "升",
                    Outlook::Check => "复核升",
                };
                self.word(&format!("{action} {level}"), 19., WHITE);
                if !fill.is_empty() {
                    self.divide(29.);
                    if *mode != Outlook::Push {
                        self.word("升后", 17., AQUA);
                    }
                    show_fill(self, art, fill);
                } else if !p.watch_ids.is_empty()
                    && self.end - self.x >= 62. + 42. * p.watch_ids.len() as f32
                {
                    self.x += 16.;
                    self.watch(p, art);
                }
            }
            Pace::Save { at, .. } => {
                self.glyph(Glyph::Save, 25.);
                self.word("存到", 18., WHITE);
                coins(self, *at);
                self.divide(29.);
                self.word("先不 D", 20., AQUA);
            }
            Pace::Roll {
                id,
                max,
                keep,
                star,
                stabilize,
            } => {
                if !p.banner.is_empty() {
                    if let Some(face) = art.icon(p.season, 'h', id, self.u) {
                        self.face(art, id, &face, GOLD, Some(Glyph::Roll));
                        self.x += 10.;
                    }
                    let run = reserved.unwrap_or_else(|| {
                        fit(
                            &format!("最多 D {max} 次 · {keep} 金停"),
                            21.,
                            (self.end - self.x) * self.u,
                            self.font,
                        )
                    });
                    bold(self.c, &run, self.x * self.u, self.y * self.u, AQUA, self.u);
                    return;
                }
                // Use the portrait corner for refresh, leaving both stop
                // conditions exactly as much space as in the text-only row.
                self.word(if *stabilize { "小 D" } else { "D" }, 22., AQUA);
                self.x += 5.;
                hero(self, art, id, Some(Glyph::Roll));
                self.word(&format!("×{max}"), 20., WHITE);
                self.divide(29.);
                coins(self, *keep);
                if self.end - self.x >= 80. {
                    self.word("或", 16., 0xcacbd0);
                    self.x += 3.;
                    self.word(
                        &if *star == 0 {
                            "来牌停".into()
                        } else {
                            format!("{star}★停")
                        },
                        17.,
                        AQUA,
                    );
                } else {
                    self.word("停", 19., WHITE);
                }
            }
            Pace::Level {
                level,
                remix: _,
                rush,
                at,
                now,
                fill,
                seek,
                when,
            } => {
                if *now && !p.banner.is_empty() {
                    if let Some(next) = p.next_fill.as_ref().filter(|n| n.id == *fill) {
                        if let Some(face) = art.icon(p.season, 'h', fill, self.u) {
                            self.face(art, fill, &face, AQUA, Some(Glyph::Up));
                            self.x += 10.;
                        }
                        let mut line = format!("升后补{}", next.name);
                        if !next.gain.is_empty() {
                            line.push_str(" · 开 ");
                            line.push_str(&next.gain);
                        }
                        let run = fit(&line, 20., (self.end - self.x) * self.u, self.font);
                        bold(self.c, &run, self.x * self.u, self.y * self.u, AQUA, self.u);
                        return;
                    }
                }
                if !*now && p.funds.protect > 0 {
                    self.glyph(Glyph::Guard, 23.);
                    self.word("守住", 18., WHITE);
                    coins(self, p.funds.protect);
                    self.divide(29.);
                    self.word(&format!("暂缓升 {level}"), 19., AQUA);
                    return;
                }
                if fill.is_empty() || seek.is_empty() {
                    self.glyph(Glyph::Level, 22.);
                }
                if *now {
                    self.word(if *rush { "提前" } else { "现在" }, 19., AQUA);
                } else {
                    self.word("攒到", 17., WHITE);
                    coins(self, *at);
                }
                self.word(&format!("升 {level}"), 20., GOLD);
                self.x += 4.;
                show_fill(self, art, fill);
                if !seek.is_empty() && when == level {
                    let text = label("再看", 17. * self.font, Face::Action, 82. * self.u);
                    let width = 29. + text.width() / self.u + 9. + 31.;
                    if self.end - self.x >= width {
                        self.divide(29.);
                        self.c.write(&text, self.x * self.u, self.y * self.u, WHITE);
                        self.x += text.width() / self.u + 9.;
                        hero(self, art, seek, None);
                    }
                }
            }
            Pace::Wait { id, at } => {
                self.glyph(Glyph::Wait, 23.);
                self.word("攒到", 18., WHITE);
                coins(self, *at);
                self.word("再 D", 20., AQUA);
                hero(self, art, id, None);
            }
            Pace::Later { id, level } => {
                self.glyph(Glyph::Wait, 23.);
                self.word(&format!("{level} 级再看"), 21., AQUA);
                hero(self, art, id, None);
            }
            Pace::Done { id } => {
                self.glyph(Glyph::Stop, 24.);
                self.word("这轮停 D", 21., GOLD);
                hero(self, art, id, None);
            }
            Pace::Hold if p.funds.protect > 0 => {
                self.glyph(Glyph::Guard, 23.);
                self.word("守住", 18., WHITE);
                coins(self, p.funds.protect);
                self.divide(29.);
                self.word("先不 D", 19., AQUA);
            }
            Pace::Hold => {
                self.glyph(Glyph::Save, 25.);
                self.word("先留钱，不 D", 21., AQUA);
            }
        }
    }
}

// Measure with extra room to catch rounding at 50% zoom before GDI would
// ellipsize a number. A line which cannot fit yields to the original banner.
fn whole(text: &str, px: f32, budget: f32) -> Option<Rc<canvas::Run>> {
    let run = label(text, px, Face::Body, budget * 1.5);
    (run.width() > 0. && run.width() <= budget.floor()).then_some(run)
}

fn roll_reserve(
    max: u16,
    keep: u16,
    price: u16,
    budget: f32,
    font: f32,
) -> Option<Rc<canvas::Run>> {
    whole(
        &format!("最多 D {max} 次 · {keep} 金停 · 预留 {price} 金"),
        21. * font,
        budget,
    )
    .or_else(|| {
        whole(
            &format!("最多D{max}次 · {keep}金停 · 预留{price}金"),
            21. * font,
            budget,
        )
    })
}

// Measure the available advance before asking the font cache to ellipsize.
pub(super) fn fit(text: &str, size: f32, budget: f32, u: f32) -> Rc<canvas::Run> {
    let advance: f32 = text
        .chars()
        .map(|c| {
            if c == ' ' {
                0.25
            } else if c.is_ascii() {
                0.6
            } else {
                1.02
            }
        })
        .sum();
    let px = (budget / advance.max(1.)).floor().clamp(15. * u, size * u);
    label(text, px, Face::Body, budget)
}
fn bold(c: &mut Canvas, run: &canvas::Run, x: f32, y: f32, color: Ink, u: f32) {
    c.write(run, x, y + 1.3 * u, 0x101012);
    if u >= 0.85 && run.width() > 0. {
        c.write(run, x + u, y, color);
    }
    c.write(run, x, y, color);
}
fn shop_dial(c: &mut Canvas, slots: u8, mid: f32, u: f32, font: f32) {
    let positions: Vec<_> = (0..5)
        .filter(|&i| slots & (1 << i) != 0)
        .map(|i| (i + 1).to_string())
        .collect();
    let text = if positions.len() <= 2 {
        format!("{}格", positions.join("、"))
    } else {
        format!("{}张", positions.len())
    };
    let cells = label(&text, 15. * font, Face::Body, 56. * u);
    c.write(&cells, DIAL * u - cells.width() / 2., (mid - 7.) * u, WHITE);
    for i in 0..5 {
        let x = (DIAL - 17.5 + 7.5 * i as f32) * u;
        c.poly(
            &[
                (x, (mid + 9.) * u),
                (x + 5. * u, (mid + 9.) * u),
                (x + 5. * u, (mid + 18.) * u),
                (x, (mid + 18.) * u),
            ],
            if slots & (1 << i) != 0 {
                0x9ef5e4
            } else {
                0x587488
            },
            255,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_price_and_stop_fit_beside_the_target_at_small_zoom() {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            for zoom in [50, 57, 67, 77, 100, 102, 150] {
                let u = glass::Zoom::percent(zoom).scale(w, (h / 63).clamp(13, 32));
                let room = (RIGHT - LEFT - 41.) * u;
                for (max, keep, price) in [(2, 54, 4), (5, 989, 5)] {
                    assert!(
                        roll_reserve(max, keep, price, room, u * TYPE_RATIO).is_some(),
                        "{w}x{h}, {zoom}%, {keep}"
                    );
                }
            }
        }
        assert!(roll_reserve(2, 54, 4, 60., 1.).is_none());
    }

    #[test]
    fn seasonal_icons_are_bounded_cached_and_clipped() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "buddy-wing-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("19-h3558.png");
        image::RgbaImage::from_pixel(128, 128, image::Rgba([251, 120, 30, 255])).save(&file)?;
        let mut art = Art::new(dir.clone());
        let first = art.icon(19, 'h', "3558", 1.).unwrap();
        assert_eq!(first.width(), 31);
        assert_eq!(&first.data()[..4], &[0; 4]);
        let center = (15 * 31 + 15) * 4;
        assert_eq!(&first.data()[center..center + 4], &[30, 120, 251, 255]);
        let gear = dir.join("19-i3558.png");
        std::fs::copy(&file, &gear)?;
        let item = art.icon(19, 'i', "3558", 1.).unwrap();
        assert_eq!(&item.data()[..4], &[30, 120, 251, 255]);
        std::fs::remove_file(gear)?;
        std::fs::remove_file(file)?;
        assert!(Rc::ptr_eq(&first, &art.icon(19, 'h', "3558", 1.).unwrap()));
        assert!(art.icon(16, 'h', "3558", 1.).is_none());
        assert!(art.icon(19, 'h', "../3558", 1.).is_none());
        assert!(art.icon(19, 'h', "3558", 1.5).is_none());
        assert!(art.icon(19, 't', "3558", 1.).is_none());
        std::fs::remove_dir(dir)?;
        Ok(())
    }
}
