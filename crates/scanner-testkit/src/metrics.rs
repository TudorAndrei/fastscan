//! Image and corner comparison metrics (specification section 16.3).
//!
//! Images are compared on their luma, so a color and a grayscale rendering
//! of the same page compare as equal.

use scanner_core::num::{f64_to_u64, u32_to_f32, usize_to_f64};
use scanner_core::{ImageView, Quadrilateral};

/// SSIM window side in pixels.
const WINDOW: usize = 8;
/// Step between SSIM windows in pixels.
const STEP: usize = 4;
/// SSIM stabilizers for 8-bit data: `(0.01 * 255)^2` and `(0.03 * 255)^2`.
const C1: f64 = 6.5025;
/// See [`C1`].
const C2: f64 = 58.5225;

/// Peak signal-to-noise ratio of the luma of `a` against `b`, in decibels.
///
/// Returns `None` if the sizes differ, and infinity for identical images.
#[must_use]
pub fn psnr(a: &ImageView<'_>, b: &ImageView<'_>) -> Option<f64> {
    let (a, b) = luma_pair(a, b)?;
    let squared: f64 = a
        .iter()
        .zip(&b)
        .map(|(&x, &y)| {
            let d = f64::from(x) - f64::from(y);
            d * d
        })
        .sum();
    let mse = squared / usize_to_f64(a.len());
    Some(if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    })
}

/// Mean structural similarity (SSIM) of the luma of `a` and `b`.
///
/// Uses uniform 8x8 windows every 4 pixels, after Wang et al., "Image
/// Quality Assessment: From Error Visibility to Structural Similarity"
/// (2004). 1.0 means identical. Returns `None` if the sizes differ or the
/// images are smaller than one window.
#[must_use]
pub fn ssim(a: &ImageView<'_>, b: &ImageView<'_>) -> Option<f64> {
    let width = usize::try_from(a.width()).ok()?;
    let (a, b) = luma_pair(a, b)?;
    let height = a.len().checked_div(width)?;
    if width < WINDOW || height < WINDOW {
        return None;
    }
    let mut total = 0.0;
    let mut windows = 0_usize;
    for top in (0..=height.checked_sub(WINDOW)?).step_by(STEP) {
        for left in (0..=width.checked_sub(WINDOW)?).step_by(STEP) {
            total += window_ssim(&a, &b, width, top, left)?;
            windows = windows.checked_add(1)?;
        }
    }
    Some(total / usize_to_f64(windows))
}

/// SSIM of one window whose top-left pixel is `(left, top)`.
fn window_ssim(a: &[u8], b: &[u8], width: usize, top: usize, left: usize) -> Option<f64> {
    let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for row in top..top.checked_add(WINDOW)? {
        let start = row.checked_mul(width)?.checked_add(left)?;
        let end = start.checked_add(WINDOW)?;
        for (&x, &y) in a.get(start..end)?.iter().zip(b.get(start..end)?) {
            let (x, y) = (f64::from(x), f64::from(y));
            sa += x;
            sb += y;
            saa = x.mul_add(x, saa);
            sbb = y.mul_add(y, sbb);
            sab = x.mul_add(y, sab);
        }
    }
    let n = usize_to_f64(WINDOW.checked_mul(WINDOW)?);
    let (ma, mb) = (sa / n, sb / n);
    let va = ma.mul_add(-ma, saa / n);
    let vb = mb.mul_add(-mb, sbb / n);
    let cov = ma.mul_add(-mb, sab / n);
    let numerator = (2.0 * ma).mul_add(mb, C1) * 2.0f64.mul_add(cov, C2);
    let denominator = ma.mul_add(ma, mb.mul_add(mb, C1)) * (va + vb + C2);
    Some(numerator / denominator)
}

/// Converts both images to luma; `None` if their sizes differ.
fn luma_pair(a: &ImageView<'_>, b: &ImageView<'_>) -> Option<(Vec<u8>, Vec<u8>)> {
    if a.width() != b.width() || a.height() != b.height() {
        return None;
    }
    Some((a.to_gray().into_data(), b.to_gray().into_data()))
}

/// Largest corner distance between `found` and `truth`, divided by the
/// diagonal of a `width` x `height` frame.
#[must_use]
pub fn normalized_corner_error(
    found: &Quadrilateral,
    truth: &Quadrilateral,
    width: u32,
    height: u32,
) -> f32 {
    found.max_corner_distance(truth) / u32_to_f32(width).hypot(u32_to_f32(height))
}

/// Gray levels below this fraction of the paper level count as ink in the line measures.
const INK_FRACTION: f64 = 0.8;

/// Half-height, in pixels, of the window that follows a line across columns.
const TRACK_RADIUS: usize = 4;

/// Least ink, as summed darkness below the ink level, for a column to show a line.
const MIN_TRACK_INK: f64 = 40.0;

/// A grayscale copy of a page with bounds-checked access.
struct Gray {
    data: Vec<u8>,
    /// Gray level below which a pixel counts as ink.
    ink_level: f64,
    width: usize,
    height: usize,
}

