use scanner_core::num::{f32_to_u8, f64_to_f32, usize_to_f64};
use scanner_core::{ImageBuffer, ImageView, PixelFormat, luma};

/// Applies `lut` to every color channel of `image`; alpha is kept.
fn apply_lut(image: &ImageView<'_>, lut: &[u8; 256]) -> ImageBuffer {
    apply_channel_luts(image, &[lut, lut, lut])
}

fn apply_channel_luts(image: &ImageView<'_>, luts: &[&[u8; 256]; 3]) -> ImageBuffer {
    let mut out = image.to_buffer();
    let channels = out.format().channels();
    for px in out.data_mut().chunks_exact_mut(channels) {
        for (value, lut) in px.iter_mut().zip(luts.iter()) {
            *value = lut.get(usize::from(*value)).copied().unwrap_or(*value);
        }
    }
    out
}

fn build_lut(map: impl Fn(f32) -> f32) -> [u8; 256] {
    let mut lut = [0_u8; 256];
    for (i, slot) in (0_u8..=255).zip(lut.iter_mut()) {
        *slot = f32_to_u8(map(f32::from(i)));
    }
    lut
}

/// Shifts brightness and scales contrast around mid-gray.
///
/// `brightness` and `contrast` are in `-1.0..=1.0`; values outside are clamped.
#[must_use]
pub fn adjust_brightness_contrast(
    image: &ImageView<'_>,
    brightness: f32,
    contrast: f32,
) -> ImageBuffer {
    let offset = brightness.clamp(-1.0, 1.0) * 255.0;
    // Positive values raise the gain up to 4x, negative values lower it to 0.
    let contrast = contrast.clamp(-1.0, 1.0);
    let gain = if contrast >= 0.0 {
        3.0f32.mul_add(contrast, 1.0)
    } else {
        contrast + 1.0
    };
    let lut = build_lut(|v| (v - 127.5).mul_add(gain, 127.5) + offset);
    apply_lut(image, &lut)
}

/// Returns the gray levels at the `low` and `high` fractions of the histogram.
fn percentiles(hist: &[u64; 256], total: u64, low: f32, high: f32) -> (u8, u8) {
    let find = |fraction: f32| -> u8 {
        let target =
            f64::from(fraction) * usize_to_f64(usize::try_from(total).unwrap_or(usize::MAX));
        let mut acc = 0_u64;
        for (level, count) in (0_u8..=255).zip(hist.iter()) {
            acc = acc.saturating_add(*count);
            if usize_to_f64(usize::try_from(acc).unwrap_or(usize::MAX)) >= target {
                return level;
            }
        }
        u8::MAX
    };
    (find(low), find(high))
}

fn luma_histogram(image: &ImageView<'_>) -> ([u64; 256], u64) {
    let mut hist = [0_u64; 256];
    let mut total = 0_u64;
    let channels = image.format().channels();
    for row in image.rows() {
        for px in row.chunks_exact(channels) {
            let y = match *px {
                [v] => v,
                [r, g, b] | [r, g, b, _] => luma(r, g, b),
                _ => continue,
            };
            if let Some(bin) = hist.get_mut(usize::from(y)) {
                *bin = bin.saturating_add(1);
                total = total.saturating_add(1);
            }
        }
    }
    (hist, total)
}

/// Stretches contrast so the darkest 0.5% and brightest 0.5% of pixels clip.
///
/// One curve, computed on luminance, is applied to every channel so colors
/// do not shift.
#[must_use]
pub fn auto_contrast(image: &ImageView<'_>) -> ImageBuffer {
    let (hist, total) = luma_histogram(image);
    let (lo, hi) = percentiles(&hist, total, 0.005, 0.995);
    if hi <= lo {
        return image.to_buffer();
    }
    let (lo, hi) = (f32::from(lo), f32::from(hi));
    let lut = build_lut(|v| (v - lo) * 255.0 / (hi - lo));
    apply_lut(image, &lut)
}

/// Balances color so the brightest pixels, assumed to be paper, become neutral.
///
/// Each channel is scaled so the mean of the brightest 5% of pixels maps
/// to 255. Grayscale images are returned unchanged.
#[must_use]
pub fn white_balance(image: &ImageView<'_>) -> ImageBuffer {
    if image.format() == PixelFormat::Gray8 {
        return image.to_buffer();
    }
    let (hist, total) = luma_histogram(image);
    let (_, bright) = percentiles(&hist, total, 0.0, 0.95);
    let mut sums = [0.0_f64; 3];
    let mut count = 0_usize;
    for row in image.rows() {
        for px in row.chunks_exact(image.format().channels()) {
            if let [r, g, b, ..] = *px
                && luma(r, g, b) >= bright
            {
                for (sum, v) in sums.iter_mut().zip([r, g, b]) {
                    *sum += f64::from(v);
                }
                count = count.saturating_add(1);
            }
        }
    }
    if count == 0 {
        return image.to_buffer();
    }
    let n = usize_to_f64(count);
    let gains = sums.map(|s| {
        let mean = s / n;
        if mean > 1.0 {
            f64_to_f32(255.0 / mean)
        } else {
            1.0
        }
    });
    let [r, g, b] = gains.map(|gain| build_lut(move |v| v * gain));
    apply_channel_luts(image, &[&r, &g, &b])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(data: Vec<u8>) -> ImageBuffer {
        let w = u32::try_from(data.len()).unwrap();
        ImageBuffer::try_new(w, 1, PixelFormat::Gray8, data).unwrap()
    }

    #[test]
    fn auto_contrast_spans_full_range() {
        let img = gray((100..=150).collect());
        let out = auto_contrast(&img.view());
        assert_eq!(out.data().iter().min(), Some(&0));
        assert_eq!(out.data().iter().max(), Some(&255));
    }

    #[test]
    fn neutral_adjustment_is_identity() {
        let img = gray((0..=255).collect());
        assert_eq!(adjust_brightness_contrast(&img.view(), 0.0, 0.0), img);
    }

    #[test]
    fn brightness_raises_levels() {
        let img = gray(vec![10, 100]);
        let out = adjust_brightness_contrast(&img.view(), 0.2, 0.0);
        assert_eq!(out.data(), &[61, 151]);
    }

    #[test]
    fn white_balance_neutralises_tinted_paper() {
        let mut data = Vec::new();
        for _ in 0..100 {
            data.extend_from_slice(&[230, 210, 180]);
        }
        let img = ImageBuffer::try_new(100, 1, PixelFormat::Rgb8, data).unwrap();
        let out = white_balance(&img.view());
        assert_eq!(out.view().pixel(0, 0), Some(&[255, 255, 255][..]));
    }

    proptest::proptest! {
        #[test]
        fn contrast_lut_is_monotonic(c in -1.0f32..1.0, b in -1.0f32..1.0) {
            let img = gray((0..=255).collect());
            let out = adjust_brightness_contrast(&img.view(), b, c);
            proptest::prop_assert!(out.data().windows(2).all(|w| w.first() <= w.get(1)));
        }
    }
}
