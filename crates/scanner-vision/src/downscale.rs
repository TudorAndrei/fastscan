use image::GrayImage;
use scanner_core::num::u32_to_usize;
use scanner_core::{ImageView, ScannerError, luma};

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
                    [r, g, b] | [r, g, b, _] => luma(r, g, b),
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
    fn small_image_is_kept() {
        let img = ImageBuffer::filled(30, 20, PixelFormat::Rgb8, 90).unwrap();
        let frame = downscale_gray(&img.view(), 640).unwrap();
        assert_eq!(
            (frame.image.width(), frame.image.height(), frame.factor),
            (30, 20, 1)
        );
    }
}
