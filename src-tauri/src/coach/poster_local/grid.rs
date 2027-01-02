//! Find an offset hex lattice from the empty cells. Portraits, labels and
//! equipment can obscure any of its four rows. No poster layout is assumed.
use image::RgbImage;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub(super) struct Grid {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Clone, Copy)]
struct Cell {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    error: f32,
}

// Both solid tiles over artwork and thin outlines on a dark panel enclose
// relatively flat regions. Mark pixels away from edges at a single scale.
fn cells(gray: &[u8], width: usize, height: usize, tolerance: u8) -> Vec<Cell> {
    let mut flat = vec![false; gray.len()];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let i = y * width + x;
            let (mut lo, mut hi) = (255, 0);
            for j in [i - width, i, i + width] {
                lo = lo.min(gray[j - 1]).min(gray[j]).min(gray[j + 1]);
                hi = hi.max(gray[j - 1]).max(gray[j]).max(gray[j + 1]);
            }
            flat[i] = hi - lo <= tolerance;
        }
    }

    let mut queue = VecDeque::new();
    let mut spans = vec![0usize; height];
    let mut out = Vec::new();
    for seed in 0..flat.len() {
        if !flat[seed] {
            continue;
        }
        let (mut left, mut right, top) = (width, 0, seed / width);
        let mut bottom = top;
        let mut area = 0;
        flat[seed] = false;
        queue.push_back(seed);
        while let Some(i) = queue.pop_front() {
            let (x, y) = (i % width, i / width);
            left = left.min(x);
            right = right.max(x);
            bottom = bottom.max(y);
            spans[y] += 1;
            area += 1;
            // The unmarked one-pixel border is a sentinel on all four sides.
            for n in [i - 1, i + 1, i - width, i + width] {
                if flat[n] {
                    flat[n] = false;
                    queue.push_back(n);
                }
            }
        }
        let w = (right + 1 - left) as f32;
        let h = (bottom + 1 - top) as f32;
        let rows = &mut spans[top..=bottom];
        if w >= 10.0
            && w * 5.0 <= width as f32
            // Cropped outer columns can still look hexagonal, with a centre
            // biased inward. Let the full columns determine horizontal pitch.
            && left > 1 && right + 2 < width
            && (0.72..=1.04).contains(&(w / h))
            && (0.59..=0.86).contains(&(area as f32 / (w * h)))
        {
            // In a point-up hexagon the middle half has constant width, with
            // a linear taper to the top and bottom vertices. Reject circles
            // and rectangular panels before looking for repeated spacing.
            let error = rows
                .iter()
                .enumerate()
                .map(|(j, &count)| {
                    let t = (j as f32 + 0.5) / h;
                    (count as f32 / w - (4.0 * t.min(1.0 - t)).min(1.0)).abs()
                })
                .sum::<f32>()
                / h;
            // A one-pixel JPEG ripple is a much larger fraction of a small hex.
            if error < 0.09 + 0.65 / w {
                out.push(Cell {
                    x: left as f32 + w * 0.5,
                    y: top as f32 + h * 0.5,
                    w,
                    h,
                    error,
                });
            }
        }
        rows.fill(0);
    }
    // Bound the lattice search even for unusually busy artwork.
    out.sort_unstable_by(|a, b| a.error.total_cmp(&b.error));
    out.truncate(128);
    out
}

// Fit centre = origin + index * pitch independently along both axes.
#[derive(Default)]
struct Axis {
    index: f32,
    centre: f32,
    square: f32,
    product: f32,
}
impl Axis {
    fn add(&mut self, index: f32, centre: f32) {
        self.index += index;
        self.centre += centre;
        self.square += index * index;
        self.product += index * centre;
    }
    fn solve(self, n: f32) -> (f32, f32) {
        let pitch = (n * self.product - self.index * self.centre)
            / (n * self.square - self.index * self.index);
        ((self.centre - pitch * self.index) / n, pitch)
    }
}

#[derive(Clone, Copy)]
struct Fit {
    grid: Grid,
    seen: u32,
}

impl Fit {
    const LEFT: u32 = 1 | (1 << 7) | (1 << 14) | (1 << 21);
    const RIGHT: u32 = Self::LEFT << 6;

    fn count(self) -> u32 {
        self.seen.count_ones()
    }

    fn columns(self) -> bool {
        self.seen & Self::LEFT != 0 && self.seen & Self::RIGHT != 0
    }

