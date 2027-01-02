//! A card's nameplate can veto a conflicting title. It cannot supply an ID.
use super::{name_region, readouts::rgb, Pixels, Rail};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::reader) struct Palette {
    prices: BTreeMap<String, u8>,
    colors: Option<&'static BTreeMap<u8, [u8; 3]>>,
}

impl Palette {
    pub(in crate::reader) fn from_db(db: &Value) -> Self {
        let colors = crate::season_rules::get(db).map(|r| &r.pc_shop_colors);
        let prices = crate::data::list(&db["heroes"])
            .iter()
            .filter_map(|row| {
                let price = u8::try_from(row["price"].as_u64()?).ok()?;
                Some((row["id"].as_str()?.to_owned(), price))
            })
            .collect();
        Self { prices, colors }
    }

    pub(in crate::reader) fn confirms(&self, id: &str, observed: Option<u8>) -> Option<bool> {
        let price = self.prices.get(id)?;
        self.colors?.get(price)?;
        Some(*price == observed?)
    }

    fn price(&self, sample: [u8; 3]) -> Option<u8> {
        // Require an unambiguous colour well inside one measured band.
        let mut matches = self
            .colors?
            .iter()
            .filter(|(_, key)| key.iter().zip(sample).all(|(&v, c)| v.abs_diff(c) <= 23));
        let (&first, _) = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    // A failed title can ask for evidence closer to the text. Do not
    // slide across the whole card or vote past a conflicting panel.
    pub(in crate::reader) fn beside_title(
        &self,
        b: &Pixels,
        area: super::Region,
        right: usize,
    ) -> Option<u8> {
        self.sample(b, area, right, &[9, 18, 30])
    }

    pub(in crate::reader) fn read(
        &self,
        b: &Pixels,
        rail: Rail,
        slot: usize,
        band: bool,
    ) -> Option<u8> {
        self.sample(b, name_region(true, Some(rail), slot, band), 0, &[9])
    }

    fn sample(
        &self,
        b: &Pixels,
        area: super::Region,
        right: usize,
        insets: &[usize],
    ) -> Option<u8> {
        if self.colors?.is_empty() || !(1280..=1920).contains(&b.width) {
            return None;
        }
        let (x, y, w, h) = area.bounds(b);
        // Each inset tests nine pixels to the right of the text. One must
        // yield eight votes. A conflicting price anywhere vetoes the read.
        let mut seen = None;
        let mut confirmed = false;
        for &last in insets {
            let mut hits = 0;
            for dx in [last - 6, last - 3, last] {
                let u = (x + w).checked_sub(b.width * dx / 1000)?;
                if u <= right + b.width / 500 {
                    break;
                }
                for v in [h / 3, h / 2, 2 * h / 3] {
                    if let Some(p) = self.price(rgb(b, u, y + v)) {
                        if seen.is_some_and(|value| value != p) {
                            return None;
                        }
                        hits += 1;
                        seen = Some(p);
                    }
                }
            }
            confirmed |= hits >= 8;
        }
        seen.filter(|_| confirmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn panel_is_season_scoped_and_never_resolves_a_missing_price() {
        let mut db =
            json!({"set":19,"heroes":[{"id":"51","price":5},{"id":"77","price":7},{"id":"93"}]});
        let palette = Palette::from_db(&db);
        assert_eq!(palette.price([154, 110, 14]), Some(5));
        assert_eq!(palette.confirms("51", Some(5)), Some(true));
        assert_eq!(palette.confirms("77", Some(5)), Some(false));
        assert_eq!(palette.confirms("93", Some(5)), None);
        assert_eq!(palette.confirms("51", None), None);
        assert_eq!(palette.price([128, 128, 128]), None);
        db["set"] = json!(20);
        let other = Palette::from_db(&db);
        assert_eq!(other.price([154, 110, 14]), None);
        assert_eq!(other.confirms("51", Some(5)), None);
    }

    #[test]
    fn a_mixed_nameplate_or_neighbour_cannot_confirm_a_price() {
        let palette = Palette::from_db(&json!({"set":19,"heroes":[]}));
        let rail = Rail {
            top: 614,
            edge: 853,
            clipped: None,
            centers: [350, 457, 564, 671, 778],
        };
        let (width, height) = (1280, 195);
        let stride = width * 4 + 32;
        let mut data = vec![0u8; stride * height];
        let sample = |data: &[u8], slot| {
            palette.read(
                &Pixels {
                    data,
                    width,
                    height,
                    stride,
                    bgra: true,
                },
                rail,
                slot,
                true,
            )
        };
        let (x, y, w, h) = name_region(true, Some(rail), 1, true).bounds(&Pixels {
            data: &data,
            width,
            height,
            stride,
            bgra: true,
        });
        assert_eq!(sample(&data, 1), None);
        for v in y..y + h {
            for u in x..x + w {
                let p = v * stride + u * 4;
                data[p..p + 3].copy_from_slice(&[12, 105, 143]);
            }
        }
        assert_eq!(sample(&data, 0), None);
        assert_eq!(sample(&data, 1), Some(5));
        assert_eq!(sample(&data, 2), None);
        let near = |bytes: &[u8], right| {
            palette.beside_title(
                &Pixels {
                    data: bytes,
                    width,
                    height,
                    stride,
                    bgra: true,
                },
                name_region(true, Some(rail), 1, true),
                right,
            )
        };
        assert_eq!(near(&data, x + 24), Some(5));
        assert_eq!(near(&data, x + w - 2), None);
        // A uniformly masked far edge still leaves a distinct panel near
        // the text. A contradictory pixel in either sample vetoes it.
        let mut masked = data.clone();
        for v in y..y + h {
            let p = v * stride;
            masked[p + (x + w - 16) * 4..p + (x + w) * 4].fill(0);
        }
        assert_eq!(sample(&masked, 1), None);
        assert_eq!(near(&masked, x + 24), Some(5));
        let adjacent = (y + h / 2) * stride + (x + w - width * 24 / 1000) * 4;
        masked[adjacent..adjacent + 3].copy_from_slice(&[89, 0, 99]);
        assert_eq!(near(&masked, x + 24), None);
        let pt = (y + h / 2) * stride + (x + w - width * 3 / 1000) * 4;
        data[pt..pt + 3].copy_from_slice(&[89, 0, 99]);
        assert_eq!(near(&data, x + 24), None);
        assert_eq!(sample(&data, 1), None);
    }
}
