use scanner_core::num::{u32_to_f32, usize_to_f32};
use scanner_core::{ImageBuffer, ImageView, Limits, Point, Quadrilateral, ScannerError};

use crate::homography::Homography;
use crate::page::{PageAspect, estimate_output_size};
use crate::sampler::Sampler;

/// Pixel interpolation used when resampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum Interpolation {
    /// Weighted average of the four nearest pixels. Fast and smooth.
    #[default]
    Bilinear,
    /// Catmull-Rom cubic over sixteen pixels. Sharper and about 3x slower.
    Bicubic,
}

/// Options for [`rectify`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct RectifyOptions {
    /// Aspect ratio of the output page.
    pub aspect: PageAspect,
    /// Resampling filter.
    pub interpolation: Interpolation,
}

/// Corners may lie this many pixels outside the frame after manual adjustment.
const EDGE_TOLERANCE: f32 = 2.0;

/// Smallest accepted document area, in square pixels.
const MIN_AREA: f32 = 64.0;

/// Checks `image` against `limits` and `corners` against the frame.
///
/// # Errors
///
/// [`ScannerError::ImageTooLarge`] for an oversized image and
/// [`ScannerError::InvalidGeometry`] for corners that are not a convex
/// quadrilateral of at least [`MIN_AREA`] inside the frame.
pub fn check_corners(
    image: &ImageView<'_>,
    corners: &Quadrilateral,
    limits: &Limits,
) -> Result<(), ScannerError> {
    limits.check(image)?;
    let frame_w = u32_to_f32(image.width());
    let frame_h = u32_to_f32(image.height());
    let inside = corners.corners().iter().all(|p| {
        p.x.is_finite()
            && p.y.is_finite()
            && (-EDGE_TOLERANCE..=frame_w + EDGE_TOLERANCE).contains(&p.x)
            && (-EDGE_TOLERANCE..=frame_h + EDGE_TOLERANCE).contains(&p.y)
    });
    if !inside || !corners.is_convex() || corners.area() < MIN_AREA {
        return Err(ScannerError::InvalidGeometry);
    }
    Ok(())
}

/// Warps the region inside `corners` onto a flat rectangular page.
///
/// Each output pixel is mapped back into `image` through the inverse
/// homography and interpolated, so the output has no holes.
///
/// # Errors
///
/// - [`ScannerError::InvalidGeometry`] if the corners are not a convex
///   quadrilateral inside the image, or are too small.
/// - [`ScannerError::ImageTooLarge`] if the output exceeds `limits`.
#[expect(
    clippy::suboptimal_flops,
    reason = "WASM has no fused multiply-add; mul_add per pixel becomes a slow libm call"
)]
pub fn rectify(
    image: ImageView<'_>,
    corners: &Quadrilateral,
    options: &RectifyOptions,
    limits: &Limits,
) -> Result<ImageBuffer, ScannerError> {
    check_corners(&image, corners, limits)?;
    let (out_w, out_h) = estimate_output_size(corners, options.aspect);
    limits.check_dimensions(out_w, out_h)?;

    let target = Quadrilateral::full_frame(u32_to_f32(out_w), u32_to_f32(out_h));
    // Inverse mapping: output plane -> source image.
    let h = Homography::from_correspondences(&target.corners(), &corners.corners())?.to_rows();
    let [[h00, h01, h02], [h10, h11, h12], [h20, h21, h22]] = h;

    let sampler = Sampler::new(&image);
    let mut out = ImageBuffer::filled(out_w, out_h, image.format(), 0)?;
    let channels = sampler.channels();
    out.for_each_row_mut(
        || (),
        |(), y, row| {
            let v = f64::from(usize_to_f32(y)) + 0.5;
            let (bx, by, bw) = (
                h01.mul_add(v, h02),
                h11.mul_add(v, h12),
                h21.mul_add(v, h22),
            );
            for (x, px) in row.chunks_exact_mut(channels).enumerate() {
                let u = f64::from(usize_to_f32(x)) + 0.5;
                let w = h20 * u + bw;
                if w.abs() <= f64::EPSILON {
                    continue;
                }
                let src = Point::new(
                    scanner_core::num::f64_to_f32((h00 * u + bx) / w),
                    scanner_core::num::f64_to_f32((h10 * u + by) / w),
                );
                match options.interpolation {
                    Interpolation::Bilinear => sampler.bilinear(src.x, src.y, px),
                    Interpolation::Bicubic => sampler.bicubic(src.x, src.y, px),
                }
            }
        },
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::PixelFormat;

    /// Gradient image: value = x + y, so rectifying the full frame is the identity.
    fn gradient(w: u32, h: u32) -> ImageBuffer {
        let mut img = ImageBuffer::filled(w, h, PixelFormat::Gray8, 0).unwrap();
        for (y, row) in img.rows_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                *v = u8::try_from(x.wrapping_add(y) % 256).unwrap();
            }
        }
        img
    }

    #[test]
    fn full_frame_is_identity() {
        let img = gradient(64, 48);
        let quad = Quadrilateral::full_frame(64.0, 48.0);
        let out = rectify(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            &Limits::new(),
        )
        .unwrap();
        assert_eq!((out.width(), out.height()), (64, 48));
        assert_eq!(out.data(), img.data());
    }

    #[test]
    fn bicubic_full_frame_is_identity() {
        let img = gradient(32, 32);
        let quad = Quadrilateral::full_frame(32.0, 32.0);
        let opts = RectifyOptions {
            interpolation: Interpolation::Bicubic,
            ..RectifyOptions::default()
        };
        let out = rectify(img.view(), &quad, &opts, &Limits::new()).unwrap();
        assert_eq!(out.data(), img.data());
    }

    #[test]
    fn rejects_corners_outside_image() {
        let img = gradient(16, 16);
        let quad = Quadrilateral::full_frame(40.0, 40.0);
        let err = rectify(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            &Limits::new(),
        )
        .unwrap_err();
        assert_eq!(err, ScannerError::InvalidGeometry);
    }

    #[test]
    fn rejects_output_over_limit() {
        let img = gradient(64, 64);
        let quad = Quadrilateral::full_frame(64.0, 64.0);
        let limits = Limits {
            max_dimension: 32,
            ..Limits::new()
        };
        let small = rectify(img.view(), &quad, &RectifyOptions::default(), &limits);
        assert!(matches!(small, Err(ScannerError::ImageTooLarge { .. })));
    }

    #[test]
    fn crops_inner_rectangle() {
        let img = gradient(64, 64);
        let quad = Quadrilateral::full_frame(20.0, 10.0).scaled(1.0, 1.0);
        let shifted =
            Quadrilateral::from_unordered(quad.corners().map(|p| Point::new(p.x + 8.0, p.y + 4.0)));
        let out = rectify(
            img.view(),
            &shifted,
            &RectifyOptions::default(),
            &Limits::new(),
        )
        .unwrap();
        assert_eq!((out.width(), out.height()), (20, 10));
        assert_eq!(out.view().pixel(0, 0), Some(&[12][..]));
    }
}