    fn anchored(self) -> bool {
        // At least two distinct empty cells must establish each of the
        // four borders. Avoid smoothing pitches below the item reader's
        // resolution, where the outline can be as short as the filter.
        let top = 0b1111111;
        self.grid.dx >= 40.0
            && [top, top << 21, Self::LEFT, Self::RIGHT]
                .into_iter()
                .all(|edge| (self.seen & edge).count_ones() >= 2)
    }
}

impl Grid {
    fn inside(self, width: f32, height: f32) -> bool {
        self.x >= 0.0
            && self.y >= 0.0
            && self.x + 6.5 * self.dx < width
            && self.y + 3.0 * self.dy < height
    }

    fn fit(self, cells: &[Cell]) -> Option<Fit> {
        let (mut rows, mut cols) = (0u8, 0u8);
        let mut seen = 0u32;
        let (mut x, mut y) = (Axis::default(), Axis::default());
        for cell in cells {
            let v = (cell.y - self.y) / self.dy;
            let r = v.round() as i32;
            if !(0..4).contains(&r) || (v - r as f32).abs() > 0.14 {
                continue;
            }
            let offset = (r % 2) as f32 * 0.5;
            let u = (cell.x - self.x) / self.dx - offset;
            let c = u.round() as i32;
            if !(0..7).contains(&c) || (u - c as f32).abs() > 0.14 {
                continue;
            }
            let bit = 1 << (7 * r + c);
            if seen & bit != 0 {
                continue;
            }
            seen |= bit;
            rows |= 1 << r;
            cols |= 1 << c;
            x.add(c as f32 + offset, cell.x);
            y.add(r as f32, cell.y);
        }
        let n = seen.count_ones();
        if n < 8 || rows.count_ones() < 3 || cols.count_ones() < 4 {
            return None;
        }
        let (x, dx) = x.solve(n as f32);
        let (y, dy) = y.solve(n as f32);
        Some(Fit {
            seen,
            grid: Self { x, y, dx, dy },
        })
    }

    fn near(self, other: Self, offset: f32) -> bool {
        (self.x - other.x).abs() < self.dx * offset
            && (self.y - other.y).abs() < self.dy * offset
            && (self.dx - other.dx).abs() < self.dx * 0.05
            && (self.dy - other.dy).abs() < self.dy * 0.05
    }
}

fn candidates(cells: &[Cell], width: f32, height: f32) -> Vec<Fit> {
    let mut out: Vec<Fit> = Vec::new();
    for a in cells {
        let nearby: Vec<_> = cells
            .iter()
            .copied()
            .filter(|b| {
                (b.w - a.w).abs() < a.w * 0.22
                    && (b.h - a.h).abs() < a.h * 0.22
                    && (b.x - a.x).abs() < a.w * 11.0
                    && (b.y - a.y).abs() < a.h * 4.5
            })
            .collect();
        if nearby.len() < 8 {
            continue;
        }
        let mut steps = nearby
            .iter()
            .filter_map(|b| {
                let d = (b.y - a.y).abs();
                (d > a.h * 0.69 && d < a.h * 1.32).then_some(d)
            })
            .collect::<Vec<_>>();
        if steps.is_empty() {
            continue;
        }
        steps.sort_unstable_by(f32::total_cmp);
        let dy = steps[steps.len() / 2];
        // A horizontal neighbour provides a pitch independent of the frame
        // width. Try each possible origin, including a completely filled row.
        for b in &nearby {
            let dx = b.x - a.x;
            if (b.y - a.y).abs() > a.h * 0.08
                || dx < a.w
                || dx > a.w * 1.8 + 2.0
                || !(0.66..=1.04).contains(&(dy / dx))
            {
                continue;
            }
            for r in 0..4 {
                let y = a.y - r as f32 * dy;
                for c in 0..6 {
                    let x = a.x - (c as f32 + (r % 2) as f32 * 0.5) * dx;
                    let grid = Grid { x, y, dx, dy };
                    if !grid.inside(width, height) {
                        continue;
                    }
                    let Some(fit) = grid.fit(&nearby).and_then(|f| f.grid.fit(&nearby)) else {
                        continue;
                    };
                    if !fit.grid.inside(width, height) {
                        continue;
                    }
                    if let Some(old) = out.iter_mut().find(|a| a.grid.near(fit.grid, 0.2)) {
                        if old.count() < fit.count() {
                            *old = fit;
                        }
                    } else {
                        out.push(fit);
                    }
                }
            }
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.count()));
    out
}

