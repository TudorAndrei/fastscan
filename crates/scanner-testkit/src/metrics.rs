//! Image and corner comparison metrics (specification section 16.3).
//!
//! Images are compared on their luma, so a color and a grayscale rendering
//! of the same page compare as equal.

use scanner_core::num::{u32_to_f32, usize_to_f64};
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
