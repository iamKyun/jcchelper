//! Optional local verification for explicitly imported guide images only.
//! An unreadable label is missing evidence, never an invitation to guess a name.
use super::{Language, Line, OcrEngine, Pixels, Reader, Region};
use crate::data::{list, valid_id};
use image::{imageops, RgbImage};
use serde_json::Value;
use windows::core::h;

#[path = "poster_labels/title.rs"]
mod heading;
pub(crate) use heading::title;

// One label per line. White gutters keep WinRT from joining adjacent names.
const WIDTH: usize = 204;
const HEIGHT: usize = 80;
const CROP_W: u32 = 127;
const CROP_H: u32 = 41;
const VIEWS: usize = 4;

fn paint(sheet: &mut [u8], row: usize, tile: &RgbImage, blurred: Option<&RgbImage>, faded: bool) {
    // Alternate which side gets the odd pixel of padding. Keep the existing
    // bright-text view pixel-identical for large boards.
    let spare = |n: usize| if faded { n / 2 } else { n.div_ceil(2) };
    let white: u8 = if faded { 209 } else { 224 };
    let x = spare(WIDTH - tile.width() as usize);
    let y = row * HEIGHT + spare(HEIGHT - tile.height() as usize);
    let light = |[r, g, b]: [u8; 3]| r.min(g).min(b);
    for (u, v, p) in tile.enumerate_pixels() {
        let value = light(p.0);
        // A small unsharp mask restores fine strokes blurred by the resize.
        let value = if let Some(bg) = blurred {
            (2 * i16::from(value) - i16::from(light(bg.get_pixel(u, v).0))).clamp(0, 255) as u8
        } else {
            value
        };
        let ink = white.saturating_sub(value).saturating_mul(4);
        let offset = ((y + v as usize) * WIDTH + x + u as usize) * 4;
        sheet[offset..offset + 3].fill(ink);
    }
}

fn compose(img: &RgbImage, centers: &[(f32, f32)], dx: f32) -> Vec<u8> {
    let w = (dx * 0.75).round() as u32;
    let h = (dx * 0.24).round() as u32;
    // At small scales the original glyphs may be only 9 pixels tall. Include
    // contrasted views in the same OCR call, bounded by Reader's 3600px limit.
    let n = centers.len();
    let views = if VIEWS * n * HEIGHT <= 3600 { VIEWS } else { 1 };
    let mut sheet = vec![255; WIDTH * HEIGHT * n * views * 4];
    for (i, &(x, y)) in centers.iter().enumerate() {
        let x0 = x.round() - (w / 2) as f32;
        let y0 = (y + dx * 0.035).round() - (h / 2) as f32;
        if !(x0 >= 0.
            && y0 >= 0.
            && x0 + w as f32 <= img.width() as f32
            && y0 + h as f32 <= img.height() as f32)
        {
            continue;
        }
        let tile = imageops::crop_imm(img, x0 as u32, y0 as u32, w, h);
        let small = imageops::resize(&*tile, CROP_W, CROP_H, imageops::FilterType::Triangle);
        paint(&mut sheet, i, &small, None, false);
        if views == 1 {
            continue;
        }
        if dx < CROP_W as f32 {
            let detail = imageops::resize(&*tile, CROP_W, CROP_H, imageops::FilterType::CatmullRom);
            let blurred = imageops::blur(&detail, CROP_W as f32 / 64.);
            paint(&mut sheet, n + i, &detail, Some(&blurred), false);
            paint(&mut sheet, 2 * n + i, &detail, Some(&blurred), true);
            let enlarged = imageops::resize(&*tile, 150, 48, imageops::FilterType::CatmullRom);
            paint(&mut sheet, 3 * n + i, &enlarged, None, true);
        } else {
            // Large posters can centre names slightly higher, with bright
            // armour on either side. Preserve glyph scale while varying the
            // margins. Disagreeing names still fail the independent face gate.
            let top = y0 - (dx * 0.055).round();
            if top < 0. {
                continue;
            }
            for (j, fraction) in [0.60_f32, 0.45, 0.75].into_iter().enumerate() {
                let width = (dx * fraction).round() as u32;
                let left = x.round() as u32 - width / 2;
                let shifted = imageops::crop_imm(img, left, top as u32, width, h);
                let detail = imageops::resize(
                    &*shifted,
                    (fraction * 170.).round() as u32,
                    CROP_H,
                    imageops::FilterType::CatmullRom,
                );
                paint(&mut sheet, (1 + j) * n + i, &detail, None, j == 2);
            }
        }
    }
    sheet
}

fn combine(ids: &[Option<String>], count: usize) -> Vec<Option<String>> {
    (0..count)
        .map(|i| {
            let mut reads = ids.iter().skip(i).step_by(count).flatten();
            let first = reads.next()?;
            reads.all(|id| id == first).then(|| first.clone())
        })
        .collect()
}

fn resolve(db: &Value, count: usize, lines: &[Line]) -> Vec<Option<String>> {
    let mut ids = vec![None; count];
    let mut seen = vec![false; count];
    for line in lines {
        let center = line.y + line.h * 0.5;
        if !(center >= 0. && center < (count * HEIGHT) as f32) {
            continue;
        }
        let row = center as usize / HEIGHT;
        if seen[row] {
            ids[row] = None;
            continue;
        }
        seen[row] = true;
        // Never expand an alias, accept a single glyph from a longer name, or
        // join two lines that may belong to different parts of a cell.
        if line.s.chars().count() < 2
            || !(10.0..=40.0).contains(&line.h)
            || (center - (row * HEIGHT + HEIGHT / 2) as f32).abs() > 12.
            || !(34.0..=99.0).contains(&line.x)
        {
            continue;
        }
        let heroes = list(&db["heroes"]);
        let token = super::normalize(&line.s);
        let mut exact = heroes.iter().filter(|h| {
            h["name"] == line.s
                || list(&h["formLabels"])
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|s| super::normalize(s) == token)
        });
        let Some(id) = exact
            .next()
            .and_then(|h| h["id"].as_str())
            .filter(|id| valid_id(id))
        else {
            continue;
        };
        if exact.next().is_none() && heroes.iter().filter(|h| h["id"] == id).count() == 1 {
            ids[row] = Some(id.to_owned());
        }
    }
    ids
}

