//! Separation of an open book spread into two page outlines.
//!
//! The method follows the binding step of Adobe's book publication (see
//! `docs/research/scanner-public-research.md`, "A separate outline for each
//! page") without the learned edge maps:
//!
//! 1. Find the outline of the whole spread with [`detect`]. A spread is
//!    wider than it is tall, so outlines with a portrait shape are skipped.
//!    When no outline is found, the whole frame is the spread; this keeps a
//!    book whose outer edges are clipped by the frame.
//! 2. Sample the spread onto a rectified grid, so the binding is near
//!    vertical whatever the camera angle.
//! 3. On each grid row, measure a valley at several widths: the centre box
//!    must be darker (or brighter) than both side boxes. A step edge, such as
//!    the edge of a picture, has no valley.
//! 4. Score each straight line from the top edge to the bottom edge. The
//!    score is a low quantile of the row responses, so the line must respond
//!    on most rows, not only where it crosses text. The line must also
//!    respond near the top and the bottom edges: a fold continues through
//!    the page margins, but a gap between text columns stops at the margins.
//! 5. Lines far from the centre or with a large tilt lose score. The best
//!    line must pass a threshold, else there is no spread.
//!
//! The two pages share the two binding endpoints, so the pages together
//! cover the full spread and no content between them is lost.

use image::GrayImage;
use scanner_core::num::{f32_to_u32, u32_to_f32, u32_to_usize, usize_to_f32};
use scanner_core::{ImageView, Point, Quadrilateral, ScannerError};

use crate::detect::{DetectionOptions, clamp_to_frame, detect};
use crate::downscale::downscale_gray;

/// Longest side of the analysis frame, in pixels.
const ANALYSIS_SIZE: u32 = DetectionOptions::DEFAULT_ANALYSIS_SIZE;

/// Columns of the rectified spread grid.
const GRID_W: usize = 192;
/// Rows of the rectified spread grid.
const GRID_H: usize = 128;
/// Samples per grid cell along each axis.
const SUPERSAMPLE: u8 = 3;

/// Half widths of the valley boxes, in grid columns (about 0.5 % to 4.4 % of
/// the spread width each).
const HALF_WIDTHS: [usize; 5] = [1, 2, 3, 5, 8];

/// Lowest and highest binding centre, as fractions of the spread width.
const CENTRE_RANGE: (f32, f32) = (0.25, 0.75);
/// Largest horizontal shift between the top and bottom binding endpoints,
/// as a fraction of the spread width.
const MAX_TILT: f32 = 0.12;
/// Search step of the coarse pass, in grid columns.
const COARSE_STEP: usize = 2;

/// Smallest width-to-height ratio of a spread outline. A single page is
/// about 0.7; the narrowest common spread is about 1.2.
const MIN_SPREAD_ASPECT: f32 = 0.95;

/// Row quantile that gives the line score. At 0.3, 70 % of the rows must
/// respond at least as much as the score.
const ROW_QUANTILE: f32 = 0.3;
/// Rows at each end that must also show the fold, as a fraction of the height.
const END_ROWS: f32 = 1.0 / 6.0;
/// Median response in each end band, relative to the threshold.
const END_FRACTION: f32 = 0.5;

/// Gray levels a dark binding valley must reach.
const DARK_THRESHOLD: f32 = 6.0;
/// Gray levels a bright binding line must reach. This is higher because a
/// bright gap between text columns looks like a bright line.
const BRIGHT_THRESHOLD: f32 = 10.0;

/// Score loss of a binding at the end of [`CENTRE_RANGE`].
const OFF_CENTRE_PENALTY: f32 = 0.4;
/// Score loss of a binding with a tilt of [`MAX_TILT`].
const TILT_PENALTY: f32 = 0.3;

/// A portrait candidate with this confidence is a single page. Then the
/// whole frame is not searched for a spread.
const SINGLE_PAGE_CONFIDENCE: f32 = 0.6;
/// Smallest area of each page, as a fraction of the spread area.
const MIN_PAGE_SHARE: f32 = 0.2;