impl Gray {
    fn new(page: &ImageView<'_>) -> Option<Self> {
        let width = usize::try_from(page.width()).ok()?;
        let height = usize::try_from(page.height()).ok()?;
        let data = page.to_gray().into_data();
        // The page is mostly paper: its 75th percentile is the paper level.
        let mut histogram = [0_usize; 256];
        for &v in &data {
            if let Some(count) = histogram.get_mut(usize::from(v)) {
                *count = count.saturating_add(1);
            }
        }
        let quarter = data.len().checked_div(4)?;
        let mut above = 0_usize;
        let paper = (0..=255_u8)
            .rev()
            .find(|&v| {
                above = above.saturating_add(histogram.get(usize::from(v)).copied().unwrap_or(0));
                above >= quarter
            })
            .unwrap_or(u8::MAX);
        Some(Self {
            data,
            ink_level: INK_FRACTION * f64::from(paper),
            width,
            height,
        })
    }

    /// Darkness (ink level minus gray level, at least 0) at `(x, y)`.
    fn ink(&self, x: usize, y: usize) -> f64 {
        if x >= self.width {
            return 0.0;
        }
        y.checked_mul(self.width)
            .and_then(|i| i.checked_add(x))
            .and_then(|i| self.data.get(i))
            .map_or(0.0, |&v| (self.ink_level - f64::from(v)).max(0.0))
    }

    /// Ink-weighted centroid row of column `x` within [`TRACK_RADIUS`] of `y`.
    ///
    /// `None` if the column has too little ink, or ink at either end of the
    /// window, where a crossing line would pull the centroid.
    fn centroid(&self, x: usize, y: usize) -> Option<f64> {
        let from = y.saturating_sub(TRACK_RADIUS);
        let to = y
            .saturating_add(TRACK_RADIUS)
            .min(self.height.checked_sub(1)?);
        if self.ink(x, from) > 0.0 || self.ink(x, to) > 0.0 {
            return None;
        }
        let (mut weight, mut moment) = (0.0, 0.0);
        for row in from..=to {
            let ink = self.ink(x, row);
            weight += ink;
            moment = ink.mul_add(usize_to_f64(row), moment);
        }
        (weight >= MIN_TRACK_INK).then(|| moment / weight)
    }

    /// Pixel index at fraction `t` of `length`.
    fn at(length: usize, t: f64) -> usize {
        let value = t.clamp(0.0, 1.0) * usize_to_f64(length.saturating_sub(1));
        usize::try_from(f64_to_u64(value.round())).unwrap_or(0)
    }
}

/// Straightness of horizontal lines on a rectified page.
///
/// `rows` are the expected line positions as fractions of the page height.
/// Each line is picked up at the darkest row within `pitch / 2` of its
/// expected position (both fractions of the height) in column
/// `columns.0 + 0.55 (columns.1 - columns.0)`, then followed to the left
/// and right up to `columns` (fractions of the width) by the ink-weighted
/// centroid in a 9-pixel window per column. The result is the largest
/// distance of a centroid from the least-squares straight line through its
/// line, in pixels; `None` if a line is not found.
#[must_use]
pub fn line_deviation(
    page: &ImageView<'_>,
    rows: &[f64],
    pitch: f64,
    columns: (f64, f64),
) -> Option<f64> {
    let gray = Gray::new(page)?;
    let left = Gray::at(gray.width, columns.0);
    let right = Gray::at(gray.width, columns.1);
    let start = Gray::at(
        gray.width,
        0.55f64.mul_add(columns.1 - columns.0, columns.0),
    );
    let mut worst = 0.0f64;
    for &row in rows {
        let from = Gray::at(gray.height, row - pitch / 2.0);
        let to = Gray::at(gray.height, row + pitch / 2.0);
        let darkness = |y: usize| -> f64 {
            (start.saturating_sub(2)..=start.saturating_add(2))
                .map(|x| gray.ink(x, y))
                .sum()
        };
        let y0 = (from..=to).max_by(|&a, &b| darkness(a).total_cmp(&darkness(b)))?;
        let mut points = Vec::new();
        for direction in [true, false] {
            let mut y = usize_to_f64(y0);
            let mut x = start;
            loop {
                let row_index = usize::try_from(f64_to_u64(y.round())).ok()?;
                if let Some(c) = gray.centroid(x, row_index) {
                    points.push((usize_to_f64(x), c));
                    y = c;
                }
                let next = if direction {
                    x.checked_add(1)
                } else {
                    x.checked_sub(1)
                };
                match next {
                    Some(n) if (left..=right).contains(&n) => x = n,
                    _ => break,
                }
            }
        }
        worst = worst.max(line_residual(&points)?);
    }
    Some(worst)
}