// A shifted grid may still match the middle, but loses a complete row or
// column. Keep close ties and independent boards for the ambiguity check.
fn shortlist(found: Vec<Fit>) -> Vec<Fit> {
    let mut accepted: Vec<Fit> = Vec::new();
    for f in found {
        if accepted.iter().any(|a| {
            a.count() > f.count() + 1
                && (a.grid.x - f.grid.x).abs() < 5.0 * a.grid.dx
                && (a.grid.y - f.grid.y).abs() < 2.5 * a.grid.dy
        }) {
            continue;
        }
        accepted.push(f);
        if accepted.len() == 12 {
            break;
        }
    }
    accepted
}

// JPEG ringing can fragment flat interiors. Apply a separable 1:2:1 filter
// to the position map only; portraits, equipment and OCR use the original.
fn denoise(gray: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut smooth = gray.to_vec();
    let row = |i: usize| gray[i - 1] as u16 + 2 * gray[i] as u16 + gray[i + 1] as u16;
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let i = y * width + x;
            let sum = row(i - width) + 2 * row(i) + row(i + width);
            smooth[i] = ((sum + 8) / 16) as u8;
        }
    }
    smooth
}

// A second, fainter lattice can be invisible at the first one's contrast.
// Only search the four strips outside the selected board's extreme centres.
// Neither pass may replace the first fit or choose between overlapping fits.
fn other_board(gray: &[u8], width: usize, height: usize, g: Grid) -> Option<Grid> {
    let right = (g.x + 6.5 * g.dx).floor() as usize;
    let bottom = (g.y + 3.0 * g.dy).floor() as usize;
    let regions = [
        (0, 0, width, g.y.ceil() as usize),
        (0, bottom, width, height),
        (0, 0, g.x.ceil() as usize, height),
        (right, 0, width, height),
    ];
    for (x, y, x2, y2) in regions {
        let (w, h) = (x2 - x, y2 - y);
        if w < 60 || h < 32 {
            continue;
        }
        let mut map = Vec::with_capacity(w * h);
        for row in gray[y * width..y2 * width].chunks_exact(width) {
            map.extend_from_slice(&row[x..x2]);
        }
        for tolerance in [4, 9] {
            if tolerance == 9 {
                map = denoise(&map, w, h);
            }
            let hex = cells(&map, w, h, tolerance);
            if hex.len() < 12 {
                continue;
            }
            let fits = candidates(&hex, w as f32, h as f32);
            if let Some(f) = fits.first().filter(|f| f.count() >= 12) {
                let b = f.grid;
                return Some(Grid {
                    x: b.x + x as f32,
                    y: b.y + y as f32,
                    ..b
                });
            }
        }
    }
    None
}

pub(super) fn detect(img: &RgbImage) -> Vec<Grid> {
    let (width, height) = (img.width() as usize, img.height() as usize);
    if width < 60 || height < 32 {
        return Vec::new();
    }
    let gray: Vec<u8> = img
        .pixels()
        .map(|p| ((p[0] as u16 + 2 * p[1] as u16 + p[2] as u16) / 4) as u8)
        .collect();
    let scan = |map: &[u8], tolerance| {
        let hex = cells(map, width, height, tolerance);
        candidates(&hex, width as f32, height as f32)
    };
    let mut best: Vec<Fit> = Vec::new();
    for tolerance in [9, 15, 4] {
        let found = scan(&gray, tolerance);
        if found.first().map(|f| f.count()) > best.first().map(|f| f.count()) {
            best = found;
        }
        if best.first().is_some_and(|f| f.count() >= 12) {
            break;
        }
    }
    let mut accepted = shortlist(best);
    if let [fit] = accepted.as_slice() {
        // A whole column may have been cropped off. Unless both outer
        // centres already meet the image edges, anchor them independently.
        let g = fit.grid;
        if (g.x > 0.5 * g.dx || g.x + 7.0 * g.dx < width as f32) && !fit.columns() {
            return vec![];
        }
    } else if accepted
        .first()
        .is_none_or(|a| accepted.iter().all(|f| f.grid.near(a.grid, 1.5)))
    {
        // Retry only absent or competing translations of one board.
        // Never discard a second board whose outlines may blur away.
        let smooth = denoise(&gray, width, height);
        let retry = shortlist(scan(&smooth, 9));
        if let [f] = retry.as_slice() {
            if f.count() >= 12
                && f.anchored()
                && accepted.first().is_none_or(|old| {
                    f.count() >= old.count() + 2
                        && accepted.iter().any(|a| a.grid.near(f.grid, 0.2))
                })
            {
                accepted = retry;
            }
        }
    }
    if let [a] = accepted.as_slice() {
        if let Some(other) = other_board(&gray, width, height, a.grid) {
            return vec![a.grid, other];
        }
    }
    accepted.into_iter().map(|f| f.grid).collect()
}