/// Finds an open book spread in `image` and returns its left and right pages.
///
/// Both pages share the binding endpoints: the top-right and bottom-right
/// corners of the left page are the top-left and bottom-left corners of the
/// right page. Corners are in the coordinates of `image`.
///
/// Returns `None` when there is no spread: a single page, no clear dark or
/// bright binding line, or a binding near the outer edges.
///
/// # Errors
///
/// Returns a [`ScannerError`] if the image cannot be analysed.
pub fn detect_book(image: &ImageView<'_>) -> Result<Option<[Quadrilateral; 2]>, ScannerError> {
    let candidates = detect(image, &DetectionOptions::default())?;
    let frame = downscale_gray(image, ANALYSIS_SIZE)?;
    let scale = u32_to_f32(frame.factor);
    let (width, height) = (u32_to_f32(image.width()), u32_to_f32(image.height()));

    let mut outlines: Vec<Quadrilateral> = candidates
        .iter()
        .filter(|c| aspect(&c.corners) >= MIN_SPREAD_ASPECT)
        .map(|c| c.corners)
        .collect();
    let single_page = candidates
        .iter()
        .any(|c| aspect(&c.corners) < MIN_SPREAD_ASPECT && c.confidence >= SINGLE_PAGE_CONFIDENCE);
    let full = Quadrilateral::full_frame(width, height);
    if !single_page && aspect(&full) >= MIN_SPREAD_ASPECT {
        outlines.push(full);
    }

    for outer in outlines {
        let grid = rectify(&frame.image, &outer.scaled(1.0 / scale, 1.0 / scale));
        if let Some(spine) = find_spine(&grid)
            && let Some(pages) = split(&outer, spine, width, height)
        {
            return Ok(Some(pages));
        }
    }
    Ok(None)
}

/// Returns the mean width of `quad` divided by its mean height.
fn aspect(quad: &Quadrilateral) -> f32 {
    let across =
        quad.top_left.distance(quad.top_right) + quad.bottom_left.distance(quad.bottom_right);
    let down =
        quad.top_left.distance(quad.bottom_left) + quad.top_right.distance(quad.bottom_right);
    if down > 0.0 { across / down } else { 0.0 }
}

/// Maps `(u, v)` in the unit square to the quadrilateral with bilinear weights.
///
/// A line of constant `u` maps to a straight segment from the top side to
/// the bottom side.
fn bilinear(quad: &Quadrilateral, u: f32, v: f32) -> Point {
    let top = lerp(quad.top_left, quad.top_right, u);
    let bottom = lerp(quad.bottom_left, quad.bottom_right, u);
    lerp(top, bottom, v)
}

/// Returns `a + (b - a) * t`.
fn lerp(a: Point, b: Point, t: f32) -> Point {
    Point::new((b.x - a.x).mul_add(t, a.x), (b.y - a.y).mul_add(t, a.y))
}

/// Samples the gray level at `(x, y)` with bilinear interpolation; positions
/// outside the image take the nearest edge pixel.
fn sample(image: &GrayImage, x: f32, y: f32) -> f32 {
    let max_x = u32_to_f32(image.width().saturating_sub(1));
    let max_y = u32_to_f32(image.height().saturating_sub(1));
    let (x, y) = ((x - 0.5).clamp(0.0, max_x), (y - 0.5).clamp(0.0, max_y));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |px: f32, py: f32| {
        image
            .get_pixel_checked(f32_to_u32(px.min(max_x)), f32_to_u32(py.min(max_y)))
            .map_or(0.0, |p| f32::from(p.0[0]))
    };
    let top = (at(x0 + 1.0, y0) - at(x0, y0)).mul_add(fx, at(x0, y0));
    let bottom = (at(x0 + 1.0, y0 + 1.0) - at(x0, y0 + 1.0)).mul_add(fx, at(x0, y0 + 1.0));
    (bottom - top).mul_add(fy, top)
}

/// Resamples the spread `outer` (in `image` coordinates) onto a
/// `GRID_W` x `GRID_H` grid, row by row.
fn rectify(image: &GrayImage, outer: &Quadrilateral) -> Vec<f32> {
    let n = f32::from(SUPERSAMPLE);
    let (gw, gh) = (usize_to_f32(GRID_W), usize_to_f32(GRID_H));
    let mut grid = Vec::with_capacity(GRID_W.saturating_mul(GRID_H));
    for gy in 0..GRID_H {
        for gx in 0..GRID_W {
            let mut sum = 0.0;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let u = (usize_to_f32(gx) + (f32::from(sx) + 0.5) / n) / gw;
                    let v = (usize_to_f32(gy) + (f32::from(sy) + 0.5) / n) / gh;
                    let p = bilinear(outer, u, v);
                    sum += sample(image, p.x, p.y);
                }
            }
            grid.push(sum / (n * n));
        }
    }
    grid
}