/// Rows of the thin horizontal lines that cross column `column` (a fraction
/// of the width), as fractions of the height.
///
/// A line is a run of inked rows, at most `max_thickness` pixels high, in
/// the 5-pixel strip at the column. Taller runs, such as text, are left
/// out. The rows suit [`line_deviation`] with a pitch of a few pixels.
#[must_use]
pub fn thin_line_rows(page: &ImageView<'_>, column: f64, max_thickness: usize) -> Vec<f64> {
    let Some(gray) = Gray::new(page) else {
        return Vec::new();
    };
    let centre = Gray::at(gray.width, column);
    let inked = |y: usize| {
        (centre.saturating_sub(2)..=centre.saturating_add(2)).any(|x| gray.ink(x, y) > 0.0)
    };
    let height = usize_to_f64(gray.height.saturating_sub(1).max(1));
    let mut rows = Vec::new();
    let mut run_start = None;
    for y in 0..=gray.height {
        match (run_start, y < gray.height && inked(y)) {
            (None, true) => run_start = Some(y),
            (Some(start), false) => {
                let thickness = y.saturating_sub(start);
                // A run that touches the page border may be cut off.
                if thickness <= max_thickness && start > 0 && y < gray.height {
                    let middle =
                        usize_to_f64(start) + usize_to_f64(thickness.saturating_sub(1)) / 2.0;
                    rows.push(middle / height);
                }
                run_start = None;
            }
            _ => {}
        }
    }
    rows
}

/// Largest distance of `points` from their least-squares line `y = a + b x`.
fn line_residual(points: &[(f64, f64)]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let n = usize_to_f64(points.len());
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
    points
        .iter()
        .map(|&(x, y)| (y - slope.mul_add(x - mx, my)).abs())
        .max_by(f64::total_cmp)
}

/// Horizontal position error of vertical lines on a rectified page.
///
/// `positions` are the expected line positions as fractions of the page
/// width. The columns' summed darkness between the rows `band` (fractions
/// of the height) has one peak per line; the result is the largest
/// distance of a peak's centroid from its expected position, as a fraction
/// of the width. `None` if the number of peaks differs from `positions`.
#[must_use]
pub fn column_position_error(
    page: &ImageView<'_>,
    positions: &[f64],
    band: (f64, f64),
) -> Option<f64> {
    let gray = Gray::new(page)?;
    let top = Gray::at(gray.height, band.0);
    let bottom = Gray::at(gray.height, band.1);
    let profile: Vec<f64> = (0..gray.width)
        .map(|x| (top..=bottom).map(|y| gray.ink(x, y)).sum())
        .collect();
    let high = profile.iter().copied().fold(0.0, f64::max);
    let low = profile.iter().copied().fold(f64::INFINITY, f64::min);
    let threshold = f64::midpoint(high, low);
    let mut peaks = Vec::new();
    let (mut weight, mut moment) = (0.0, 0.0);
    for (x, &value) in profile.iter().chain(std::iter::once(&0.0)).enumerate() {
        if value > threshold {
            weight += value;
            moment = value.mul_add(usize_to_f64(x), moment);
        } else if weight > 0.0 {
            peaks.push(moment / weight);
            (weight, moment) = (0.0, 0.0);
        }
    }
    if peaks.len() != positions.len() {
        return None;
    }
    let width = usize_to_f64(gray.width);
    peaks
        .iter()
        .zip(positions)
        .map(|(&found, &expected)| ((found + 0.5) / width - expected).abs())
        .max_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::{ImageBuffer, PixelFormat};

    fn ramp(width: u32, height: u32, offset: u8) -> ImageBuffer {
        let data = (0..width.checked_mul(height).unwrap())
            .map(|i| {
                let value = i.wrapping_mul(7).wrapping_add(u32::from(offset));
                value.to_le_bytes()[0]
            })
            .collect();
        ImageBuffer::try_new(width, height, PixelFormat::Gray8, data).unwrap()
    }

    #[test]
    fn identical_images_are_perfect() {
        let img = ramp(32, 24, 0);
        assert!(psnr(&img.view(), &img.view()).unwrap().is_infinite());
        assert!((ssim(&img.view(), &img.view()).unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn constant_offset_lowers_psnr_to_its_known_value() {
        let a = ImageBuffer::filled(16, 16, PixelFormat::Gray8, 100).unwrap();
        let b = ImageBuffer::filled(16, 16, PixelFormat::Gray8, 110).unwrap();
        // MSE 100 gives 10 * log10(65025 / 100).
        let expected = 10.0 * 650.25f64.log10();
        assert!((psnr(&a.view(), &b.view()).unwrap() - expected).abs() < 1e-9);
    }

    #[test]
    fn unrelated_images_have_low_ssim() {
        let a = ramp(32, 32, 0);
        let b = ramp(32, 32, 128);
        assert!(ssim(&a.view(), &b.view()).unwrap() < 0.5);
    }

    #[test]
    fn different_sizes_do_not_compare() {
        let a = ramp(32, 24, 0);
        let b = ramp(24, 32, 0);
        assert_eq!(psnr(&a.view(), &b.view()), None);
        assert_eq!(ssim(&a.view(), &b.view()), None);
    }

    #[test]
    fn corner_error_is_relative_to_the_diagonal() {
        let truth = Quadrilateral::full_frame(300.0, 400.0);
        let mut found = truth;
        found.top_left.x += 5.0;
        let error = normalized_corner_error(&found, &truth, 300, 400);
        assert!((error - 0.01).abs() < 1e-6);
    }
}
