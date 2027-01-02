//! A poster may show several *lists* of portraits in addition to the hex board.
//! They carry no position, round or star evidence. Only accept a table anchored
//! by an entire independently identified final board, never a row of item icons.
use crate::data::{list, valid_id};
use image::{imageops, RgbImage};
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

mod detail;

#[derive(Clone, Copy)]
struct Square {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

// The repeated portrait frames stand out from the flat panel behind them.
// Estimate the panel color per image; no theme, region or preset scale.
fn squares(img: &RgbImage) -> Vec<Square> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut bins = vec![0u32; 4096];
    for p in img.pixels().step_by(5) {
        let [r, g, b] = p.0.map(|c| usize::from(c >> 4));
        bins[r * 256 + g * 16 + b] += 1;
    }
    let mode = bins.iter().enumerate().max_by_key(|(_, n)| **n).unwrap().0;
    let bg = [8, 4, 0].map(|shift| (((mode >> shift) & 15) * 16 + 8) as u8);
    let mut mask: Vec<_> = img
        .pixels()
        .map(|p| p.0.iter().zip(bg).any(|(c, b)| c.abs_diff(b) > 48))
        .collect();
    let mut result = vec![];
    let mut stack = vec![];
    for start in 0..mask.len() {
        if !mask[start] {
            continue;
        }
        mask[start] = false;
        stack.push(start);
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        let mut count = 0;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            count += 1;
            let mut visit = |j: usize| {
                if mask[j] {
                    mask[j] = false;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1)
            }
            if x + 1 < w {
                visit(i + 1)
            }
            if y > 0 {
                visit(i - w)
            }
            if y + 1 < h {
                visit(i + w)
            }
        }
        let (dx, dy) = (x1 - x0 + 1, y1 - y0 + 1);
        if dx >= 18 && dx * 2 <= w && dx.abs_diff(dy) * 6 <= dx && count * 5 >= dx * dy * 2 {
            result.push(Square {
                x: x0 as u32,
                y: y0 as u32,
                w: dx as u32,
                h: dy as u32,
            });
            if result.len() > 384 {
                return vec![];
            }
        }
    }
    result
}

// Ignore cost and unlock badges in the upper corners, and the name below.
// Compare the same pixels for all candidate IDs and all frame thicknesses.
const N: usize = (3 * 4 + 4 * 10) * 3;
type Face = [u8; N];
fn face(img: &RgbImage, b: Square, inset: u32) -> Face {
    let tile = imageops::crop_imm(
        img,
        b.x + inset,
        b.y + inset,
        b.w - inset * 2,
        b.h - inset * 2,
    );
    let small = imageops::resize(&*tile, 12, 12, imageops::FilterType::Triangle);
    let mut out = [0; N];
    let mut i = 0;
    for y in 1..8 {
        for x in if y < 4 { 4..8 } else { 1..11 } {
            out[i..i + 3].copy_from_slice(&small.get_pixel(x, y).0);
            i += 3;
        }
    }
    out
}

struct Reference {
    id: String,
    whole: Face,
    detail: detail::Detail,
}

fn bank(db: &Value, dir: &Path) -> Vec<Reference> {
    let Some(set) = db["set"].as_u64().filter(|n| (1..=999).contains(n)) else {
        return vec![];
    };
    list(&db["heroes"])
        .iter()
        .filter_map(|h| {
            let id = h["id"].as_str().filter(|s| valid_id(s))?;
            let img = image::open(dir.join(format!("{set}-h{id}.png")))
                .ok()?
                .to_rgb8();
            let (w, h) = img.dimensions();
            (w >= 18 && h >= 18).then(|| Reference {
                id: id.to_owned(),
                whole: face(&img, Square { x: 0, y: 0, w, h }, 0),
                detail: detail::detail(&img),
            })
        })
        .collect()
}

fn read(img: &RgbImage, b: Square, bank: &[Reference]) -> Option<String> {
    let templates = [0, 2, 4, 6, 8].map(|p| face(img, b, (b.w * p + 50) / 100));
    let mut first = u32::MAX;
    let mut next = u32::MAX;
    let mut found = None;
    for reference in bank {
        let cost = templates
            .iter()
            .map(|tile| {
                tile.iter()
                    .zip(&reference.whole)
                    .map(|(a, b)| u32::from(a.abs_diff(*b)))
                    .sum::<u32>()
            })
            .min()?;
        if cost < first {
            next = first;
            first = cost;
            found = Some(&reference.id);
        } else {
            next = next.min(cost);
        }
    }
    found
        .filter(|_| next != u32::MAX && first <= N as u32 * 20 && first * 5 < next * 3)
        .cloned()
}

