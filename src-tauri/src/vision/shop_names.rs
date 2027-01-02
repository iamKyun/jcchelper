//! Fast, season-bound shop name recognition. This module never loads a
//! model or performs Windows OCR. It only uses the current panel and warm CNN.
use super::{normalize, rgb, shop, Pixels, Rect, Roster};
use anyhow::{ensure, Context, Result};
use ort::{session::Session, value::Tensor};

pub(super) fn title_key(b: &Pixels, r: Rect) -> Vec<u8> {
    let mut key = Vec::with_capacity(4 + r.w * r.h);
    key.extend_from_slice(&(r.w as u16).to_le_bytes());
    key.extend_from_slice(&(r.h as u16).to_le_bytes());
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            key.push(b.gray(x, y).saturating_sub(100) / 8);
        }
    }
    key
}

pub(super) fn title(
    b: &Pixels,
    pc: bool,
    rail: Option<shop::rail::Rail>,
    i: usize,
    band: bool,
) -> Option<Rect> {
    let area = shop::name_region(pc, rail, i, band);
    let (x, y, w, h) = area.bounds(b);
    let (mut l, mut t, mut r, mut d, mut n) = (w, h, 0, 0, 0);
    for v in 0..h {
        for u in 0..w {
            if shop::name_light(b, x + u, y + v) >= 175 {
                l = l.min(u);
                t = t.min(v);
                r = r.max(u);
                d = d.max(v);
                n += 1;
            }
        }
    }
    if n < 26 || d - t < b.width / 210 || d - t > b.width / 53 || r - l > (d - t) * 9 || l > w / 4 {
        return None;
    }
    let rect = Rect {
        x: x + l,
        y: y + t,
        w: r - l + 1,
        h: d - t + 1,
        pc_width: rail.map(|_| b.width),
    };
    // The legacy crop spans both the name and a little of the portrait.
    // Without four verified gutters, a glow above the label can join the
    // strokes and turn two characters into a different, confident name.
    if pc && rail.is_none() && (1280..=1920).contains(&b.width) && rect.h * 100 > b.width {
        return None;
    }
    let small_pc = b.width <= 1366 && square_pc_title(rect);
    ((n >= 40 && r - l >= 10) || small_pc).then_some(rect)
}
pub(super) fn name(
    net: &mut Session,
    b: &Pixels,
    rect: Rect,
    r: &Roster,
    gold_retry: bool,
) -> Result<String> {
    let mut a = vec![0.0f32; 32 * 128];
    let w = ((rect.w * 24 + rect.h / 2) / rect.h).clamp(1, 120);
    for j in 0..24 {
        for i in 0..w {
            let (x, y) = (rect.x + i * rect.w / w, rect.y + j * rect.h / 24);
            let lit = if gold_retry {
                rgb(b, x, y)[2] >= 105
            } else {
                shop::name_light(b, x, y) >= 175
            };
            if lit {
                a[(j + 4) * 128 + i + 4] = 1.;
            }
        }
    }
    classify_name(net, rect, r, a)
}

// Small PC names may be only nine pixels tall. Thresholding before the
// resize erases the thin antialiased strokes. Recover their shape from the
// green channel, where white ink still separates from blue and gold panels.
fn resampled_name(
    net: &mut Session,
    b: &Pixels,
    rect: Rect,
    r: &Roster,
    bg: u8,
    gold: bool,
    padded: bool,
) -> Result<String> {
    // A very small gold card can lose a faint top row and both outer
    // strokes when title() bounds the bright pixels. Sample one extra
    // pixel on those edges, but validate the original, unpadded aspect.
    let pad = usize::from(padded);
    ensure!(!padded || (rect.x > 0 && rect.y > 0 && rect.x + rect.w < b.width));
    let ink =
        image::GrayImage::from_fn((rect.w + 2 * pad) as u32, (rect.h + pad) as u32, |x, y| {
            image::Luma([rgb(b, rect.x - pad + x as usize, rect.y - pad + y as usize)[1]])
        });
    // Match the training augmentation's 23–26 px sampling range.
    let height = if !padded && gold && rect.h < 10 {
        23
    } else {
        24
    };
    let advance = if padded || (gold && rect.h == 10) {
        25
    } else {
        height
    };
    let h = rect.h + pad;
    let w = (((rect.w + 2 * pad) * advance + h / 2) / h).clamp(1, 120) as u32;
    let ink = image::imageops::resize(
        &ink,
        w,
        height as u32,
        image::imageops::FilterType::CatmullRom,
    );
    // Keep the upper third of the contrast range over the local panel.
    let cut = if padded {
        195
    } else if height == 23 {
        210
    } else {
        (164 + bg / 3).min(200)
    };
    let mut a = vec![0.0f32; 32 * 128];
    for (x, y, pixel) in ink.enumerate_pixels() {
        if pixel[0] >= cut {
            a[(y as usize + 4) * 128 + x as usize + 4] = 1.;
        }
    }
    classify_name(net, rect, r, a)
}