// Keep a little space around the outer hexagons so the player's selected
// crop can be checked independently. Overlapping fits are often different
// translations of ONE lattice. Offering those as separate boards would let
// a selection accidentally change the column numbers.
pub(super) fn regions(img: &RgbImage, grids: &[Grid]) -> Option<Vec<[u32; 4]>> {
    if !(2..=12).contains(&grids.len()) {
        return None;
    }
    let mut out: Vec<[u32; 4]> = Vec::with_capacity(grids.len());
    let mut grouped = [false; 12];
    for (i, g) in grids.iter().enumerate() {
        if grouped[i] {
            continue;
        }
        let (mut x, mut y, mut right, mut bottom) = (img.width(), img.height(), 0, 0);
        let mut tied = false;
        for (j, fit) in grids
            .iter()
            .enumerate()
            .skip(i)
            .filter(|(_, a)| g.near(**a, 1.2))
        {
            grouped[j] = true;
            tied |= i != j;
            x = x.min((fit.x - 0.56 * fit.dx).floor() as u32);
            y = y.min((fit.y - 0.65 * fit.dx).floor() as u32);
            right = right
                .max((fit.x + 7.06 * fit.dx).ceil() as u32)
                .min(img.width());
            bottom = bottom
                .max((fit.y + 3.0 * fit.dy + 0.65 * fit.dx).ceil() as u32)
                .min(img.height());
        }
        // A narrower panel pasted onto a wider image often has a solid
        // margin that accommodates a second fit shifted by one column.
        // Keep the union, discarding only perfectly uniform outer padding;
        // the selected crop must still pass the normal single-board check.
        if tied {
            let blank = |u| (y + 1..bottom).all(|v| img.get_pixel(u, v) == img.get_pixel(u, y));
            while right > x && blank(right - 1) {
                right -= 1;
            }
            while x < right && blank(x) {
                x += 1;
            }
        }
        if right < x + 120
            || bottom < y + 64
            || out
                .iter()
                .any(|&[a, b, w, h]| x < a + w && a < right && y < b + h && b < bottom)
        {
            return None;
        }
        out.push([x, y, right - x, bottom - y]);
    }
    out.sort_by_key(|p| (p[1], p[0]));
    (out.len() >= 2).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn draw(img: &mut RgbImage, grid: Grid, rows: usize, stagger: f32, outline: bool) {
        let w = 0.42 * grid.dx;
        let h = w * 2.0 / 3.0f32.sqrt();
        for r in 0..rows {
            for c in 0..7 {
                if matches!(7 * r + c, 1 | 2 | 4 | 5 | 12 | 19 | 21 | 23 | 24 | 27) {
                    continue;
                }
                let cx = grid.x + (c as f32 + stagger * (r % 2) as f32) * grid.dx;
                let cy = grid.y + r as f32 * grid.dy;
                for y in (cy - h) as u32..((cy + h).ceil() as u32).min(img.height()) {
                    for x in (cx - w) as u32..((cx + w).ceil() as u32).min(img.width()) {
                        let u = (x as f32 + 0.5 - cx).abs() / w;
                        let v = (y as f32 + 0.5 - cy).abs() / h;
                        let edge = u.max(v + 0.5 * u);
                        if edge <= 1.0 {
                            let shade = if outline && edge > 1.0 - 1.0 / w {
                                72
                            } else {
                                42
                            };
                            img.put_pixel(x, y, Rgb([shade; 3]));
                        }
                    }
                }
            }
        }
    }

    fn close(g: Grid, expected: Grid) -> bool {
        [0., 6.5]
            .into_iter()
            .all(|c| (g.x - expected.x + c * (g.dx - expected.dx)).abs() < 0.05 * expected.dx)
            && [0., 3.]
                .into_iter()
                .all(|r| (g.y - expected.y + r * (g.dy - expected.dy)).abs() < 0.05 * expected.dx)
    }

    #[test]
    fn finds_offset_stagger_and_scale_without_a_poster_template() {
        for (x, y, dx, outline) in [
            (12., 32., 31., false),
            (165., 82., 64., true),
            (111., 73., 89., false),
        ] {
            let g = Grid {
                x,
                y,
                dx,
                dy: dx * 0.86,
            };
            let mut img = RgbImage::from_fn(800, 360, |i, j| {
                let v = if outline {
                    36
                } else {
                    (((i * 43) ^ (j * 57)) % 191 + 64) as u8
                };
                Rgb([v; 3])
            });
            draw(&mut img, g, 4, if outline { 0.45 } else { 0.5 }, outline);
            let found = detect(&img);
            assert!(
                found.first().is_some_and(|a| close(*a, g)),
                "{g:?}: {found:?}"
            );
        }
    }

    #[test]
    fn jpeg_ringing_requires_outer_edges_before_recovering_a_unique_board() {
        let grid = Grid {
            x: 82.0,
            y: 65.0,
            dx: 52.0,
            dy: 45.0,
        };
        let mut img = RgbImage::from_pixel(500, 260, Rgb([19; 3]));
        draw(&mut img, grid, 4, 0.5, true);
        for p in img.pixels_mut() {
            if p[0] == 72 {
                *p = Rgb([180; 3]);
            }
        }
        let mut encoded = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 60)
            .encode_image(&img)
            .unwrap();
        let compressed = image::load_from_memory(&encoded).unwrap().to_rgb8();
        let found = detect(&compressed);
        assert!(
            matches!(found.as_slice(), [g] if close(*g,grid)),
            "{found:?}"
        );
    }

    #[test]
    fn crop_must_not_renumber_six_columns_or_break_a_tie() {
        let mut img = RgbImage::from_pixel(590, 280, Rgb([21; 3]));
        let grid = Grid {
            x: 82.,
            y: 65.,
            dx: 54.,
            dy: 46.,
        };
        draw(&mut img, grid, 4, 0.5, true);
        let clipped = image::imageops::crop_imm(&img, 109, 0, 481, 280).to_image();
        assert_ne!(detect(&clipped).len(), 1);
        for y in 0..img.height() {
            for x in 0..135 {
                img.put_pixel(x, y, Rgb([21; 3]));
            }
        }
        assert_ne!(detect(&img).len(), 1);
    }

    #[test]
    fn keeps_separate_boards_but_rejects_regular_icons_and_two_rows() {
        let a = Grid {
            x: 52.,
            y: 81.,
            dx: 55.,
            dy: 45.,
        };
        let b = Grid {
            x: 160.,
            y: 322.,
            dx: 38.,
            dy: 33.,
        };
        let blank = RgbImage::from_pixel(600, 540, Rgb([25; 3]));
        for (rows, stagger) in [(2, 0.5), (4, 0.)] {
            let mut img = blank.clone();
            draw(&mut img, a, rows, stagger, false);
            assert!(detect(&img).is_empty());
        }
        assert!(detect(&RgbImage::new(0, 0)).is_empty());
        let mut img = blank;
        draw(&mut img, a, 4, 0.5, false);
        draw(&mut img, b, 4, 0.5, true);
        let found = detect(&img);
        assert!(found.len() <= 12);
        for g in [a, b] {
            assert!(found.iter().any(|a| close(*a, g)), "{g:?}: {found:?}");
        }
    }

    #[test]
    fn disjoint_boards_offer_independent_crops_even_with_different_contrast() {
        let a = Grid {
            x: 52.,
            y: 81.,
            dx: 55.,
            dy: 45.,
        };
        let b = Grid {
            x: 160.,
            y: 322.,
            dx: 38.,
            dy: 33.,
        };
        let side = Grid {
            x: 492.,
            y: 112.,
            ..b
        };
        for (faint, bright) in [(b, a), (a, b), (a, side), (side, a)] {
            let mut img = RgbImage::from_pixel(800, 540, Rgb([25; 3]));
            draw(&mut img, faint, 4, 0.5, false);
            for p in img.pixels_mut() {
                if p[0] == 42 {
                    *p = Rgb([32; 3]);
                }
            }
            draw(&mut img, bright, 4, 0.5, false);
            let found = detect(&img);
            assert!(
                matches!(found.as_slice(), [first, second] if close(*first, bright) && close(*second, faint)),
                "{found:?}"
            );
            assert!(regions(&img, &[a, Grid { x: a.x + a.dx, ..a }]).is_none());
            // A shifted alternative in one panel must not be offered as a
            // third board or disqualify an unrelated second panel.
            if bright.y == b.y || faint.y == b.y {
                let grouped = regions(&img, &[a, b, Grid { x: b.x + b.dx, ..b }]).unwrap();
                assert_eq!(grouped.len(), 2);
            }
            let boxes = regions(&img, &found).unwrap();
            assert_eq!(boxes.len(), 2);
            for [x, y, w, h] in boxes {
                let crop = image::imageops::crop_imm(&img, x, y, w, h).to_image();
                let board = detect(&crop);
                assert!(
                    matches!(board.as_slice(), [g] if found.iter().any(|original|
                        close(Grid{x:g.x + x as f32, y:g.y + y as f32,..*g}, *original)
                    )),
                    "{board:?}"
                );
            }
        }
    }
}
