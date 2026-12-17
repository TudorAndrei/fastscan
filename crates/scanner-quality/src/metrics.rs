use imageproc::filter::laplacian_filter;
use scanner_core::num::{f64_to_f32, usize_to_f64};
use scanner_core::{ImageView, ScannerError};
use scanner_vision::downscale_gray;

/// A problem that makes a frame unsuitable for capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum QualityIssue {
    /// The frame is out of focus or has motion blur.
    Blurry,
    /// Too many pixels are blown out by reflections.
    Glare,
    /// The frame is underexposed.
    TooDark,
    /// The frame is overexposed.
    TooBright,
}

/// Limits used by [`assess`] to flag [`QualityIssue`]s.
///
/// These are starting values; calibrate them with real photographs.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct QualityOptions {
    /// Longest side of the analysis frame, in pixels.
    pub analysis_size: u32,
    /// Smallest Laplacian variance accepted as sharp.
    pub min_sharpness: f32,
    /// Largest accepted fraction of near-white pixels.
    pub max_glare_ratio: f32,
    /// Gray level at or above which a pixel counts as glare.
    pub glare_level: u8,
    /// Smallest accepted mean brightness, in `0.0..=1.0`.
    pub min_brightness: f32,
    /// Largest accepted mean brightness, in `0.0..=1.0`.
    pub max_brightness: f32,
}

impl Default for QualityOptions {
    fn default() -> Self {
        Self {
            analysis_size: 640,
            min_sharpness: 100.0,
            max_glare_ratio: 0.05,
            glare_level: 250,
            min_brightness: 0.15,
            max_brightness: 0.95,
        }
    }
}

/// Quality measurements for one frame.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct ScanQuality {
    /// Variance of the Laplacian; higher is sharper.
    pub sharpness: f32,
    /// Fraction of pixels at or above the glare level.
    pub glare_ratio: f32,
    /// Mean gray level in `0.0..=1.0`.
    pub brightness: f32,
    /// Problems found, empty when the frame is acceptable.
    pub issues: Vec<QualityIssue>,
}

impl ScanQuality {
    /// Returns `true` if no issue was found.
    #[must_use]
    pub const fn is_acceptable(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Measures sharpness, glare and brightness of `image`.
///
/// The image is analysed in grayscale at `options.analysis_size`, so the
/// sharpness value is comparable between frames of different resolution.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidGeometry`] if `analysis_size` is zero.
pub fn assess(
    image: &ImageView<'_>,
    options: &QualityOptions,
) -> Result<ScanQuality, ScannerError> {
    let frame = downscale_gray(image, options.analysis_size)?;
    let gray = frame.image.as_raw();
    let count = usize_to_f64(gray.len().max(1));

    let sum: u64 = gray.iter().map(|&v| u64::from(v)).sum();
    let glare = gray.iter().filter(|&&v| v >= options.glare_level).count();
    let brightness =
        f64_to_f32(usize_to_f64(usize::try_from(sum).unwrap_or(usize::MAX)) / count / 255.0);
    let glare_ratio = f64_to_f32(usize_to_f64(glare) / count);

    let laplacian = laplacian_filter(&frame.image);
    let values = laplacian.as_raw();
    let mean = values.iter().map(|&v| f64::from(v)).sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|&v| {
            let d = f64::from(v) - mean;
            d * d
        })
        .sum::<f64>()
        / count;
    let sharpness = f64_to_f32(variance);

    let mut issues = Vec::new();
    if sharpness < options.min_sharpness {
        issues.push(QualityIssue::Blurry);
    }
    if glare_ratio > options.max_glare_ratio {
        issues.push(QualityIssue::Glare);
    }
    if brightness < options.min_brightness {
        issues.push(QualityIssue::TooDark);
    } else if brightness > options.max_brightness {
        issues.push(QualityIssue::TooBright);
    }
    Ok(ScanQuality {
        sharpness,
        glare_ratio,
        brightness,
        issues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::{ImageBuffer, PixelFormat};

    fn checkerboard(size: u32) -> ImageBuffer {
        let mut img = ImageBuffer::filled(size, size, PixelFormat::Gray8, 0).unwrap();
        for (y, row) in img.rows_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                *v = if (x / 4).wrapping_add(y / 4).is_multiple_of(2) {
                    40
                } else {
                    210
                };
            }
        }
        img
    }

    #[test]
    fn sharp_pattern_is_acceptable() {
        let q = assess(&checkerboard(256).view(), &QualityOptions::default()).unwrap();
        assert!(q.is_acceptable(), "{q:?}");
    }

    #[test]
    fn flat_frame_is_blurry() {
        let img = ImageBuffer::filled(256, 256, PixelFormat::Gray8, 128).unwrap();
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert_eq!(q.issues, vec![QualityIssue::Blurry]);
    }

    #[test]
    fn white_frame_has_glare() {
        let img = ImageBuffer::filled(64, 64, PixelFormat::Rgb8, 255).unwrap();
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert!(q.issues.contains(&QualityIssue::Glare));
        assert!(q.issues.contains(&QualityIssue::TooBright));
    }

    #[test]
    fn dark_frame_is_flagged() {
        let img = ImageBuffer::filled(64, 64, PixelFormat::Gray8, 10).unwrap();
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert!(q.issues.contains(&QualityIssue::TooDark));
    }
}