struct Row {
    start: Square,
    pitch: u32,
    ids: Vec<String>,
}

fn rows(img: &RgbImage, tiles: &[Square], bank: &[Reference], population: usize) -> Vec<Row> {
    let mut candidates = vec![];
    for &start in tiles {
        let mut cells: Vec<_> = tiles
            .iter()
            .copied()
            .filter(|t| {
                t.y.abs_diff(start.y) * 8 <= start.w
                    && t.w.abs_diff(start.w) * 7 <= start.w
                    && t.h.abs_diff(start.h) * 7 <= start.h
            })
            .collect();
        cells.sort_by_key(|c| c.x);
        if !(2..=10).contains(&cells.len()) || cells[0].x != start.x {
            continue;
        }
        let pitch = (cells.last().unwrap().x - start.x) / (cells.len() - 1) as u32;
        if pitch < start.w
            || pitch * 5 > start.w * 9
            || cells
                .windows(2)
                .any(|p| (p[1].x - p[0].x).abs_diff(pitch) * 8 > start.w)
        {
            continue;
        }
        candidates.push((start, pitch, cells));
    }
    // Require a possible full-board row before comparing any art. Bound
    // detailed matching to at most one table's worth of portraits (2..=10).
    let anchors: Vec<_> = candidates
        .iter()
        .filter(|(_, _, cells)| cells.len() == population)
        .map(|(start, pitch, _)| (*start, *pitch))
        .collect();
    candidates.retain(|(start, pitch, _)| {
        anchors.iter().any(|(a, p)| {
            start.x.abs_diff(a.x) * 8 <= a.w
                && pitch.abs_diff(*p) * 8 <= a.w
                && start.w.abs_diff(a.w) * 7 <= a.w
        })
    });
    let closeups = candidates
        .iter()
        .map(|(_, _, cells)| cells.len())
        .sum::<usize>()
        <= 54;
    let mut rows = vec![];
    for (start, pitch, cells) in candidates {
        // Skipping one unrecognized portrait would silently invent a smaller roster.
        let Some(ids) = cells
            .iter()
            .map(|&b| {
                read(img, b, bank).or_else(|| {
                    if closeups && b.w >= 32 {
                        detail::read(img, b, bank)
                    } else {
                        None
                    }
                })
            })
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        if ids.iter().collect::<BTreeSet<_>>().len() == ids.len() {
            rows.push(Row { start, pitch, ids });
        }
    }
    rows
}

pub(super) fn variants(
    db: &Value,
    dir: &Path,
    img: &RgbImage,
    already: &[String],
) -> Vec<Vec<String>> {
    let confirmed: BTreeSet<_> = already.iter().collect();
    if !(2..=10).contains(&already.len())
        || confirmed.len() != already.len()
        || img.width() < 36
        || img.height() < 36
    {
        return vec![];
    }
    // Cap the connected-component pass independently of the input JPEG size.
    let reduced;
    let scale = (img.width() as f32 / 1024.).max(img.height() as f32 / 2400.);
    let img = if scale > 1. {
        reduced = imageops::thumbnail(
            img,
            (img.width() as f32 / scale).round().max(1.) as u32,
            (img.height() as f32 / scale).round().max(1.) as u32,
        );
        &reduced
    } else {
        img
    };
    let tiles = squares(img);
    if tiles.len() < already.len() + 2 {
        return vec![];
    }
    let bank = bank(db, dir);
    if bank.len() < already.len() || bank.len() * 5 < list(&db["heroes"]).len() * 4 {
        return vec![];
    }
    let rows = rows(img, &tiles, &bank, already.len());
    anchored(&rows, &confirmed)
}