/// Valley responses of one box width and one polarity, row by row.
#[derive(Debug)]
struct ResponseMap {
    /// `GRID_W` x `GRID_H` responses in gray levels; 0 where the boxes do not fit.
    values: Vec<f32>,
    /// Gray levels a binding line must reach on this map.
    threshold: f32,
}

/// Builds the dark and bright valley maps of `grid` for every box width.
fn response_maps(grid: &[f32]) -> Vec<ResponseMap> {
    let mut maps: Vec<ResponseMap> = HALF_WIDTHS
        .iter()
        .flat_map(|_| [DARK_THRESHOLD, BRIGHT_THRESHOLD])
        .map(|threshold| ResponseMap {
            values: Vec::with_capacity(grid.len()),
            threshold,
        })
        .collect();
    let mut prefix = Vec::with_capacity(GRID_W.saturating_add(1));
    for row in grid.as_chunks::<GRID_W>().0 {
        prefix.clear();
        prefix.push(0.0_f32);
        let mut total = 0.0;
        for value in row {
            total += value;
            prefix.push(total);
        }
        for ([dark_map, bright_map], &half) in
            maps.as_chunks_mut::<2>().0.iter_mut().zip(&HALF_WIDTHS)
        {
            for x in 0..GRID_W {
                let (dark, bright) = valley(&prefix, x, half).unwrap_or((0.0, 0.0));
                dark_map.values.push(dark);
                bright_map.values.push(bright);
            }
        }
    }
    maps
}

/// Compares the box `x - half ..= x + half` with the boxes of the same width
/// on each side. Returns how much darker and how much brighter the centre is
/// than both sides, or `None` if a box leaves the row.
fn valley(prefix: &[f32], x: usize, half: usize) -> Option<(f32, f32)> {
    let reach = half.checked_mul(3)?.checked_add(1)?;
    let mean = |lo: usize, hi: usize| -> Option<f32> {
        let sum = prefix.get(hi.checked_add(1)?)? - prefix.get(lo)?;
        Some(sum / usize_to_f32(hi.checked_sub(lo)?.checked_add(1)?))
    };
    let left = mean(x.checked_sub(reach)?, x.checked_sub(half.checked_add(1)?)?)?;
    let centre = mean(x.checked_sub(half)?, x.checked_add(half)?)?;
    let right = mean(x.checked_add(half)?.checked_add(1)?, x.checked_add(reach)?)?;
    Some((left.min(right) - centre, centre - left.max(right)))
}

/// A binding line in grid columns at the top and the bottom of the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spine {
    top: f32,
    bottom: f32,
}

/// Finds the best binding line in `grid`, or `None` if no line passes.
fn find_spine(grid: &[f32]) -> Option<Spine> {
    let maps = response_maps(grid);
    let mut rows = Vec::with_capacity(GRID_H);
    let gw = usize_to_f32(GRID_W);
    let lo = CENTRE_RANGE.0 * gw;
    let hi = CENTRE_RANGE.1 * gw;
    let max_shift = MAX_TILT * gw;

    let mut best: Option<(f32, Spine)> = None;
    let mut consider = |spine: Spine, best: &mut Option<(f32, Spine)>| {
        let centre = f32::midpoint(spine.top, spine.bottom);
        if !(lo..=hi).contains(&centre) || (spine.top - spine.bottom).abs() > max_shift {
            return;
        }
        let strength = maps
            .iter()
            .map(|m| line_score(m, spine, &mut rows) / m.threshold)
            .fold(0.0_f32, f32::max);
        let off = (0.5_f32.mul_add(-gw, centre).abs() / ((hi - lo) * 0.5)).min(1.0);
        let tilt = ((spine.top - spine.bottom).abs() / max_shift).min(1.0);
        let score =
            strength * OFF_CENTRE_PENALTY.mul_add(-off, 1.0) * TILT_PENALTY.mul_add(-tilt, 1.0);
        if best.is_none_or(|(s, _)| score > s) {
            *best = Some((score, spine));
        }
    };

    // Coarse pass over all lines, then every line near the best one.
    let first = f32_to_u32((lo - max_shift).max(0.0));
    let last = f32_to_u32((hi + max_shift).min(gw - 1.0));
    let columns = || (first..=last).map(u32_to_f32);
    for top in columns().step_by(COARSE_STEP) {
        for bottom in columns().step_by(COARSE_STEP) {
            consider(Spine { top, bottom }, &mut best);
        }
    }
    let (_, coarse) = best?;
    for dt in -2_i8..=2 {
        for db in -2_i8..=2 {
            let spine = Spine {
                top: coarse.top + f32::from(dt),
                bottom: coarse.bottom + f32::from(db),
            };
            consider(spine, &mut best);
        }
    }
    best.filter(|(score, _)| *score >= 1.0)
        .map(|(_, spine)| spine)
}

