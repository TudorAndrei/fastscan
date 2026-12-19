//! Geometry for the UVDoc page unwarping model.
//!
//! UVDoc reads a 488 x 712 RGB image and predicts a 45 x 31 grid of
//! normalised source positions. [`uvdoc_input`] makes the model input from
//! the selected quadrilateral. [`rectify_uvdoc`] applies the predicted grid.
//!
//! Both functions use one virtual "crop": the selected quadrilateral
//! rectified by a homography. The crop is never stored. Each output value
//! comes from one bilinear sample of the original image.
//!
//! The reference is `cv2.resize` (`INTER_LINEAR`, half-pixel centres, edge
//! clamp) for the input, and `F.interpolate` plus `F.grid_sample` (bilinear,
//! `align_corners=True`, zero padding) for the grid.

use scanner_core::num::{f32_floor_to_i64, f32_to_u8, f64_to_f32, u32_to_f32, usize_to_f64};
use scanner_core::{ImageBuffer, ImageView, Limits, PixelFormat, Quadrilateral, ScannerError};

use crate::homography::Homography;
use crate::page::{PageAspect, estimate_output_size};
use crate::rectify::{RectifyOptions, check_corners};

/// Width of the UVDoc model input, in pixels.
pub const UVDOC_INPUT_WIDTH: usize = 488;
/// Height of the UVDoc model input, in pixels.
pub const UVDOC_INPUT_HEIGHT: usize = 712;
/// Rows in the UVDoc grid (along the page height).
pub const UVDOC_GRID_ROWS: usize = 45;
/// Columns in the UVDoc grid (along the page width).
pub const UVDOC_GRID_COLS: usize = 31;
/// Number of `f32` values in a UVDoc grid: `2 x 45 x 31`.
pub const UVDOC_GRID_LEN: usize = 2 * UVDOC_GRID_ROWS * UVDOC_GRID_COLS;

/// Largest accepted absolute grid value. The 50 benchmark grids stay below 0.99.
const GRID_RANGE: f32 = 1.2;

/// Smallest accepted area of a grid triangle, as a fraction of the area in
/// the identity grid. The 50 benchmark grids stay above 0.40.
const MIN_TRIANGLE_FRACTION: f64 = 0.05;

/// Rectifying homography and size of the virtual crop.
struct Crop {
    rows: [[f64; 3]; 3],
    width: u32,
    height: u32,
}

impl Crop {
    fn new(corners: &Quadrilateral, aspect: PageAspect) -> Result<Self, ScannerError> {
        let (width, height) = estimate_output_size(corners, aspect);
        let target = Quadrilateral::full_frame(u32_to_f32(width), u32_to_f32(height));
        let rows =
            Homography::from_correspondences(&target.corners(), &corners.corners())?.to_rows();
        Ok(Self {
            rows,
            width,
            height,
        })
    }

    /// Maps a continuous crop position (pixel centres at `i + 0.5`) to the source.
    #[expect(
        clippy::suboptimal_flops,
        reason = "WASM has no fused multiply-add; mul_add per pixel becomes a slow libm call"
    )]
    fn to_source(&self, u: f64, v: f64) -> Option<(f32, f32)> {
        let [[h00, h01, h02], [h10, h11, h12], [h20, h21, h22]] = self.rows;
        let w = h20 * u + h21 * v + h22;
        if !w.is_finite() || w.abs() <= f64::EPSILON {
            return None;
        }
        Some((
            f64_to_f32((h00 * u + h01 * v + h02) / w),
            f64_to_f32((h10 * u + h11 * v + h12) / w),
        ))
    }
}

/// Bilinear reader with edge clamping and `f32` output.
struct Source<'a> {
    rows: Vec<&'a [u8]>,
    channels: usize,
    max_x: i64,
    max_y: i64,
}

impl<'a> Source<'a> {
    fn new(image: &ImageView<'a>) -> Self {
        Self {
            rows: image.rows().collect(),
            channels: image.format().channels(),
            max_x: i64::from(image.width()).saturating_sub(1),
            max_y: i64::from(image.height()).saturating_sub(1),
        }
    }