// Short text must fit a full glyph, including its absolute screen size.
// This only admits it for a second read, never to the ordinary title path.
pub(super) fn square_pc_title(rect: Rect) -> bool {
    let Some(width @ 1280..=1920) = rect.pc_width else {
        return false;
    };
    (width * 62..=width * 95).contains(&(rect.w * 10000))
        && (width * 62..=width * 98).contains(&(rect.h * 10000))
        && rect.w.abs_diff(rect.h) <= 2
}

fn confirmed_title(net: &mut Session, b: &Pixels, rect: Rect, r: &Roster) -> Option<String> {
    let (green, gold) = backdrop(b, rect);
    let id = name(net, b, rect, r, false).ok()?;
    // The second pass resamples the green channel before thresholding. The
    // normal pass thresholds before scaling. Both must agree at high confidence.
    let second = resampled_name(net, b, rect, r, green, gold, false).ok()?;
    (second == id).then_some(id)
}

// At 720p a one-pixel phase shift can erase most of a stroke. Use the
// small end of the trained 23–26 px range for compact multi-glyph titles.
const SMALL_TITLE_HEIGHT: usize = 23;

fn dense_size(rect: Rect) -> Option<(usize, usize)> {
    let width @ 1280..=1920 = rect.pc_width? else {
        return None;
    };
    let compact = (rect.h * 17..=rect.h * 44).contains(&(rect.w * 10));
    let h = if width <= 1366 && compact && (width * 66..=width * 94).contains(&(rect.h * 10000)) {
        SMALL_TITLE_HEIGHT
    } else if !(14..=17).contains(&rect.h) || !(width * 67..=width * 95).contains(&(rect.h * 10000))
    {
        return None;
    } else if square_pc_title(rect) {
        24
    } else if compact {
        // The larger 1080p glyphs need space between adjacent strokes.
        26
    } else {
        return None;
    };
    Some(((rect.w * h + rect.h / 2) / rect.h, h))
}

fn dense_title(net: &mut Session, b: &Pixels, rect: Rect, r: &Roster) -> Option<String> {
    let (w, h) = dense_size(rect)?;
    let small = h == SMALL_TITLE_HEIGHT;
    // Gold foil is bright even between strokes. Small names already
    // require matching bounds, for larger gold names keep the single-glyph rule.
    let cutoff = if backdrop(b, rect).1 {
        if !small && !square_pc_title(rect) {
            return None;
        }
        200
    } else {
        175
    };
    let ink = image::GrayImage::from_fn(rect.w as u32, rect.h as u32, |x, y| {
        image::Luma([rgb(b, rect.x + x as usize, rect.y + y as usize)[1]])
    });
    let read = |net: &mut Session, sample: &dyn Fn(usize, usize) -> u8| {
        let mut input = vec![0.0f32; 32 * 128];
        for y in 0..h {
            for x in 0..w {
                if sample(x, y) >= cutoff {
                    input[(y + 4) * 128 + x + 4] = 1.;
                }
            }
        }
        classify_name(net, rect, r, input).ok()
    };
    // Threshold the original pixels first, then require a separate cubic
    // reconstruction to agree. Both use the ordinary confidence and fit.
    // Map the centres of the output pixels for tiny glyphs. Preserve
    // the original top-left alignment for larger lettering.
    let offset = usize::from(small);
    let first = read(net, &|x, y| {
        let u = (2 * x + offset) * rect.w / (2 * w);
        let v = (2 * y + offset) * rect.h / (2 * h);
        ink.get_pixel(u as u32, v as u32)[0]
    })?;
    let smooth = image::imageops::resize(
        &ink,
        w as u32,
        h as u32,
        image::imageops::FilterType::CatmullRom,
    );
    let second = read(net, &|x, y| smooth.get_pixel(x as u32, y as u32)[0])?;
    (first == second).then_some(first)
}

