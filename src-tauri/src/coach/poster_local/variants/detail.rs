//! Some season catalogues keep a close-up of the face while a guide's level
//! table uses a full portrait. Search the visible part of that portrait when
//! the cheap full-tile comparison fails. This only supplies unpositioned notes.
use super::{imageops, Reference, RgbImage, Square};

type Pixel = [u8; 3];
pub(super) type Detail = [Pixel; 64];

pub(super) fn detail(img: &RgbImage) -> Detail {
    let small = imageops::resize(img, 10, 10, imageops::FilterType::Triangle);
    std::array::from_fn(|i| small.get_pixel((i % 8 + 1) as u32, (i / 8 + 1) as u32).0)
}

// Coordinates in the centre 8x8 of a 10x10 crop. Skip both badges, the
// name strip, and any samples outside the portrait (including its border).
fn sample(tile: &RgbImage, side: i32, cx: i32, cy: i32) -> Vec<(usize, Pixel)> {
    let coord = |k: i32, center| center + ((2 * k - 7) * side).div_euclid(20);
    let mut points = Vec::with_capacity(64);
    for i in 0..64 {
        let x = coord(i % 8, cx);
        let y = coord(i / 8, cy);
        if (2..=45).contains(&x) && (2..=33).contains(&y) && (y >= 18 || (15..=28).contains(&x)) {
            points.push((i as usize, tile.get_pixel(x as u32, y as u32).0));
        }
    }
    points
}

// Normalized correlation tolerates lighting differences. Also require close
// RGB values so unrelated icons with similar contrast do not become units.
fn similarity(points: &[(usize, Pixel)], reference: &Detail) -> f32 {
    let (mut aa, mut bb, mut ab, mut a, mut b) = (0_i64, 0_i64, 0_i64, 0_i64, 0_i64);
    let mut color = 0;
    for &(i, pixel) in points {
        let mut delta = 0;
        for (u, v) in pixel.into_iter().zip(reference[i]) {
            let (u, v) = (i64::from(u), i64::from(v));
            a += u;
            b += v;
            aa += u * u;
            bb += v * v;
            ab += u * v;
            delta += (u - v).abs();
        }
        color += (150 - delta).max(0);
    }
    let n = 3 * points.len() as i64;
    let (va, vb) = (n * aa - a * a, n * bb - b * b);
    if va.min(vb) <= n * n * 18 * 18 {
        return 0.;
    }
    let corr = (n * ab - a * b) as f32 / (va as f32 * vb as f32).sqrt();
    0.5 * (corr + color as f32 / (150 * points.len()) as f32)
}

pub(super) fn read(img: &RgbImage, b: Square, bank: &[Reference]) -> Option<String> {
    let tile = imageops::crop_imm(img, b.x, b.y, b.w, b.h);
    let reduced = imageops::resize(&*tile, 48, 48, imageops::FilterType::Triangle);
    let mut scores = vec![0.0_f32; bank.len()];
    for side in (18..=44).step_by(2) {
        for x in (18..=30).step_by(2) {
            for y in (15..=31).step_by(2) {
                let points = sample(&reduced, side, x, y);
                if points.len() >= 36 {
                    for (reference, score) in bank.iter().zip(&mut scores) {
                        *score = score.max(similarity(&points, &reference.detail));
                    }
                }
            }
        }
    }
    let (index, best) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let clear = scores
        .iter()
        .enumerate()
        .all(|(i, s)| i == index || best - s >= 0.09);
    (*best >= 0.67 && clear).then(|| bank[index].id.clone())
}