    fn pixel(&self, x: i64, y: i64) -> &'a [u8] {
        let yi = usize::try_from(y.clamp(0, self.max_y)).unwrap_or(0);
        let xi = usize::try_from(x.clamp(0, self.max_x)).unwrap_or(0);
        let start = xi.saturating_mul(self.channels);
        self.rows
            .get(yi)
            .and_then(|row| row.get(start..start.saturating_add(self.channels)))
            .unwrap_or_default()
    }

    /// Samples at `(x, y)` with pixel centres at `i + 0.5`. Writes raw `0..=255` values.
    #[expect(
        clippy::suboptimal_flops,
        reason = "WASM has no fused multiply-add; mul_add becomes a slow libm call"
    )]
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (f32_floor_to_i64(x), f32_floor_to_i64(y));
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let mut acc = [0.0f32; 4];
        for (dy, wy) in [(0, 1.0 - fy), (1, fy)] {
            for (dx, wx) in [(0, 1.0 - fx), (1, fx)] {
                let weight = wx * wy;
                let px = self.pixel(x0.saturating_add(dx), y0.saturating_add(dy));
                for (a, v) in acc.iter_mut().zip(px) {
                    *a += weight * f32::from(*v);
                }
            }
        }
        acc
    }
}

/// Fraction of a two-tap linear blend at `pos` that falls on taps in `0..len`.
///
/// This is the weight that `grid_sample` with zero padding keeps.
fn coverage(pos: f64, len: u32) -> f64 {
    let last = f64::from(len) - 1.0;
    let x0 = pos.floor();
    let frac = pos - x0;
    let inside = |i: f64| (0.0..=last).contains(&i);
    let mut kept = 0.0;
    if inside(x0) {
        kept += 1.0 - frac;
    }
    if inside(x0 + 1.0) {
        kept += frac;
    }
    kept
}

/// Position and weight for `cv2.resize` along one axis: the half-pixel
/// source index, clamped to the crop, as a continuous crop coordinate.
fn resize_coord(dst: usize, dst_len: usize, src_len: u32) -> f64 {
    let scale = f64::from(src_len) / usize_to_f64(dst_len);
    let index = (usize_to_f64(dst) + 0.5).mul_add(scale, -0.5);
    index.clamp(0.0, f64::from(src_len) - 1.0) + 0.5
}

/// Makes the UVDoc model input from the region inside `corners`.
///
/// The result is `3 x 712 x 488` values in channel-first (CHW) order:
/// index `c * 712 * 488 + y * 488 + x`. The channels are red, green and
/// blue, scaled to `0.0..=1.0`. Gray input repeats the gray value in each
/// channel. RGBA input ignores alpha.
///
/// The region is the page that [`crate::rectify`] would produce with
/// [`PageAspect::Auto`], resized to 488 x 712 like `cv2.resize` with
/// `INTER_LINEAR`. The function samples the original image once for each
/// input value and does not make the rectified page. No rotation is applied.
///
/// # Errors
///
/// - [`ScannerError::ImageTooLarge`] if `image` exceeds the default [`Limits`].
/// - [`ScannerError::InvalidGeometry`] if the corners are not a convex
///   quadrilateral inside the image, or are too small.
pub fn uvdoc_input(
    image: ImageView<'_>,
    corners: &Quadrilateral,
) -> Result<Vec<f32>, ScannerError> {
    check_corners(&image, corners, &Limits::new())?;
    let crop = Crop::new(corners, PageAspect::Auto)?;
    let source = Source::new(&image);
    let gray = image.format() == PixelFormat::Gray8;

    let xs: Vec<f64> = (0..UVDOC_INPUT_WIDTH)
        .map(|x| resize_coord(x, UVDOC_INPUT_WIDTH, crop.width))
        .collect();
    let plane = UVDOC_INPUT_WIDTH.saturating_mul(UVDOC_INPUT_HEIGHT);
    let mut out = vec![0.0f32; plane.saturating_mul(3)];
    let (red, rest) = out.split_at_mut(plane);
    let (green, blue) = rest.split_at_mut(plane);
    let rows = red
        .as_chunks_mut::<UVDOC_INPUT_WIDTH>()
        .0
        .iter_mut()
        .zip(green.as_chunks_mut::<UVDOC_INPUT_WIDTH>().0.iter_mut())
        .zip(blue.as_chunks_mut::<UVDOC_INPUT_WIDTH>().0.iter_mut());
    for (y, ((r_row, g_row), b_row)) in rows.enumerate() {
        let v = resize_coord(y, UVDOC_INPUT_HEIGHT, crop.height);
        let pixels = r_row.iter_mut().zip(g_row.iter_mut()).zip(b_row.iter_mut());
        for (((r, g), b), &u) in pixels.zip(&xs) {
            let Some((sx, sy)) = crop.to_source(u, v) else {
                continue;
            };
            let [c0, c1, c2, _] = source.sample(sx, sy);
            let (c1, c2) = if gray { (c0, c0) } else { (c1, c2) };
            // A bilinear sum of white pixels can exceed 255 by one float step.
            *r = (c0 / 255.0).clamp(0.0, 1.0);
            *g = (c1 / 255.0).clamp(0.0, 1.0);
            *b = (c2 / 255.0).clamp(0.0, 1.0);
        }
    }
    Ok(out)
}

