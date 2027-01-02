//! Match local season portraits under small crop, scale and pan changes.
//! Compare many small patches rather than reading the text across a face.
//! Only the two strongest distinct IDs participate in the acceptance gate.
use crate::data::{list, valid_id};
use image::{imageops, RgbImage};
use serde_json::Value;
use std::path::Path;

const SIDE: i32 = 96;
const RGB: usize = 3;
const CLIP: u32 = 135;
const FULL: u32 = CLIP * CLIP;

type Pixel = [u8; RGB];
struct Ref {
    id: String,
    pixels: Vec<Pixel>,
}
struct Sample {
    x: f32,
    y: f32,
    weight: u32,
}
pub(super) struct Bank {
    references: Vec<Ref>,
    samples: Vec<Sample>,
    warps: Vec<Vec<u16>>,
}

pub(super) enum Hit {
    Empty,
    Unknown,
    NeedsName(String),
    Card(String),
}

impl Bank {
    pub fn load(db: &Value, dir: &Path) -> Option<Self> {
        let set = db["set"].as_u64().filter(|s| (1..=999).contains(s))?;
        let heroes = list(&db["heroes"]);
        let mut references = Vec::new();
        for hero in heroes {
            let Some(id) = hero["id"].as_str().filter(|s| valid_id(s)) else {
                continue;
            };
            let Ok(tile) = image::open(dir.join(format!("{set}-h{id}.png"))) else {
                continue;
            };
            let image = tile
                .resize_exact(SIDE as u32, SIDE as u32, imageops::FilterType::Triangle)
                .to_rgb8();
            references.push(Ref {
                id: id.to_owned(),
                pixels: image.pixels().map(|p| p.0).collect(),
            });
        }
        if references.len() < 3 || references.len() * 5 < heroes.len() * 4 {
            return None;
        }
        Some(Self::new(references))
    }
    fn new(references: Vec<Ref>) -> Self {
        let mut samples = Vec::new();
        // A name or a star badge can hide the central band of a portrait.
        // Keep more support on either side and stay clear of the hex border.
        for iy in -5i32..=5 {
            for ix in -5i32..=5 {
                let x = ix as f32 * 0.055;
                let y = iy as f32 * 0.054;
                if y.abs() + x.abs() * 0.58 > 0.375 {
                    continue;
                }
                let weight = if (0..=2).contains(&iy) || ix.abs() <= 2 && iy < 0 {
                    1
                } else {
                    5
                };
                samples.push(Sample { x, y, weight });
            }
        }
        // Reuse the sampling offsets across cards and across all 28 positions.
        let mut warps = Vec::new();
        // The catalogue can be a tight face crop even when a guide uses
        // the whole portrait. Keep the same confidence and runner-up gates.
        for size in (45..=130).step_by(5) {
            for ix in -4..=4 {
                for iy in -2..=10 {
                    let coord = |v: f32, offset: i32| {
                        let t = (0.5 + (v + offset as f32 * 0.033) / (size as f32 * 0.01))
                            * SIDE as f32;
                        t.floor() as i32
                    };
                    warps.push(
                        samples
                            .iter()
                            .map(|p| {
                                let (x, y) = (coord(p.x, ix), coord(p.y, iy));
                                (y.clamp(0, SIDE - 1) * SIDE + x.clamp(0, SIDE - 1)) as u16
                            })
                            .collect(),
                    );
                }
            }
        }
        Self {
            references,
            samples,
            warps,
        }
    }

    pub fn read(&self, img: &RgbImage, x: f32, y: f32, dx: f32) -> Hit {
        let mut points = Vec::with_capacity(self.samples.len());
        let mut sum = 0;
        let mut sum2 = 0;
        for p in &self.samples {
            let u = x + p.x * dx;
            let v = y + p.y * dx;
            if u < 0.0 || v < 0.0 || u >= img.width() as f32 || v >= img.height() as f32 {
                return Hit::Unknown;
            }
            let px = img.get_pixel(u as u32, v as u32).0;
            let gray = (px[0] as u32 + 2 * px[1] as u32 + px[2] as u32) / 4;
            sum += gray;
            sum2 += gray * gray;
            points.push((px, p.weight));
        }
        let count = points.len() as u32;
        if count * sum2 - sum * sum < 9 * 9 * count * count {
            return Hit::Empty;
        }
        let total = points.iter().map(|p| p.1).sum::<u32>() * FULL;
        let (mut best, mut second, mut id) = (0, 0, "");
        for face in &self.references {
            let mut high = 0;
            for offsets in &self.warps {
                let mut score = 0;
                for (&(a, w), &index) in points.iter().zip(offsets) {
                    let b = face.pixels[index as usize];
                    let diff = a[0].abs_diff(b[0]) as u32
                        + a[1].abs_diff(b[1]) as u32
                        + a[2].abs_diff(b[2]) as u32;
                    let closeness = CLIP.saturating_sub(diff);
                    score += w * closeness * closeness;
                }
                high = high.max(score);
            }
            if high > best {
                second = best;
                best = high;
                id = &face.id
            } else {
                second = second.max(high)
            }
        }
        let score = best as f32 / total as f32;
        let margin = (best - second) as f32 / total as f32;
        // A weak top match requires a second source. A full name that disagrees
        // with the face must never override it or introduce another card.
        if score >= 0.21 && margin >= 0.075 && margin >= score * 0.22 {
            Hit::Card(id.to_owned())
        } else if score >= 0.12 && margin >= 0.015 {
            Hit::NeedsName(id.to_owned())
        } else {
            Hit::Unknown
        }
    }
}