/// Scores `spine` on one response map, in gray levels.
///
/// The score is the [`ROW_QUANTILE`] of the row responses. It is 0 if the
/// median response in the top or bottom [`END_ROWS`] is below
/// [`END_FRACTION`] of the map threshold.
fn line_score(map: &ResponseMap, spine: Spine, rows: &mut Vec<f32>) -> f32 {
    rows.clear();
    let gh = usize_to_f32(GRID_H);
    for (y, row) in map.values.as_chunks::<GRID_W>().0.iter().enumerate() {
        let t = (usize_to_f32(y) + 0.5) / gh;
        let x = (spine.bottom - spine.top).mul_add(t, spine.top);
        rows.push(row.get(u32_to_usize(f32_to_u32(x))).copied().unwrap_or(0.0));
    }
    let band = u32_to_usize(f32_to_u32(END_ROWS * gh)).max(1);
    let ends = [
        rows.get(..band).map(<[f32]>::to_vec),
        rows.get(GRID_H.saturating_sub(band)..).map(<[f32]>::to_vec),
    ];
    for end in ends {
        let Some(mut end) = end else { return 0.0 };
        if quantile(&mut end, 0.5) < END_FRACTION * map.threshold {
            return 0.0;
        }
    }
    quantile(rows, ROW_QUANTILE)
}

/// Returns the value at fraction `q` of the sorted `values` (0 if empty).
fn quantile(values: &mut [f32], q: f32) -> f32 {
    let last = values.len().saturating_sub(1);
    let index = u32_to_usize(f32_to_u32(q * usize_to_f32(last))).min(last);
    if values.is_empty() {
        return 0.0;
    }
    let (_, value, _) = values.select_nth_unstable_by(index, f32::total_cmp);
    *value
}