/// Reads grid value `(channel, row, col)` as `f64`.
fn grid_at(grid: &[f32], channel: usize, row: usize, col: usize) -> f64 {
    let index = channel
        .saturating_mul(UVDOC_GRID_ROWS)
        .saturating_add(row)
        .saturating_mul(UVDOC_GRID_COLS)
        .saturating_add(col);
    grid.get(index).copied().map_or(f64::NAN, f64::from)
}

/// Twice the signed area of triangle `a, b, c`.
fn cross(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0).mul_add(c.1 - a.1, -((b.1 - a.1) * (c.0 - a.0)))
}

/// Checks the grid length, values and orientation.
fn check_grid(grid: &[f32]) -> Result<(), ScannerError> {
    if grid.len() != UVDOC_GRID_LEN {
        return Err(ScannerError::InvalidOptions(
            "uvdoc grid must hold 2 x 45 x 31 values",
        ));
    }
    if grid.iter().any(|v| !v.is_finite() || v.abs() > GRID_RANGE) {
        return Err(ScannerError::InvalidGeometry);
    }
    let point = |row: usize, col: usize| (grid_at(grid, 0, row, col), grid_at(grid, 1, row, col));
    let cell_w = 2.0 / usize_to_f64(UVDOC_GRID_COLS.saturating_sub(1));
    let cell_h = 2.0 / usize_to_f64(UVDOC_GRID_ROWS.saturating_sub(1));
    let min_cross = MIN_TRIANGLE_FRACTION * cell_w * cell_h;
    for row in 0..UVDOC_GRID_ROWS.saturating_sub(1) {
        for col in 0..UVDOC_GRID_COLS.saturating_sub(1) {
            let p00 = point(row, col);
            let p01 = point(row, col.saturating_add(1));
            let p10 = point(row.saturating_add(1), col);
            let p11 = point(row.saturating_add(1), col.saturating_add(1));
            // All four corner triangles keep the identity orientation, so the
            // cell is convex, not mirrored and not collapsed.
            let folded = [
                cross(p00, p01, p10),
                cross(p01, p11, p00),
                cross(p11, p10, p01),
                cross(p10, p00, p11),
            ]
            .iter()
            .any(|&c| c.is_nan() || c < min_cross);
            if folded {
                return Err(ScannerError::InvalidGeometry);
            }
        }
    }
    Ok(())
}

/// Cell index and fraction for `align_corners=True` interpolation of a
/// `cells + 1` point axis onto `len` output samples.
fn grid_axis(len: u32, points: usize) -> Vec<(usize, f64)> {
    let last_cell = points.saturating_sub(2);
    let scale = if len > 1 {
        usize_to_f64(points.saturating_sub(1)) / (f64::from(len) - 1.0)
    } else {
        0.0
    };
    (0..len)
        .map(|i| {
            let pos = f64::from(i) * scale;
            let cell = (0..=last_cell)
                .rev()
                .find(|&c| usize_to_f64(c) <= pos)
                .unwrap_or(0);
            (cell, pos - usize_to_f64(cell))
        })
        .collect()
}