// A shimmer can erase the top row of a tiny gold title. Its aspect ratio
// alone can then turn a three-character name into a four-character one.
// Check the client-relative advance only on measured small PC cards with
// full-width names. Mixed scripts and other layouts retain the aspect test.
fn fits_title(rect: Rect, label: &str) -> bool {
    let count = label.chars().count();
    if count < 2 || (rect.w as f32 / rect.h as f32 - count as f32).abs() >= 0.8 {
        return false;
    }
    let Some(width @ 1280..=1920) = rect.pc_width else {
        return true;
    };
    if !label.chars().all(|c| ('一'..='鿿').contains(&c)) {
        return true;
    }
    (width * count * 69..=width * count * 94).contains(&(rect.w * 10000))
}

#[cfg(test)]
#[test]
fn pc_fallback_abstains_when_glare_joins_the_portrait_to_the_name() {
    fn band(bytes: &[u8], width: usize) -> Pixels<'_> {
        Pixels {
            data: bytes,
            width,
            height: bytes.len() / (width * 4),
            stride: width * 4,
            bgra: false,
        }
    }
    for (width, height, text_height) in [(1280, 195, 10), (1920, 292, 15)] {
        let stride = width * 4;
        let mut data = vec![0u8; stride * height];
        let (x, y, _, _) = shop::name_region(true, None, 3, true).bounds(&band(&data, width));
        let x = x + width / 100;
        let y = y + text_height;
        for v in y..y + text_height {
            for u in x..x + 2 * text_height {
                data[v * stride + u * 4..][..3].fill(234);
            }
        }
        assert_eq!(
            title(&band(&data, width), true, None, 3, true).unwrap().h,
            text_height
        );
        data[(y - text_height / 2) * stride + x * 4..][..3].fill(220);
        assert!(title(&band(&data, width), true, None, 3, true).is_none());
    }
}