/// Splits `outer` along `spine` (in grid columns) into the left and right
/// pages, clamped to a `width` x `height` frame.
fn split(
    outer: &Quadrilateral,
    spine: Spine,
    width: f32,
    height: f32,
) -> Option<[Quadrilateral; 2]> {
    let gw = usize_to_f32(GRID_W);
    let top = bilinear(outer, (spine.top + 0.5) / gw, 0.0);
    let bottom = bilinear(outer, (spine.bottom + 0.5) / gw, 1.0);
    let left = Quadrilateral {
        top_left: outer.top_left,
        top_right: top,
        bottom_right: bottom,
        bottom_left: outer.bottom_left,
    };
    let right = Quadrilateral {
        top_left: top,
        top_right: outer.top_right,
        bottom_right: outer.bottom_right,
        bottom_left: bottom,
    };
    let pages = [left, right].map(|q| clamp_to_frame(&q, width, height));
    let min_area = outer.area() * MIN_PAGE_SHARE;
    pages
        .iter()
        .all(|p| p.is_convex() && p.area() >= min_area)
        .then_some(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::num::f32_to_u8;
    use scanner_core::{ImageBuffer, PixelFormat};

    /// A synthetic open book on a desk.
    #[derive(Debug, Clone, Copy)]
    struct Spread {
        centre: (f32, f32),
        size: (f32, f32),
        /// Rotation of the spread in degrees, clockwise on screen.
        angle: f32,
        /// Binding position at the top and the bottom, as a fraction of the width.
        spine: (f32, f32),
        /// Gray levels the binding removes; negative for a bright binding.
        gutter: f32,
        /// Standard deviation of the binding profile, in pixels.
        gutter_sigma: f32,
        paper: f32,
        /// Lines of word-like dark bars on each page.
        text: bool,
    }

    impl Default for Spread {
        fn default() -> Self {
            Self {
                centre: (320.0, 240.0),
                size: (560.0, 380.0),
                angle: 0.0,
                spine: (0.5, 0.5),
                gutter: 60.0,
                gutter_sigma: 6.0,
                paper: 225.0,
                text: true,
            }
        }
    }

    impl Spread {
        /// Returns the spread position of the frame pixel `(x, y)`.
        fn local(&self, x: f32, y: f32) -> (f32, f32) {
            let (sin, cos) = self.angle.to_radians().sin_cos();
            let (dx, dy) = (x - self.centre.0, y - self.centre.1);
            (
                self.size.0.mul_add(0.5, cos.mul_add(dx, sin * dy)),
                self.size.1.mul_add(0.5, (-sin).mul_add(dx, cos * dy)),
            )
        }

        /// Returns the frame position of the spread point `(u, v)`.
        fn global(&self, u: f32, v: f32) -> Point {
            let (sin, cos) = self.angle.to_radians().sin_cos();
            let (du, dv) = (self.size.0.mul_add(-0.5, u), self.size.1.mul_add(-0.5, v));
            Point::new(
                cos.mul_add(du, -(sin * dv)) + self.centre.0,
                sin.mul_add(du, cos * dv) + self.centre.1,
            )
        }

        /// Binding endpoints in frame coordinates, top then bottom.
        fn spine_points(&self) -> (Point, Point) {
            (
                self.global(self.spine.0 * self.size.0, 0.0),
                self.global(self.spine.1 * self.size.0, self.size.1),
            )
        }

        fn shade(&self, x: f32, y: f32, desk: f32) -> f32 {
            let (width, height) = self.size;
            let (u, v) = self.local(x, y);
            if !(0.0..=width).contains(&u) || !(0.0..=height).contains(&v) {
                return desk;
            }
            let spine = (self.spine.1 - self.spine.0).mul_add(v / height, self.spine.0) * width;
            let offset = (u - spine) / self.gutter_sigma;
            let fold = self.gutter * (-0.5 * offset.powi(2)).exp();
            if self.text && is_text(u, v, spine, width, height) {
                60.0
            } else {
                self.paper - fold
            }
        }
    }

    /// Word-like bars in two pages with margins, split at `spine`.
    fn is_text(u: f32, v: f32, spine: f32, w: f32, h: f32) -> bool {
        let margin = 0.06 * w;
        let in_page =
            (margin..spine - margin).contains(&u) || (spine + margin..w - margin).contains(&u);
        if !in_page || !(0.12 * h..0.88 * h).contains(&v) {
            return false;
        }
        if 0.12_f32.mul_add(-h, v).rem_euclid(11.0) >= 5.0 {
            return false;
        }
        let line = scanner_core::num::f32_floor_to_i64(v / 11.0);
        let word = scanner_core::num::f32_floor_to_i64(u / 9.0);
        let hash = line
            .wrapping_mul(73_856_093)
            .wrapping_add(word.wrapping_mul(19_349_663))
            .rem_euclid(5);
        hash != 0
    }

    fn render(
        width: u32,
        height: u32,
        desk: f32,
        shade: impl Fn(f32, f32, f32) -> f32,
    ) -> ImageBuffer {
        let img = GrayImage::from_fn(width, height, |x, y| {
            image::Luma([f32_to_u8(shade(
                u32_to_f32(x) + 0.5,
                u32_to_f32(y) + 0.5,
                desk,
            ))])
        });
        ImageBuffer::try_new(width, height, PixelFormat::Gray8, img.into_raw()).unwrap()
    }

    fn render_spread(spread: Spread) -> ImageBuffer {
        render(640, 480, 40.0, |x, y, desk| spread.shade(x, y, desk))
    }

    /// Checks that the pages share the binding and lie near `want`.
    fn assert_spine(pages: &[Quadrilateral; 2], want: (Point, Point), tol: f32) {
        let [left, right] = pages;
        assert_eq!(left.top_right, right.top_left);
        assert_eq!(left.bottom_right, right.bottom_left);
        assert!(left.top_left.x < right.top_left.x && left.bottom_left.x < right.bottom_left.x);
        let (top, bottom) = want;
        let d_top = left.top_right.distance(top);
        let d_bottom = left.bottom_right.distance(bottom);
        assert!(
            d_top <= tol && d_bottom <= tol,
            "spine {:?} - {:?}, want {top:?} - {bottom:?}",
            left.top_right,
            left.bottom_right
        );
    }

    #[test]
    fn splits_centred_spread_at_dark_binding() {
        let spread = Spread::default();
        let img = render_spread(spread);
        let pages = detect_book(&img.view()).unwrap().expect("a spread");
        assert_spine(&pages, spread.spine_points(), 12.0);
        let [left, right] = pages;
        // The two pages cover the spread without a gap.
        let total = left.area() + right.area();
        let want = spread.size.0 * spread.size.1;
        assert!((total - want).abs() < 0.05 * want, "area {total} of {want}");
    }

    #[test]
    fn follows_tilted_off_centre_binding_of_rotated_book() {
        let spread = Spread {
            angle: 7.0,
            size: (540.0, 340.0),
            spine: (0.4, 0.46),
            ..Spread::default()
        };
        let img = render_spread(spread);
        let pages = detect_book(&img.view()).unwrap().expect("a spread");
        assert_spine(&pages, spread.spine_points(), 12.0);
    }

    #[test]
    fn finds_bright_binding_line() {
        let spread = Spread {
            paper: 190.0,
            gutter: -45.0,
            gutter_sigma: 3.0,
            spine: (0.56, 0.56),
            ..Spread::default()
        };
        let img = render_spread(spread);
        let pages = detect_book(&img.view()).unwrap().expect("a spread");
        assert_spine(&pages, spread.spine_points(), 12.0);
    }

    #[test]
    fn keeps_clipped_spread_that_fills_the_frame() {
        // The book is larger than the frame, so no outer corner is visible.
        let spread = Spread {
            size: (760.0, 560.0),
            spine: (0.52, 0.5),
            gutter_sigma: 10.0,
            ..Spread::default()
        };
        let rgb = render_spread(spread).view().convert(PixelFormat::Rgb8);
        let pages = detect_book(&rgb.view()).unwrap().expect("a spread");
        let [left, right] = pages;
        // Each page reaches the frame edge, so no content is cut off.
        assert!(left.top_left.x <= 1.0 && left.bottom_left.x <= 1.0);
        assert!(right.top_right.x >= 639.0 && right.bottom_right.x >= 639.0);
        let x = spread.spine_points().0.x;
        assert!(
            (left.top_right.x - x).abs() <= 12.0,
            "spine at {:?}",
            left.top_right
        );
    }

    #[test]
    fn rejects_single_portrait_page() {
        let page = Spread {
            size: (300.0, 420.0),
            gutter: 0.0,
            ..Spread::default()
        };
        let img = render_spread(page);
        assert_eq!(detect_book(&img.view()).unwrap(), None);
    }

    #[test]
    fn rejects_landscape_page_with_two_text_columns() {
        // The bright gap between the columns stops at the page margins.
        let page = Spread {
            gutter: 0.0,
            ..Spread::default()
        };
        let img = render_spread(page);
        assert_eq!(detect_book(&img.view()).unwrap(), None);
    }

    #[test]
    fn rejects_landscape_page_with_a_picture_edge() {
        // A dark picture on the right half gives a step, not a valley.
        let page = Spread {
            gutter: 0.0,
            text: false,
            ..Spread::default()
        };
        let img = render(640, 480, 40.0, |x, y, desk| {
            let value = page.shade(x, y, desk);
            let (u, v) = page.local(x, y);
            if (280.0..520.0).contains(&u) && (30.0..350.0).contains(&v) {
                110.0
            } else {
                value
            }
        });
        assert_eq!(detect_book(&img.view()).unwrap(), None);
    }

    #[test]
    fn blank_frame_has_no_spread() {
        let img = ImageBuffer::filled(320, 240, PixelFormat::Rgb8, 128).unwrap();
        assert_eq!(detect_book(&img.view()).unwrap(), None);
    }

    #[test]
    fn valley_needs_both_sides() {
        // Prefix sums of a row with a dark dip at 10 and a step at 30.
        let row: Vec<f32> = (0..40_u8)
            .map(|x| match x {
                10 => 100.0,
                0..30 => 200.0,
                _ => 50.0,
            })
            .collect();
        let mut prefix = vec![0.0];
        for value in &row {
            prefix.push(prefix.last().unwrap() + value);
        }
        let (dark, bright) = valley(&prefix, 10, 0).unwrap();
        assert!((dark - 100.0).abs() < 1e-3 && bright < 0.0);
        let (dark, bright) = valley(&prefix, 30, 1).unwrap();
        assert!(dark <= 0.0 && bright <= 0.0, "step gave {dark}, {bright}");
        assert_eq!(valley(&prefix, 2, 1), None);
    }

    #[test]
    fn quantile_picks_low_rank() {
        let mut values = [5.0, 1.0, 4.0, 2.0, 3.0];
        assert!((quantile(&mut values, 0.25) - 2.0).abs() < 1e-6);
        assert!((quantile(&mut [], 0.5)).abs() < 1e-6);
    }
}