/// Unwarps the region inside `corners` with a UVDoc grid.
///
/// `grid` is the model output `[2, 45, 31]` in channel-first order: index
/// `c * 45 * 31 + row * 31 + col`. Channel 0 is x and channel 1 is y. The
/// values are normalised positions in the rectified page, where -1 and 1
/// are the centres of the first and last pixel (`align_corners=True`).
///
/// The output has the size and aspect that [`crate::rectify`] gives for the
/// same `corners` and `options`. The grid is enlarged to that size with
/// bilinear `align_corners=True` interpolation. Each output pixel then
/// reads the rectified page at the grid position like `grid_sample`
/// (bilinear, zero padding). The rectified page is not stored: the
/// position goes through the corner homography, and the original image is
/// sampled once with bilinear interpolation. Positions outside the page
/// fade to zero in every channel, alpha included. The output has the pixel
/// format of `image`. `options.interpolation` is not used.
///
/// # Errors
///
/// - [`ScannerError::InvalidOptions`] if `grid` does not hold `2 x 45 x 31` values.
/// - [`ScannerError::InvalidGeometry`] if the corners are not valid, or if
///   a grid value is not finite, is outside -1.2 to 1.2, or a grid cell is
///   folded, mirrored or collapsed.
/// - [`ScannerError::ImageTooLarge`] if the image or output exceeds `limits`.
pub fn rectify_uvdoc(
    image: ImageView<'_>,
    corners: &Quadrilateral,
    options: &RectifyOptions,
    grid: &[f32],
    limits: &Limits,
) -> Result<ImageBuffer, ScannerError> {
    check_corners(&image, corners, limits)?;
    check_grid(grid)?;
    let crop = Crop::new(corners, options.aspect)?;
    let (out_w, out_h) = (crop.width, crop.height);
    limits.check_dimensions(out_w, out_h)?;

    let cols = grid_axis(out_w, UVDOC_GRID_COLS);
    let rows = grid_axis(out_h, UVDOC_GRID_ROWS);
    let half_w = (f64::from(out_w) - 1.0) / 2.0;
    let half_h = (f64::from(out_h) - 1.0) / 2.0;
    let source = Source::new(&image);
    let channels = image.format().channels();
    let mut out = ImageBuffer::filled(out_w, out_h, image.format(), 0)?;
    out.for_each_row_mut(
        || Vec::with_capacity(UVDOC_GRID_COLS),
        |line: &mut Vec<(f64, f64)>, y, row| {
            let Some(&(r0, fy)) = rows.get(y) else {
                return;
            };
            let r1 = r0.saturating_add(1);
            // Grid row at this output row, before horizontal interpolation.
            line.clear();
            line.extend((0..UVDOC_GRID_COLS).map(|c| {
                let lerp = |ch| {
                    let a = grid_at(grid, ch, r0, c);
                    (grid_at(grid, ch, r1, c) - a).mul_add(fy, a)
                };
                (lerp(0), lerp(1))
            }));
            for (px, &(c0, fx)) in row.chunks_exact_mut(channels).zip(&cols) {
                let (Some(&(ax, ay)), Some(&(bx, by))) =
                    (line.get(c0), line.get(c0.saturating_add(1)))
                else {
                    continue;
                };
                let nx = (bx - ax).mul_add(fx, ax);
                let ny = (by - ay).mul_add(fx, ay);
                // Pixel index in the rectified page (align_corners=True).
                let cx = (nx + 1.0) * half_w;
                let cy = (ny + 1.0) * half_h;
                let kept = coverage(cx, out_w) * coverage(cy, out_h);
                if kept <= 0.0 {
                    continue;
                }
                let u = cx.clamp(0.0, f64::from(out_w) - 1.0) + 0.5;
                let v = cy.clamp(0.0, f64::from(out_h) - 1.0) + 0.5;
                let Some((sx, sy)) = crop.to_source(u, v) else {
                    continue;
                };
                let kept = f64_to_f32(kept);
                for (o, value) in px.iter_mut().zip(source.sample(sx, sy)) {
                    *o = f32_to_u8(value * kept);
                }
            }
        },
    );
    Ok(out)
}

#[cfg(test)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "test fixtures use small numbers"
)]
mod tests {
    use super::*;
    use scanner_core::Point;
    use scanner_core::num::{u32_to_usize, usize_to_f32};

    const PLANE: usize = UVDOC_INPUT_WIDTH * UVDOC_INPUT_HEIGHT;