pub(crate) fn labels(
    db: &Value,
    img: &RgbImage,
    centers: &[(f32, f32)],
    dx: f32,
) -> Vec<Option<String>> {
    let empty = || vec![None; centers.len()];
    if centers.is_empty()
        || centers.len() > 28
        || !(48.0..=1024.0).contains(&dx)
        || !db["set"].as_u64().is_some_and(|set| set > 0)
    {
        return empty();
    }
    let Ok(engine) = Language::CreateLanguage(h!("zh-Hans-CN"))
        .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
    else {
        return empty();
    };
    let sheet = compose(img, centers, dx);
    let image = Pixels {
        data: &sheet,
        width: WIDTH,
        height: sheet.len() / (WIDTH * 4),
        stride: WIDTH * 4,
        bgra: false,
    };
    // Use original text. The live reader's corrections and aliases are not evidence.
    match Reader::ocr_text(
        &engine,
        &image,
        Region(0, 0, 1000, 1000),
        WIDTH,
        false,
        true,
    ) {
        Ok(lines) => combine(&resolve(db, image.height / HEIGHT, &lines), centers.len()),
        Err(_) => empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(i: usize, name: &str) -> Line {
        Line {
            s: name.into(),
            x: 61.,
            y: (HEIGHT * i + 30) as f32,
            h: 23.,
        }
    }

    #[test]
    fn only_one_unambiguous_full_name_can_fill_one_cell() {
        let db = json!({"heroes":[{"id":"1","name":"金克丝"},{"id":"2","name":"洛"},
            {"id":"3","name":"洛克"},{"id":"4","name":"阿卡丽·K/DA"},{"id":"5","name":"阿卡丽·真实伤害"},
            {"id":"6","name":"同名"},{"id":"7","name":"同名"},{"id":"8","name":"重号"},{"id":"8","name":"重码"}]});
        let lines = [
            text(1, "金克丝"),
            text(2, "金克"),
            text(3, "洛"),
            text(4, "洛克"),
            text(5, "阿卡丽"),
            text(6, "同名"),
            text(7, "重号"),
            text(8, "洛克"),
            text(8, "金克丝"),
            text(9, "主C金克丝"),
        ];
        assert_eq!(
            resolve(&db, 10, &lines),
            vec![
                None,
                Some("1".into()),
                None,
                None,
                Some("3".into()),
                None,
                None,
                None,
                None,
                None
            ]
        );
    }

    #[test]
    fn form_must_be_printed_in_the_same_cell() {
        let db = json!({"heroes":[
            {"id":"1","name":"阿卡丽·K/DA","formLabels":["KDA阿卡丽","阿卡丽K/DA"]},
            {"id":"2","name":"阿卡丽·真实伤害","formLabels":["真实伤害阿卡丽"]},
            {"id":"3","name":"晨羽","aliases":["阿卡丽"]}
        ]});
        let lines = [
            text(0, "KDA阿卡丽"),
            text(1, "阿卡丽"),
            text(2, "阿卡丽·K／DA"),
            text(3, "5费阿卡丽"),
            text(4, "4费KDA阿卡丽"),
            text(5, "真实伤害阿卡丽"),
            text(6, "KDA阿卡丽"),
            text(6, "真实伤害阿卡丽"),
            text(7, "KDA"),
            text(7, "阿卡丽"),
        ];
        assert_eq!(
            resolve(&db, 8, &lines),
            vec![
                Some("1".into()),
                None,
                Some("1".into()),
                None,
                None,
                Some("2".into()),
                None,
                None
            ]
        );
    }

    #[test]
    fn alternate_views_cannot_vote_away_a_conflicting_id_or_a_missing_cell() {
        let a = Some("13".into());
        let b = Some("17".into());
        let reads = [
            a.clone(),
            None,
            None,
            a.clone(),
            b.clone(),
            None,
            a.clone(),
            None,
            None,
            b.clone(),
            b.clone(),
            None,
        ];
        assert_eq!(combine(&reads, 3), vec![None, b, None]);
        let img = RgbImage::new(120, 120);
        assert_eq!(
            compose(&img, &[(60., 60.)], 72.).len(),
            VIEWS * WIDTH * HEIGHT * 4
        );
        assert_eq!(
            compose(&img, &[(60., 60.); 28], 72.).len(),
            28 * WIDTH * HEIGHT * 4
        );
    }

    #[test]
    fn invalid_geometry_leaves_the_same_number_of_empty_positions() {
        let img = RgbImage::new(100, 70);
        let unknown = [
            (f32::NAN, 10.),
            (0., 30.),
            (50., f32::INFINITY),
            (500., 100.),
        ];
        assert!(compose(&img, &unknown, 72.).iter().all(|&b| b == 255));
        assert_eq!(
            labels(&json!({"set":21}), &img, &unknown, f32::NAN),
            vec![None; 4]
        );
        assert_eq!(
            labels(&json!({"set":21}), &img, &[(0., 0.); 29], 72.),
            vec![None; 29]
        );
    }
}