fn anchored(rows: &[Row], confirmed: &BTreeSet<&String>) -> Vec<Vec<String>> {
    let mut anchors = rows
        .iter()
        .filter(|r| &r.ids.iter().collect::<BTreeSet<_>>() == confirmed);
    let Some(anchor) = anchors.next() else {
        return vec![];
    };
    if anchors.next().is_some() {
        return vec![];
    }
    let same_table = |r: &&Row| {
        let d = anchor.start.w;
        r.start.x.abs_diff(anchor.start.x) * 8 <= d
            && r.pitch.abs_diff(anchor.pitch) * 8 <= d
            && r.start.w.abs_diff(d) * 7 <= d
            && (r.start.y == anchor.start.y || r.start.y.abs_diff(anchor.start.y) >= d)
    };
    let mut table: Vec<_> = rows.iter().filter(same_table).collect();
    table.sort_by_key(|r| r.start.y);
    // A rejected row can leave a double gap. Do not absorb an unrelated
    // group of equally sized icons from a separate part of the poster.
    let gap = |w: &[&Row]| w[1].start.y - w[0].start.y;
    let Some(step) = table.windows(2).map(gap).min() else {
        return vec![];
    };
    if step < anchor.start.w
        || step > anchor.start.w * 2
        || table.windows(2).any(|w| {
            w[0].ids.len() >= w[1].ids.len()
                || gap(w).abs_diff(step).min(gap(w).abs_diff(step * 2)) * 6 > step
        })
    {
        return vec![];
    }
    table.into_iter().map(|r| r.ids.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    // Artificial cards on a light surface, unrelated to any season or saved image.
    fn scan(groups: &[&[usize]], board: &[&str]) -> Vec<Vec<String>> {
        let mut img = RgbImage::from_pixel(290, 210, Rgb([248, 236, 241]));
        let colors = [
            [173, 30, 40],
            [24, 175, 49],
            [59, 21, 173],
            [148, 70, 132],
            [183, 175, 17],
            [9, 9, 9],
        ];
        let mut bank = vec![];
        for (i, rgb) in colors.iter().enumerate().take(5) {
            let face = std::array::from_fn(|index| rgb[index % 3]);
            bank.push(Reference {
                id: i.to_string(),
                whole: face,
                detail: [*rgb; 64],
            });
        }
        for (j, row) in groups.iter().enumerate() {
            for (i, &key) in row.iter().enumerate() {
                if key >= colors.len() {
                    continue;
                }
                let card = RgbImage::from_pixel(32, 32, Rgb(colors[key]));
                imageops::replace(&mut img, &card, 36 + 43 * i as i64, 19 + 48 * j as i64);
            }
        }
        let confirmed: Vec<_> = board.iter().map(|s| s.to_string()).collect();
        let rows = rows(&img, &squares(&img), &bank, board.len());
        anchored(&rows, &confirmed.iter().collect())
    }

    #[test]
    fn zoomed_catalogue_faces_match_without_reading_corner_badges_or_shortcuts() {
        let art = RgbImage::from_fn(48, 48, |x, y| {
            if y >= 34 || (y < 18 && !(15..=28).contains(&x)) {
                return Rgb([255, 202, 18]);
            }
            Rgb([(x * 5) as u8, (y * 6) as u8, ((x + y) * 3) as u8])
        });
        let mut crop = RgbImage::from_fn(30, 30, |x, y| {
            let (x, y) = (x + 9, y + 8);
            Rgb([(x * 5) as u8, (y * 6) as u8, ((x + y) * 3) as u8])
        });
        let tile = Square {
            x: 0,
            y: 0,
            w: 48,
            h: 48,
        };
        let hero = |id: &str, img: &RgbImage| Reference {
            id: id.to_owned(),
            whole: [0; N],
            detail: detail::detail(img),
        };
        let mut bank = vec![hero("41", &crop)];
        imageops::rotate180_in_place(&mut crop);
        bank.push(hero("51", &crop));
        assert_eq!(detail::read(&art, tile, &bank).as_deref(), Some("41"));
        imageops::rotate180_in_place(&mut crop);
        bank.push(hero("61", &crop));
        assert!(detail::read(&art, tile, &bank).is_none());
        assert!(detail::read(&RgbImage::new(48, 48), tile, &bank).is_none());
    }

    #[test]
    fn the_full_board_must_be_present_once_in_any_order() {
        let table: &[&[usize]] = &[&[3, 1], &[0, 1, 2], &[0, 1, 2, 4]];
        assert_eq!(
            scan(table, &["2", "0", "1"]),
            [
                vec!["3", "1"],
                vec!["0", "1", "2"],
                vec!["0", "1", "2", "4"]
            ]
        );
        assert!(scan(table, &["0", "1", "3"]).is_empty());
        assert!(scan(&[&[0, 1, 2], &[3, 1], &[2, 0, 1]], &["0", "1", "2"]).is_empty());
        assert!(scan(&[&[0, 1, 2]], &["0", "1", "2"]).is_empty());
    }

    #[test]
    fn unknown_duplicate_or_missing_portraits_do_not_make_a_shorter_roster() {
        for broken in [&[0, 1, 2, 3, 5], &[0, 1, 2, 3, 3], &[0, 1, 6, 3, 4]] {
            let table: &[&[usize]] = &[&[3, 1], &[0, 1, 2], broken];
            assert_eq!(
                scan(table, &["0", "1", "2"]),
                [vec!["3", "1"], vec!["0", "1", "2"]]
            );
        }
    }
}
