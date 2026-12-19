use image::GrayImage;
use scanner_core::num::u32_to_usize;
use scanner_core::{ImageView, ScannerError, luma as luma_of};

/// A grayscale analysis frame and its scale relative to the source image.
#[derive(Debug, Clone)]
pub struct GrayFrame {
    /// The downscaled grayscale pixels.
    pub image: GrayImage,
    /// Source pixels per frame pixel along each axis (an integer `>= 1`).
    pub factor: u32,
}

/// Source pixels per analysis pixel when the longer side is shrunk to at most `max_side`.
pub fn scale_factor(width: u32, height: u32, max_side: u32) -> u32 {
    width.max(height).div_ceil(max_side.max(1)).max(1)
}

/// Converts `image` to grayscale and shrinks it so its longer side is at most `max_side`.
///
/// The shrink uses integer-factor area averaging, which is fast and avoids
/// aliasing. A factor of 1 means no downscaling.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidGeometry`] if `max_side` is zero.
pub fn downscale_gray(image: &ImageView<'_>, max_side: u32) -> Result<GrayFrame, ScannerError> {
    if max_side == 0 {
        return Err(ScannerError::InvalidGeometry);
    }
    let factor = scale_factor(image.width(), image.height(), max_side);
    let out_w = image.width().checked_div(factor).unwrap_or(1).max(1);
    let out_h = image.height().checked_div(factor).unwrap_or(1).max(1);
    let channels = image.format().channels();
    let block = u32_to_usize(factor);
    let area = factor.saturating_mul(factor).max(1);

    let mut sums = vec![0_u32; u32_to_usize(out_w)];
    let mut out = Vec::with_capacity(u32_to_usize(out_w).saturating_mul(u32_to_usize(out_h)));
    for (y, row) in image
        .rows()
        .take(u32_to_usize(out_h).saturating_mul(block))
        .enumerate()
    {
        let pixels = row.chunks_exact(channels).collect::<Vec<_>>();
        for (sum, chunk) in sums.iter_mut().zip(pixels.chunks_exact(block)) {
            for px in chunk {
                let value = match **px {
                    [v] => v,
                    [r, g, b] | [r, g, b, _] => luma_of(r, g, b),
                    _ => 0,
                };
                *sum = sum.saturating_add(u32::from(value));
            }
        }
        if y.wrapping_add(1).checked_rem(block) == Some(0) {
            out.extend(
                sums.iter()
                    .map(|s| u8::try_from(s.checked_div(area).unwrap_or(0)).unwrap_or(u8::MAX)),
            );
            sums.fill(0);
        }
    }
    let image = GrayImage::from_raw(out_w, out_h, out).ok_or(ScannerError::TransformationFailed)?;
    Ok(GrayFrame { image, factor })
}

/// A downscaled analysis frame with luminance and two color planes.
#[derive(Debug, Clone)]
pub struct ColorFrame {
    /// Luminance, as from [`downscale_gray`].
    pub luma: GrayImage,
    /// Blue and red difference planes (`128 + 2 (B - Y)` and `128 + 2 (R - Y)`),
    /// or `None` for a gray source.
    pub chroma: Option<[GrayImage; 2]>,
    /// Source pixels per frame pixel along each axis.
    pub factor: u32,
}

/// Gain of the color difference planes. A white page and a pale desk often
/// differ more in color than in brightness.
const CHROMA_GAIN: i64 = 2;