#[cfg(test)]
#[test]
fn dense_resample_needs_a_full_pc_label_in_the_measured_size_range() {
    let rect = Rect {
        x: 9,
        y: 5,
        w: 46,
        h: 16,
        pc_width: Some(1920),
    };
    assert_eq!(dense_size(rect), Some((75, 26)));
    assert_eq!(dense_size(Rect { w: 16, ..rect }), Some((24, 24)));
    assert_eq!(
        dense_size(Rect {
            w: 30,
            h: 15,
            ..rect
        }),
        Some((52, 26))
    );
    for invalid in [
        Rect {
            pc_width: None,
            ..rect
        },
        Rect {
            pc_width: Some(1280),
            ..rect
        },
        Rect {
            pc_width: Some(2560),
            ..rect
        },
        Rect { w: 20, ..rect },
        Rect { h: 0, ..rect },
        Rect { h: 9, ..rect },
        Rect { h: 21, ..rect },
        Rect { w: 81, ..rect },
    ] {
        assert_eq!(dense_size(invalid), None);
    }
    for h in 14..=17 {
        for w in 1..=128 {
            if let Some((sx, sy)) = dense_size(Rect { w, h, ..rect }) {
                assert!(sx <= 120 && sy + 4 <= 32);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn tiny_resample_requires_measured_multi_glyph_pc_titles() {
    let rect = Rect {
        x: 3,
        y: 4,
        w: 24,
        h: 10,
        pc_width: Some(1280),
    };
    assert_eq!(dense_size(rect), Some((55, 23)));
    assert_eq!(
        dense_size(Rect {
            w: 30,
            pc_width: Some(1366),
            ..rect
        }),
        Some((69, 23))
    );
    for invalid in [
        Rect {
            pc_width: None,
            ..rect
        },
        Rect {
            pc_width: Some(1279),
            ..rect
        },
        Rect {
            pc_width: Some(1367),
            ..rect
        },
        Rect {
            pc_width: Some(1920),
            ..rect
        },
        Rect { h: 8, ..rect },
        Rect { h: 13, ..rect },
        Rect { w: 10, ..rect },
        Rect { w: 45, ..rect },
    ] {
        assert_eq!(dense_size(invalid), None);
    }
    for h in 9..=12 {
        for w in 1..=72 {
            if let Some((sx, sy)) = dense_size(Rect { w, h, ..rect }) {
                assert!(sx <= 120 && sy + 4 <= 32);
                assert!(!square_pc_title(Rect { w, h, ..rect }));
            }
        }
    }
}

#[cfg(test)]
#[test]
fn short_pc_names_need_their_actual_width_when_strokes_are_clipped() {
    let tiny = Rect {
        x: 0,
        y: 0,
        w: 30,
        h: 9,
        pc_width: Some(1280),
    };
    assert!(fits_title(tiny, "甲乙丙"));
    assert!(!fits_title(tiny, "甲乙丙丁"));
    assert!(fits_title(
        Rect {
            pc_width: None,
            ..tiny
        },
        "甲乙丙丁"
    ));
    assert!(fits_title(
        Rect {
            w: 41,
            h: 10,
            ..tiny
        },
        "甲乙丙丁"
    ));
    assert!(fits_title(
        Rect {
            w: 115,
            h: 16,
            pc_width: Some(1920),
            ..tiny
        },
        "甲乙丙丁戊己庚"
    ));
    assert!(fits_title(tiny, "甲X甲Y"));
    assert!(!fits_title(
        Rect {
            w: 10,
            h: 10,
            ..tiny
        },
        "甲"
    ));
}

fn classify_name(net: &mut Session, rect: Rect, r: &Roster, a: Vec<f32>) -> Result<String> {
    let out = net.run(ort::inputs![Tensor::from_array(([1, 1, 32, 128], a))?])?;
    let (_, logits) = out[0].try_extract_tensor::<f32>()?;
    ensure!(logits.len() == r.labels.len() + 1);
    let (index, top) = logits
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .context("分类")?;
    let (id, label) = r.labels.get(index).context("未知")?;
    let p = 1. / logits.iter().map(|x| (x - top).exp()).sum::<f32>();
    let label = normalize(label);
    if square_pc_title(rect) {
        ensure!(p >= 0.9995 && label.chars().count() == 1);
    } else {
        ensure!(p >= 0.995 && fits_title(rect, &label));
    }
    Ok(id.clone())
}

fn backdrop(b: &Pixels, rect: Rect) -> (u8, bool) {
    let [red, green, blue] = rgb(
        b,
        (rect.x + rect.w + b.width / 160).min(b.width - 1),
        rect.y + rect.h / 2,
    );
    (
        green,
        red > 128 && green > 75 && red.saturating_sub(blue) > 95,
    )
}

fn read_title(
    net: &mut Session,
    b: &Pixels,
    rect: Rect,
    r: &Roster,
    confirm: bool,
) -> Option<String> {
    // On a small panel a rolling title can already touch the crop while
    // the top stroke has not arrived. Require two different masks to agree.
    if square_pc_title(rect) || confirm {
        return confirmed_title(net, b, rect, r);
    }
    if let Ok(id) = name(net, b, rect, r, false) {
        return Some(id);
    }
    rect.pc_width?;
    let (green, gold) = backdrop(b, rect);
    if !(18..=24).contains(&rect.h) {
        if let Ok(id) = resampled_name(net, b, rect, r, green, gold, false) {
            return Some(id);
        }
    }
    // A gold panel has almost no blue background. Retry this channel
    // with the same confidence and width checks, only after abstaining.
    if gold {
        if let Ok(id) = name(net, b, rect, r, true) {
            return Some(id);
        }
        if rect.h < 14 {
            return resampled_name(net, b, rect, r, green, true, true).ok();
        }
    }
    None
}

// A bright sparkle on a moving panel can stretch a short name to the
// price column. Keep a single compact run of strokes. Never remove a
// second run, a letter at the left edge or a clipped first line.
fn stroke_box(b: &Pixels, area: super::super::Region) -> Option<Rect> {
    let (x, y, w, h) = area.bounds(b);
    if w > 192 || !(10..=48).contains(&h) {
        return None;
    }
    let mut cols = [0u8; 192];
    let mut marks = [0u64; 192];
    let ink = |u, v| shop::name_light(b, x + u, y + v) >= 175;
    for (u, col) in cols[..w].iter_mut().enumerate() {
        for v in 0..h {
            marks[u] |= u64::from(ink(u, v)) << v;
        }
        *col = marks[u].count_ones() as u8;
    }
    let mut dense = cols[..w].iter().enumerate().filter(|(_, n)| **n >= 3);
    let (left, _) = dense.next()?;
    if left > w / 6 {
        return None;
    }
    let mut right = left;
    let mut separator = None;
    for (u, _) in dense {
        if u - right > b.width / 260 {
            // A middle dot may be too faint to survive thresholding.
            // Preserve one half-width gap and BOTH pieces of the title.
            if u - right > b.width / 180 || separator.is_some() {
                return None;
            }
            separator = Some((right, u));
        }
        right = u;
    }
    let a = left - usize::from(left > 0 && cols[left - 1] >= 2);
    let z = right + 1 + usize::from(right + 1 < w && cols[right + 1] >= 2);
    let mut rows = [0u8; 48];
    for &column in &marks[a..z] {
        let mut bits = column;
        while bits != 0 {
            rows[bits.trailing_zeros() as usize] += 1;
            bits &= bits - 1;
        }
    }
    let mut t = rows[..h].iter().position(|&n| n >= 3)?;
    let mut end = rows[..h].iter().rposition(|&n| n >= 3)? + 1;
    t -= usize::from(t > 0 && rows[t - 1] != 0);
    end += usize::from(end < h && rows[end] != 0);
    if t == 0 || end - t < b.width / 210 || z - a < b.width / 210 {
        return None;
    }
    if let Some((before, after)) = separator {
        let height = end - t;
        if z - a < height * 5 || before - a < height || z - after < height {
            return None;
        }
    }
    Some(Rect {
        x: x + a,
        y: y + t,
        w: z - a,
        h: end - t,
        pc_width: Some(b.width),
    })
}

impl super::Local {
    pub(super) fn retry_glints(
        &mut self,
        b: &Pixels,
        original: Option<Rect>,
        strip: &mut shop::Strip,
        slot: usize,
        band: bool,
        keys: &[(String, String)],
    ) -> bool {
        let Some(rail) = strip.rail else { return false };
        if !(1280..=1920).contains(&b.width) || strip.empty[slot] || rail.labels_cut() {
            return false;
        }
        let (Some(roster), Some(Some(net))) = (&self.roster, self.names.get_mut()) else {
            return false;
        };
        let area = shop::name_region(true, Some(rail), slot, band);
        let Some(rect) = stroke_box(b, area) else {
            return false;
        };
        // Multi-character crops must agree on both bounds. A single
        // glyph on a bright gold plate may have isolated sparkles around
        // the compact strokes; stroke_box already rejects a second word.
        let reread = original != Some(rect) || square_pc_title(rect);
        let dense = dense_size(rect).is_some()
            && (original == Some(rect) || (square_pc_title(rect) && backdrop(b, rect).1));
        if !reread && !dense && rect.w < rect.h * 5 {
            return false;
        }
        let Some(price) = self.palette.beside_title(b, area, rect.x + rect.w) else {
            return false;
        };
        let candidate = if reread {
            confirmed_title(net, b, rect, roster)
        } else {
            None
        };
        let candidate = candidate.or_else(|| {
            if dense && self.palette.read(b, rail, slot, band) == Some(price) {
                return dense_title(net, b, rect, roster);
            }
            // A faint stroke can shrink a long name by one scanline. Both
            // masks and the original absolute character width must agree.
            if rect.w < rect.h * 5 || rect.y == 0 {
                return None;
            }
            confirmed_title(
                net,
                b,
                Rect {
                    y: rect.y - 1,
                    h: rect.h + 1,
                    ..rect
                },
                roster,
            )
        });
        let Some(id) = candidate else { return false };
        if self.palette.confirms(&id, Some(price)) != Some(true)
            || square_pc_title(rect)
                && !keys.iter().any(|(s, k)| k == &id && s.chars().count() == 1)
        {
            return false;
        }
        strip.ids[slot] = Some(id);
        strip.guard_nameplate(b, band, slot);
        true
    }

    pub(super) fn shop_title(
        &mut self,
        b: &Pixels,
        rect: Rect,
        strip: &mut shop::Strip,
        slot: usize,
        band: bool,
        keys: &[(String, String)],
    ) -> bool {
        let (Some(roster), Some(Some(net))) = (&self.roster, self.names.get_mut()) else {
            return false;
        };
        let observed = strip
            .rail
            .and_then(|rail| self.palette.read(b, rail, slot, band));
        let single = square_pc_title(rect);
        let accept = |id: &String| {
            let evidence = self.palette.confirms(id, observed);
            if single {
                evidence == Some(true)
                    && keys
                        .iter()
                        .any(|(label, k)| k == id && label.chars().count() == 1)
            } else {
                evidence != Some(false)
            }
        };
        // The top of a freshly dealt card enters the slot before the
        // name settles. The lower edge is normally flush on small screens.
        let (_, top, _, _) = shop::name_region(strip.pc, strip.rail, slot, band).bounds(b);
        let at_top = rect.y <= top;
        let confirm = strip.rail.is_some() && at_top;
        let found = read_title(net, b, rect, roster, confirm).filter(accept);
        #[cfg(test)]
        let found = found.or_else(|| {
            if at_top {
                return None;
            }
            let second = self.name_trial.as_mut()?;
            read_title(second, b, rect, roster, false).filter(accept)
        });
        if let Some(id) = found {
            strip.ids[slot] = Some(id);
            if single {
                strip.guard_nameplate(b, band, slot);
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
#[test]
fn glint_retry_never_trims_a_second_word_or_a_dealing_title() {
    use super::super::Region;
    let (width, height) = (1920, 22);
    let stride = width * 4 + 8;
    let area = Region(0, 0, 76, 1000);
    let mut data = vec![0u8; stride * height];
    let read = |bytes: &[u8]| {
        stroke_box(
            &Pixels {
                data: bytes,
                width,
                height,
                stride,
                bgra: false,
            },
            area,
        )
    };
    let point = |data: &mut [u8], x: usize, y: usize| {
        let p = y * stride + x * 4;
        data[p..p + 3].fill(235);
    };
    for v in 5..20 {
        for u in (6..20).chain(23..37) {
            point(&mut data, u, v);
        }
    }
    point(&mut data, 124, 2);
    point(&mut data, 101, 18);
    let r = read(&data).unwrap();
    assert_eq!((r.x, r.y, r.w, r.h), (6, 5, 31, 15));
    let mut moving = data.clone();
    for v in 0..5 {
        for u in 6..20 {
            point(&mut moving, u, v);
        }
    }
    assert!(read(&moving).is_none());
    for v in 5..20 {
        for u in 70..80 {
            point(&mut data, u, v);
        }
    }
    assert!(read(&data).is_none());

    // A separator in a long title must retain all strokes, including
    // the ones after the gap. Two gaps or a detached tail are ambiguous.
    let title = |ranges: &[std::ops::Range<usize>]| {
        let mut text = vec![0u8; stride * height];
        for u in ranges.iter().cloned().flatten() {
            for v in 5..19 {
                point(&mut text, u, v);
            }
        }
        read(&text)
    };
    let r = title(&[8..53, 60..120]).unwrap();
    assert_eq!((r.x, r.w, r.h), (8, 112, 14));
    assert!(title(&[8..53, 60..81, 88..120]).is_none());
    assert!(title(&[8..101, 108..111]).is_none());
    assert!(title(&[8..24, 31..49]).is_none());
}