    fn image(
        w: u32,
        h: u32,
        format: PixelFormat,
        f: impl Fn(u32, u32, usize) -> u8,
    ) -> ImageBuffer {
        let mut img = ImageBuffer::filled(w, h, format, 0).unwrap();
        let channels = format.channels();
        for (y, row) in (0u32..).zip(img.rows_mut()) {
            for (x, px) in (0u32..).zip(row.chunks_exact_mut(channels)) {
                for (c, v) in px.iter_mut().enumerate() {
                    *v = f(x, y, c);
                }
            }
        }
        img
    }

    fn pattern(x: u32, y: u32, c: usize) -> u8 {
        let c = u32::try_from(c).unwrap();
        u8::try_from((x * 7 + y * 13 + c * 61) % 256).unwrap()
    }

    /// Identity grid with optional per-point changes `f(gx, gy) -> (x, y)`.
    fn grid(f: impl Fn(f32, f32) -> (f32, f32)) -> Vec<f32> {
        let mut g = vec![0.0; UVDOC_GRID_LEN];
        let (xs, ys) = g.split_at_mut(UVDOC_GRID_LEN / 2);
        for r in 0..UVDOC_GRID_ROWS {
            for c in 0..UVDOC_GRID_COLS {
                let gx = usize_to_f32(c) * 2.0 / 30.0 - 1.0;
                let gy = usize_to_f32(r) * 2.0 / 44.0 - 1.0;
                let (x, y) = f(gx, gy);
                xs[r * UVDOC_GRID_COLS + c] = x;
                ys[r * UVDOC_GRID_COLS + c] = y;
            }
        }
        g
    }