/// Converts `image` to luminance and color difference planes and shrinks
/// them with integer-factor area averaging, as [`downscale_gray`] does.
pub fn downscale_color(image: &ImageView<'_>, max_side: u32) -> Result<ColorFrame, ScannerError> {
    let channels = image.format().channels();
    if channels < 3 {
        let GrayFrame {
            image: luma,
            factor,
        } = downscale_gray(image, max_side)?;
        return Ok(ColorFrame {
            luma,
            chroma: None,
            factor,
        });
    }
    if max_side == 0 {
        return Err(ScannerError::InvalidGeometry);
    }
    let factor = scale_factor(image.width(), image.height(), max_side);
    let out_w = image.width().checked_div(factor).unwrap_or(1).max(1);
    let out_h = image.height().checked_div(factor).unwrap_or(1).max(1);
    let block = u32_to_usize(factor);
    let area = factor.saturating_mul(factor).max(1);
    // Sums of luminance, blue and red per output pixel of the current block row.
    let mut sums = vec![[0_u32; 3]; u32_to_usize(out_w)];
    let len = u32_to_usize(out_w).saturating_mul(u32_to_usize(out_h));
    let (mut luma, mut blue, mut red) = (
        Vec::with_capacity(len),
        Vec::with_capacity(len),
        Vec::with_capacity(len),
    );
    let block_bytes = block.saturating_mul(channels);
    for (y, row) in image
        .rows()
        .take(u32_to_usize(out_h).saturating_mul(block))
        .enumerate()
    {
        for (sum, chunk) in sums.iter_mut().zip(row.chunks_exact(block_bytes)) {
            for px in chunk.chunks_exact(channels) {
                if let [r, g, b, ..] = *px {
                    let [sl, sb, sr] = sum;
                    *sl = sl.saturating_add(u32::from(luma_of(r, g, b)));
                    *sb = sb.saturating_add(u32::from(b));
                    *sr = sr.saturating_add(u32::from(r));
                }
            }
        }
        if y.wrapping_add(1).checked_rem(block) == Some(0) {
            for &[sl, sb, sr] in &sums {
                let mean = |s: u32| s.checked_div(area).unwrap_or(0);
                let y_value = mean(sl);
                luma.push(u8::try_from(y_value).unwrap_or(u8::MAX));
                let plane = |c: u32| {
                    let diff = i64::from(c).saturating_sub(i64::from(y_value));
                    u8::try_from(
                        diff.saturating_mul(CHROMA_GAIN)
                            .saturating_add(128)
                            .clamp(0, 255),
                    )
                    .unwrap_or(128)
                };
                blue.push(plane(mean(sb)));
                red.push(plane(mean(sr)));
            }
            sums.fill([0; 3]);
        }
    }
    let plane =
        |data| GrayImage::from_raw(out_w, out_h, data).ok_or(ScannerError::TransformationFailed);
    Ok(ColorFrame {
        luma: plane(luma)?,
        chroma: Some([plane(blue)?, plane(red)?]),
        factor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::{ImageBuffer, PixelFormat};

    #[test]
    fn averages_blocks() {
        let data = vec![0, 100, 50, 50, 200, 100, 50, 50];
        let img = ImageBuffer::try_new(4, 2, PixelFormat::Gray8, data).unwrap();
        let frame = downscale_gray(&img.view(), 2).unwrap();
        assert_eq!(frame.factor, 2);
        assert_eq!(frame.image.as_raw(), &vec![100, 50]);
    }

    #[test]
    fn color_planes_separate_hues_of_equal_brightness() {
        // Blue-white and beige pixels of nearly the same luminance.
        let data = [[200, 200, 235], [215, 200, 175]].repeat(2).concat();
        let img = ImageBuffer::try_new(2, 2, PixelFormat::Rgb8, data).unwrap();
        let frame = downscale_color(&img.view(), 2).unwrap();
        assert_eq!(frame.factor, 1);
        let [blue, red] = frame.chroma.unwrap();
        let luma = frame.luma.as_raw();
        assert!(luma[0].abs_diff(luma[1]) <= 4, "{luma:?}");
        assert!(
            blue.as_raw()[0].abs_diff(blue.as_raw()[1]) > 60,
            "{:?}",
            blue.as_raw()
        );
        assert!(red.as_raw()[1] > red.as_raw()[0]);
    }

    #[test]
    fn gray_source_has_no_color_planes() {
        let img = ImageBuffer::filled(8, 8, PixelFormat::Gray8, 90).unwrap();
        assert!(downscale_color(&img.view(), 4).unwrap().chroma.is_none());
    }

    #[test]
    fn small_image_is_kept() {
        let img = ImageBuffer::filled(30, 20, PixelFormat::Rgb8, 90).unwrap();
        let frame = downscale_gray(&img.view(), 640).unwrap();
        assert_eq!(
            (frame.image.width(), frame.image.height(), frame.factor),
            (30, 20, 1)
        );
    }
}
