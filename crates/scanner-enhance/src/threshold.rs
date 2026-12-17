use image::GrayImage;
use imageproc::integral_image::{integral_image, integral_squared_image, sum_image_pixels};
use scanner_core::num::usize_to_f64;
use scanner_core::{ImageBuffer, ImageView, ScannerError};

/// Parameters for [`sauvola`] thresholding.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct SauvolaParams {
    /// Half-size of the square window, in pixels.
    pub window_radius: u32,
    /// Sensitivity to local contrast; 0.2 to 0.5 is typical.
    pub k: f32,
    /// Largest expected standard deviation; 128 for 8-bit images.
    pub dynamic_range: f32,
    /// Pixels at or below this level are always black; 0 turns the rule off.
    ///
    /// Inside dark areas wider than the window the local mean is dark too,
    /// so plain Sauvola turns their centre white. After illumination
    /// correction the paper is near 255, so a fixed floor marks such areas
    /// as ink.
    pub ink_level: u8,
}

impl SauvolaParams {
    /// Returns parameters with a window sized for a `width` by `height` page.
    ///
    /// The window is about 1/20 of the shorter side, so it spans a few
    /// text lines at common scan resolutions.
    #[must_use]
    pub fn for_size(width: u32, height: u32) -> Self {
        Self {
            window_radius: (width.min(height) / 40).max(7),
            ..Self::default()
        }
    }
}

impl Default for SauvolaParams {
    fn default() -> Self {
        Self {
            window_radius: 15,
            k: 0.2,
            dynamic_range: 128.0,
            ink_level: 0,
        }
    }
}

/// Converts `image` to black and white with Sauvola adaptive thresholding.
///
/// A pixel becomes white when it is brighter than
/// `mean * (1 + k * (stddev / dynamic_range - 1))` of its window. Local
/// means and variances come from integral images, so the cost does not
/// depend on the window size.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidImage`] only if the output cannot be built.
pub fn sauvola(image: &ImageView<'_>, params: &SauvolaParams) -> Result<ImageBuffer, ScannerError> {
    let gray = image.to_gray();
    let (w, h) = (gray.width(), gray.height());
    let gray =
        GrayImage::from_raw(w, h, gray.into_data()).ok_or(ScannerError::TransformationFailed)?;
    let sums = integral_image::<_, u64>(&gray);
    let squares = integral_squared_image::<_, u64>(&gray);
    let radius = params.window_radius;
    let (max_x, max_y) = (w.saturating_sub(1), h.saturating_sub(1));

    let mut out = Vec::with_capacity(gray.as_raw().len());
    for (x, y, px) in gray.enumerate_pixels() {
        let (left, top) = (x.saturating_sub(radius), y.saturating_sub(radius));
        let (right, bottom) = (
            x.saturating_add(radius).min(max_x),
            y.saturating_add(radius).min(max_y),
        );
        let count = u64::from(right.saturating_sub(left).saturating_add(1))
            .saturating_mul(u64::from(bottom.saturating_sub(top).saturating_add(1)));
        let [sum] = sum_image_pixels(&sums, left, top, right, bottom);
        let [sq] = sum_image_pixels(&squares, left, top, right, bottom);
        let to_f64 = |v: u64| usize_to_f64(usize::try_from(v).unwrap_or(usize::MAX));
        let area = to_f64(count.max(1));
        let mean = to_f64(sum) / area;
        let std = mean.mul_add(-mean, to_f64(sq) / area).max(0.0).sqrt();
        let k = f64::from(params.k);
        let threshold = mean * k.mul_add(std / f64::from(params.dynamic_range) - 1.0, 1.0);
        let value = px.0[0];
        let white = value > params.ink_level && f64::from(value) > threshold;
        out.push(if white { u8::MAX } else { 0 });
    }
    Ok(ImageBuffer::try_new(
        w,
        h,
        scanner_core::PixelFormat::Gray8,
        out,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::PixelFormat;

    #[test]
    fn separates_text_under_a_gradient() {
        // Background brightens left to right; a dark stroke sits at x = 50..53.
        let (w, h) = (100_u32, 40_u32);
        let mut data = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let bg = 90 + u8::try_from(x).unwrap();
                data.push(if (50..53).contains(&x) { bg / 3 } else { bg });
            }
        }
        let img = ImageBuffer::try_new(w, h, PixelFormat::Gray8, data).unwrap();
        let out = sauvola(
            &img.view(),
            &SauvolaParams {
                window_radius: 8,
                ..SauvolaParams::default()
            },
        )
        .unwrap();
        let row: Vec<u8> = out.view().rows().nth(20).unwrap().to_vec();
        assert_eq!(&row[50..53], &[0, 0, 0]);
        assert!(row[..45].iter().all(|&v| v == 255));
        assert!(row[58..].iter().all(|&v| v == 255));
    }

    #[test]
    fn ink_level_fills_wide_dark_areas() {
        let mut img = ImageBuffer::filled(60, 60, PixelFormat::Gray8, 250).unwrap();
        for row in img.rows_mut().skip(10).take(40) {
            row[10..50].fill(20);
        }
        let params = SauvolaParams {
            window_radius: 5,
            ..SauvolaParams::default()
        };
        let plain = sauvola(&img.view(), &params).unwrap();
        assert_eq!(
            plain.view().pixel(30, 30),
            Some(&[255][..]),
            "plain Sauvola hollows the block"
        );
        let floored = sauvola(
            &img.view(),
            &SauvolaParams {
                ink_level: 100,
                ..params
            },
        )
        .unwrap();
        assert_eq!(floored.view().pixel(30, 30), Some(&[0][..]));
        assert_eq!(floored.view().pixel(2, 2), Some(&[255][..]));
    }
}