    fn identity() -> Vec<f32> {
        grid(|x, y| (x, y))
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Quadrilateral {
        Quadrilateral {
            top_left: Point::new(x, y),
            top_right: Point::new(x + w, y),
            bottom_right: Point::new(x + w, y + h),
            bottom_left: Point::new(x, y + h),
        }
    }

    fn unwarp(img: &ImageBuffer, quad: &Quadrilateral, g: &[f32]) -> ImageBuffer {
        rectify_uvdoc(
            img.view(),
            quad,
            &RectifyOptions::default(),
            g,
            &Limits::new(),
        )
        .unwrap()
    }

    /// `cv2.resize` with `INTER_LINEAR` on float input, written in index space.
    fn cv2_resize(img: &ImageBuffer, dst_x: usize, dst_y: usize, channel: usize) -> f32 {
        let axis = |dst: usize, dst_len: usize, src_len: u32| {
            let pos = (usize_to_f64(dst) + 0.5) * f64::from(src_len) / usize_to_f64(dst_len) - 0.5;
            let first = pos.floor();
            let clamp = |i: f64| {
                let i = i.clamp(0.0, f64::from(src_len - 1));
                u32::try_from(f32_floor_to_i64(f64_to_f32(i))).unwrap()
            };
            (clamp(first), clamp(first + 1.0), pos - first)
        };
        let (x0, x1, fx) = axis(dst_x, UVDOC_INPUT_WIDTH, img.width());
        let (y0, y1, fy) = axis(dst_y, UVDOC_INPUT_HEIGHT, img.height());
        let view = img.view();
        let read = |px, py| f64::from(view.pixel(px, py).unwrap()[channel]) / 255.0;
        let top = (read(x1, y0) - read(x0, y0)).mul_add(fx, read(x0, y0));
        let bottom = (read(x1, y1) - read(x0, y1)).mul_add(fx, read(x0, y1));
        f64_to_f32((bottom - top).mul_add(fy, top))
    }

    fn plane_value(input: &[f32], c: usize, x: usize, y: usize) -> f32 {
        input[c * PLANE + y * UVDOC_INPUT_WIDTH + x]
    }

    #[test]
    fn input_full_frame_at_model_size_is_exact() {
        let img = image(488, 712, PixelFormat::Rgb8, pattern);
        let quad = Quadrilateral::full_frame(488.0, 712.0);
        let input = uvdoc_input(img.view(), &quad).unwrap();
        assert_eq!(input.len(), 3 * PLANE);
        for (x, y) in [(0, 0), (487, 0), (0, 711), (487, 711), (200, 300)] {
            for c in 0..3 {
                let want = f32::from(pattern(x, y, c)) / 255.0;
                let got = plane_value(&input, c, u32_to_usize(x), u32_to_usize(y));
                assert!((got - want).abs() < 1e-5, "({x},{y},{c}): {got} vs {want}");
            }
        }
        let max = (0..3 * PLANE)
            .map(|i| {
                let (c, rest) = (i / PLANE, i % PLANE);
                let (x, y) = (rest % UVDOC_INPUT_WIDTH, rest / UVDOC_INPUT_WIDTH);
                let want = f32::from(pattern(
                    u32::try_from(x).unwrap(),
                    u32::try_from(y).unwrap(),
                    c,
                )) / 255.0;
                (input[i] - want).abs()
            })
            .fold(0.0f32, f32::max);
        assert!(max < 1e-5, "max error {max}");
    }

    #[test]
    fn input_matches_cv2_resize_up_and_down() {
        for (w, h) in [(97, 151), (731, 1069)] {
            let img = image(w, h, PixelFormat::Rgb8, pattern);
            let quad = Quadrilateral::full_frame(u32_to_f32(w), u32_to_f32(h));
            let input = uvdoc_input(img.view(), &quad).unwrap();
            let mut max = 0.0f32;
            for y in (0..UVDOC_INPUT_HEIGHT).step_by(7).chain([711]) {
                for x in (0..UVDOC_INPUT_WIDTH).step_by(5).chain([487]) {
                    for c in 0..3 {
                        let diff = (plane_value(&input, c, x, y) - cv2_resize(&img, x, y, c)).abs();
                        max = max.max(diff);
                    }
                }
            }
            assert!(max < 1e-4, "{w}x{h}: max error {max}");
        }
    }

    #[test]
    fn input_inset_corners_read_only_the_region() {
        let img = image(600, 800, PixelFormat::Rgb8, pattern);
        let quad = rect(50.0, 40.0, 488.0, 712.0);
        let input = uvdoc_input(img.view(), &quad).unwrap();
        for (x, y) in [(0u32, 0u32), (487, 0), (0, 711), (487, 711), (123, 456)] {
            for c in 0..3 {
                let want = f32::from(pattern(x + 50, y + 40, c)) / 255.0;
                let got = plane_value(&input, c, u32_to_usize(x), u32_to_usize(y));
                assert!((got - want).abs() < 1e-4, "({x},{y},{c}): {got} vs {want}");
            }
        }
    }

    #[test]
    fn white_pixels_stay_in_the_model_input_range() {
        let img = image(1000, 1000, PixelFormat::Rgb8, |_, _, _| 255);
        let quad = Quadrilateral::full_frame(1000.0, 1000.0);
        let input = uvdoc_input(img.view(), &quad).unwrap();
        assert!(input.iter().all(|&v| (0.99999..=1.0).contains(&v)));
    }

    #[test]
    fn input_planes_are_red_green_blue() {
        let img = image(40, 60, PixelFormat::Rgba8, |_, _, c| [255, 128, 0, 7][c]);
        let quad = Quadrilateral::full_frame(40.0, 60.0);
        let input = uvdoc_input(img.view(), &quad).unwrap();
        let plane = |c: usize| &input[c * PLANE..(c + 1) * PLANE];
        assert!(plane(0).iter().all(|&v| (v - 1.0).abs() < 1e-6));
        assert!(plane(1).iter().all(|&v| (v - 128.0 / 255.0).abs() < 1e-6));
        assert!(plane(2).iter().all(|&v| v.abs() < 1e-6));
    }

    #[test]
    fn input_gray_and_rgba_match_rgb() {
        let quad = rect(3.5, 2.0, 70.0, 90.0);
        let gray_fn = |x: u32, y: u32, _| u8::try_from((x * 3 + y * 2) % 256).unwrap();
        let rgb = image(80, 100, PixelFormat::Rgb8, gray_fn);
        let gray = image(80, 100, PixelFormat::Gray8, gray_fn);
        let rgba = image(80, 100, PixelFormat::Rgba8, |x, y, c| {
            if c == 3 { 9 } else { gray_fn(x, y, c) }
        });
        let want = uvdoc_input(rgb.view(), &quad).unwrap();
        assert_eq!(uvdoc_input(gray.view(), &quad).unwrap(), want);
        assert_eq!(uvdoc_input(rgba.view(), &quad).unwrap(), want);
    }

    #[test]
    fn input_rejects_bad_corners() {
        let img = image(32, 32, PixelFormat::Gray8, |_, _, _| 0);
        let outside = Quadrilateral::full_frame(64.0, 64.0);
        assert_eq!(
            uvdoc_input(img.view(), &outside),
            Err(ScannerError::InvalidGeometry)
        );
    }

    #[test]
    fn identity_grid_on_full_frame_is_exact() {
        for format in [PixelFormat::Gray8, PixelFormat::Rgb8, PixelFormat::Rgba8] {
            let img = image(64, 48, format, pattern);
            let quad = Quadrilateral::full_frame(64.0, 48.0);
            let out = unwarp(&img, &quad, &identity());
            assert_eq!((out.width(), out.height(), out.format()), (64, 48, format));
            assert_eq!(out.data(), img.data(), "{format:?}");
        }
    }

    #[test]
    fn identity_grid_on_inset_corners_is_the_crop() {
        let img = image(100, 80, PixelFormat::Rgb8, pattern);
        let quad = rect(10.0, 6.0, 50.0, 40.0);
        let out = unwarp(&img, &quad, &identity());
        assert_eq!((out.width(), out.height()), (50, 40));
        for (x, y) in [(0, 0), (49, 0), (0, 39), (49, 39), (20, 17)] {
            let want = img.view().pixel(x + 10, y + 6).unwrap().to_vec();
            assert_eq!(out.view().pixel(x, y).unwrap(), &want[..], "({x},{y})");
        }
        let crop: Vec<u8> = img
            .view()
            .rows()
            .skip(6)
            .take(40)
            .flat_map(|row| row[30..180].to_vec())
            .collect();
        assert_eq!(out.data(), &crop[..]);
    }

    #[test]
    fn nonaffine_grid_follows_bilinear_field() {
        // x (0.9 + 0.1 y) is bilinear in each grid cell, so the enlarged grid
        // is exact. It stays inside -1 to 1, so no position fades.
        let g = grid(|x, y| (x * 0.1f32.mul_add(y, 0.9), y));
        let ramp_x = image(256, 90, PixelFormat::Gray8, |x, _, _| {
            u8::try_from(x).unwrap()
        });
        let quad = Quadrilateral::full_frame(256.0, 90.0);
        let out = unwarp(&ramp_x, &quad, &g);
        let mut changed = 0;
        for (y, row) in out.view().rows().enumerate() {
            let gy = usize_to_f64(y) * 2.0 / 89.0 - 1.0;
            for (x, &v) in row.iter().enumerate() {
                let gx = usize_to_f64(x) * 2.0 / 255.0 - 1.0;
                let nx = gx * 0.1f64.mul_add(gy, 0.9);
                let want = (nx + 1.0) * 255.0 / 2.0;
                assert!(
                    (f64::from(v) - want).abs() <= 0.51,
                    "({x},{y}): {v} vs {want}"
                );
                changed += usize::from(usize::from(v) != x);
            }
        }
        assert!(changed > 1000, "only {changed} pixels moved");

        let ramp_y = image(256, 90, PixelFormat::Gray8, |_, y, _| {
            u8::try_from(y).unwrap()
        });
        assert_eq!(unwarp(&ramp_y, &quad, &g).data(), ramp_y.data());
    }

    #[test]
    fn channel_one_moves_rows() {
        let g = grid(|x, y| (x, 0.5 * y));
        let quad = Quadrilateral::full_frame(60.0, 101.0);
        let ramp_y = image(60, 101, PixelFormat::Gray8, |_, y, _| {
            u8::try_from(y).unwrap()
        });
        let out = unwarp(&ramp_y, &quad, &g);
        // Row y reads page row 25 + y / 2.
        assert_eq!(out.view().pixel(7, 0), Some(&[25][..]));
        assert_eq!(out.view().pixel(7, 100), Some(&[75][..]));
        let ramp_x = image(60, 101, PixelFormat::Gray8, |x, _, _| {
            u8::try_from(x).unwrap()
        });
        assert_eq!(unwarp(&ramp_x, &quad, &g).data(), ramp_x.data());
    }

    #[test]
    fn positions_outside_the_page_are_zero() {
        let g = grid(|x, y| (1.1 * x, y));
        let img = image(64, 32, PixelFormat::Rgba8, |_, _, _| 200);
        let out = unwarp(&img, &Quadrilateral::full_frame(64.0, 32.0), &g);
        // Column 0 reads page x = -3.15: no tap inside.
        assert_eq!(out.view().pixel(0, 10), Some(&[0, 0, 0, 0][..]));
        // Column 2 reads x = -0.95: one tap inside with weight 0.05.
        let edge = out.view().pixel(2, 10).unwrap()[0];
        assert!(edge > 0 && edge < 200, "{edge}");
        assert_eq!(out.view().pixel(32, 10), Some(&[200, 200, 200, 200][..]));
    }

    #[test]
    fn rejects_malformed_grids() {
        let img = image(64, 64, PixelFormat::Gray8, pattern);
        let quad = Quadrilateral::full_frame(64.0, 64.0);
        let run = |g: &[f32]| {
            rectify_uvdoc(
                img.view(),
                &quad,
                &RectifyOptions::default(),
                g,
                &Limits::new(),
            )
            .map(|_| ())
        };
        let short = &identity()[..UVDOC_GRID_LEN - 1];
        assert!(matches!(run(short), Err(ScannerError::InvalidOptions(_))));

        let mut nan = identity();
        nan[100] = f32::NAN;
        assert_eq!(run(&nan), Err(ScannerError::InvalidGeometry));

        let mut inf = identity();
        inf[UVDOC_GRID_LEN - 1] = f32::INFINITY;
        assert_eq!(run(&inf), Err(ScannerError::InvalidGeometry));

        assert_eq!(
            run(&grid(|x, y| (1.3 * x, y))),
            Err(ScannerError::InvalidGeometry)
        );
        assert_eq!(
            run(&grid(|x, y| (-x, y))),
            Err(ScannerError::InvalidGeometry)
        );
        assert_eq!(
            run(&grid(|x, y| (y, x))),
            Err(ScannerError::InvalidGeometry)
        );
        assert_eq!(
            run(&grid(|_, y| (0.0, y))),
            Err(ScannerError::InvalidGeometry)
        );

        let mut fold = identity();
        fold[5 * UVDOC_GRID_COLS + 10] = fold[5 * UVDOC_GRID_COLS + 12];
        assert_eq!(run(&fold), Err(ScannerError::InvalidGeometry));

        // Swapping the two channels of a non-square identity is a mirror.
        let mut swapped = identity();
        let (xs, ys) = swapped.split_at_mut(UVDOC_GRID_LEN / 2);
        xs.swap_with_slice(ys);
        assert_eq!(run(&swapped), Err(ScannerError::InvalidGeometry));
    }

    #[test]
    fn rejects_bad_corners_and_large_output() {
        let img = image(64, 64, PixelFormat::Gray8, pattern);
        let g = identity();
        let opts = RectifyOptions::default();
        let outside = Quadrilateral::full_frame(90.0, 64.0);
        assert_eq!(
            rectify_uvdoc(img.view(), &outside, &opts, &g, &Limits::new()).map(|_| ()),
            Err(ScannerError::InvalidGeometry)
        );
        let quad = Quadrilateral::full_frame(64.0, 64.0);
        let small = Limits {
            max_pixels: 1000,
            ..Limits::new()
        };
        let small_image = image(30, 30, PixelFormat::Gray8, pattern);
        let wide = Quadrilateral::full_frame(30.0, 30.0);
        assert!(rectify_uvdoc(small_image.view(), &wide, &opts, &g, &small).is_ok());
        assert!(matches!(
            rectify_uvdoc(img.view(), &quad, &opts, &g, &small),
            Err(ScannerError::ImageTooLarge { .. })
        ));
    }

    #[test]
    fn output_uses_rectify_size_and_aspect() {
        let img = image(300, 300, PixelFormat::Gray8, pattern);
        let quad = rect(10.0, 10.0, 200.0, 250.0);
        let opts = RectifyOptions {
            aspect: PageAspect::A4,
            ..RectifyOptions::default()
        };
        let out = rectify_uvdoc(img.view(), &quad, &opts, &identity(), &Limits::new()).unwrap();
        assert_eq!(
            (out.width(), out.height()),
            estimate_output_size(&quad, PageAspect::A4)
        );
    }
}
