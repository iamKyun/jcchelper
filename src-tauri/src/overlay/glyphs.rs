//! Small, seasonal-data-independent cutouts shared by the pinned coach and
//! the click-through field. Atlas cells are in reading order, four per row.
use super::{canvas::bitmap, Canvas};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::OnceLock};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(super) enum Glyph {
    Up,
    Down,
    Back,
    Keep,
    Move,
    Augment,
    Buy,
    Carry,
    Coin,
    Level,
    Roll,
    Stop,
    Guard,
    Wait,
    Save,
    Equip,
    // These three repeat existing app actions. Reuse the same illustrations.
    Next,
    Unlock,
    Sell,
    // These silhouette the shop slot. Preserve the width of the wings.
    Gem,
    ShopCrown,
}

const CELL: u32 = 96;
const LIMIT: usize = 48;
struct Tile {
    glyph: Glyph,
    size: u32,
    image: Rc<Pixmap>,
}
thread_local! {
    static TILES: RefCell<VecDeque<Tile>> = const { RefCell::new(VecDeque::new()) };
}

impl Glyph {
    fn source(self) -> Option<image::RgbaImage> {
        let decode = |png: &[u8]| {
            image::load_from_memory_with_format(png, image::ImageFormat::Png)
                .ok()
                .map(|img| img.into_rgba8())
        };
        match self {
            Self::Next => decode(include_bytes!("../../../ui/icons/back.png"))
                .map(|img| image::imageops::flip_horizontal(&img)),
            Self::Gem => decode(include_bytes!("../../assets/overlay/shop-gem.png")),
            Self::ShopCrown => decode(include_bytes!("../../assets/overlay/shop-crown.png")),
            Self::Unlock => decode(include_bytes!("../../../ui/icons/unlock.png")),
            Self::Sell => decode(include_bytes!("../../../ui/icons/coins.png")),
            _ => {
                static ATLAS: OnceLock<Option<image::RgbaImage>> = OnceLock::new();
                let atlas = ATLAS
                    .get_or_init(|| {
                        decode(include_bytes!("../../assets/overlay/actions.png"))
                            .filter(|img| img.dimensions() == (4 * CELL, 4 * CELL))
                    })
                    .as_ref()?;
                let slot = self as u32;
                Some(
                    image::imageops::crop_imm(atlas, slot % 4 * CELL, slot / 4 * CELL, CELL, CELL)
                        .to_image(),
                )
            }
        }
    }
    fn scaled(self, height: f32) -> Option<Rc<Pixmap>> {
        let size = (height.round() as u32).clamp(7, CELL);
        TILES.with(|tiles| {
            let mut cache = tiles.borrow_mut();
            if let Some(tile) = cache
                .iter()
                .rev()
                .find(|t| t.glyph == self && t.size == size)
            {
                return Some(tile.image.clone());
            }
            let source = self.source()?;
            let width = match self {
                Self::Gem | Self::ShopCrown => {
                    (source.width() * size + source.height() / 2) / source.height()
                }
                _ => size,
            };
            let image = Rc::new(bitmap(source, width, size)?);
            if cache.len() >= LIMIT {
                cache.pop_front();
            }
            cache.push_back(Tile {
                glyph: self,
                size,
                image: image.clone(),
            });
            Some(image)
        })
    }

    pub(super) fn draw(self, canvas: &mut Canvas, x: f32, y: f32, height: f32) {
        if let Some(tile) = self.scaled(height) {
            canvas.blit(
                &tile,
                x - tile.width() as f32 / 2.,
                y - tile.height() as f32 / 2.,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn action_sheet_has_no_opaque_background_or_chroma_key_fringe() {
        let atlas = image::load_from_memory(include_bytes!("../../assets/overlay/actions.png"))
            .unwrap()
            .into_rgba8();
        assert_eq!(atlas.dimensions(), (CELL * 4, CELL * 4));
        for (x, y, px) in atlas.enumerate_pixels() {
            let [r, g, b, a] = px.0;
            assert!(
                a <= 30 || g >= 70 || r <= 170 || b <= 170,
                "pink edge at {x},{y}"
            );
            if x % CELL == 0 || y % CELL == 0 {
                assert_eq!(a, 0, "joined sprites at {x},{y}");
            }
        }
    }

    #[test]
    fn illustrated_actions_remain_distinct_at_small_window_sizes() {
        use Glyph::*;
        for size in [9., 13., 18., 22., 30., 52.] {
            let mut images = Vec::<Rc<Pixmap>>::new();
            for glyph in [
                Up, Down, Back, Keep, Move, Augment, Buy, Carry, Coin, Level, Roll, Stop, Guard,
                Wait, Save, Equip, Next, Unlock, Sell, Gem, ShopCrown,
            ] {
                let tile = glyph.scaled(size).unwrap();
                assert!(Rc::ptr_eq(&tile, &glyph.scaled(size).unwrap()));
                assert_eq!(tile.height(), size as u32);
                if matches!(glyph, Gem | ShopCrown) {
                    assert!(tile.width() > tile.height());
                } else {
                    assert_eq!(tile.width(), tile.height());
                }
                assert!(
                    tile.pixels().iter().filter(|p| p.alpha() > 150).count() >= 10,
                    "{glyph:?}"
                );
                assert!(tile.pixels()[0].alpha() < 80, "{glyph:?}");
                assert!(
                    images.iter().all(|other| other.data() != tile.data()),
                    "{glyph:?}"
                );
                images.push(tile);
            }
        }
        TILES.with(|tiles| assert_eq!(tiles.borrow().len(), LIMIT));
    }
}
