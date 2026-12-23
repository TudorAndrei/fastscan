//! Curved book page correction (dewarping).
//!
//! # Method
//!
//! The page is modelled as a *generalized cylinder*: it bends only across
//! its width, and its *rulings* (the straight lines on the paper from the
//! top edge to the bottom edge, parallel to the spine) stay straight. This
//! holds for an open book and for a page lifted along one side. The model
//! follows the boundary-based cylinder of Cao, Ding and Liu, "Rectifying the
//! bound document image captured by the camera: a model based approach"
//! (ICDAR 2003), with the page boundaries instead of text lines as the input.
//!
//! 1. The homography of the four corners maps a *plane frame* (the size
//!    that [`crate::estimate_output_size`] measures) onto the photo, as for
//!    a flat page. The corners of a cylindrical page lie in one plane, so
//!    the homography is exact for that plane.
//! 2. In the plane frame, every ruling is a vertical line: the projection of
//!    a line parallel to a plane onto that plane, from the camera centre,
//!    keeps the line's direction. Points along a ruling project affinely.
//! 3. The top and bottom page edges are found by a search across the
//!    straight sides (strongest paper-to-background step at 64 positions,
//!    with only background beyond it) and fitted by least squares with
//!    outlier rejection to `s (1 - s) (a + b s + c s^2)`, which is zero at
//!    the corners.
//! 4. Each output column is one ruling; each output row interpolates
//!    linearly between the ruling's top and bottom edge points. This makes
//!    text lines straight whatever the camera. When both edges are straight,
//!    the mapping is exactly the corner homography.
//! 5. The ruling length gives the height of the ruling above the corner
//!    plane, with the camera distance from the homography and an assumed
//!    focal length (see `surface::FOCAL_FRACTION`). The output columns are
//!    spaced by arc length on that profile, which undoes the horizontal
//!    compression where the page turns away from the camera.
//!
//! When the top or bottom edge is not found (the page fills the photo),
//! the text lines give both edge curves instead (module `lines`). On each
//! ruling, a text line lies at a fixed fraction between the top and bottom
//! edges, so the lines are mixes of the two edge curves, and one 8 x 8
//! linear least-squares fit recovers them. These edge curves also have a
//! tilt, because they are page lines outside the photo, not through its
//! corners.
//!
//! Text-line optimizers, such as Zucker's cubic-sheet "page dewarp"
//! (2016), fit a surface and the camera pose with a nonlinear optimizer
//! over hundreds of parameters. The linear fit here needs no starting
//! point and costs about 5 ms at any photo size.
//!
//! # Limits
//!
//! - The top and bottom page edges must be visible against a darker
//!   background, within 12% of the page height of the straight sides, or
//!   the page must hold at least six text lines that cover 30% of its
//!   height.
//! - The left and right sides are rulings: a spread must be cropped to one
//!   page (the spine is then the left or right side). For a page that fills
//!   the photo, the photo sides must be about parallel to the spine.
//! - Pages that also bend along their height (a curled corner) are not
//!   modelled.

mod edges;
mod lines;
mod surface;

use scanner_core::num::f64_to_f32;
use scanner_core::{ImageBuffer, ImageView, Limits, Quadrilateral, ScannerError};

use crate::homography::Homography;
use crate::page::{PageAspect, estimate_output_size, fit_aspect};
use crate::rectify::{RectifyOptions, check_corners, rectify};
use edges::{LumaSampler, Side, edge_samples, fit_curve};
use lines::text_line_edges;
use surface::{Camera, PageSurface, image_size};

/// When to correct a curved page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum Dewarp {
    /// Flat page: the corner homography only.
    #[default]
    Off,
    /// Correct the page if its edges, found or given by the text lines,
    /// bend by more than [`AUTO_CURVATURE`] of the page height.
    Auto,
    /// Correct the page whenever both edges are found or the text lines
    /// give them.
    On,
}

/// Smallest edge bend, as a fraction of the page height, that
/// [`Dewarp::Auto`] corrects. Flat pages measure below 0.2%.
pub const AUTO_CURVATURE: f32 = 0.006;

/// What [`rectify_page`] did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct DewarpReport {
    /// `true` if the curved-page model was used, `false` for the plain homography.
    pub applied: bool,
    /// Largest bend of the top or bottom edge (found, or given by the text
    /// lines), as a fraction of the page height. Zero when correction was
    /// off or neither the edges nor the text lines gave a curve.
    pub curvature: f32,
}

/// Fits the curved page surface inside `corners`: from the top and bottom
/// page edges, or from the text lines when an edge is not found. `None`
/// if neither gives a surface.
fn fit_surface(image: &ImageView<'_>, corners: &Quadrilateral) -> Option<PageSurface> {
    let (width, height) = estimate_output_size(corners, PageAspect::Auto);
    let (width, height) = (f64::from(width), f64::from(height));
    let plane = Quadrilateral::full_frame(f64_to_f32(width), f64_to_f32(height));
    let map = Homography::from_correspondences(&plane.corners(), &corners.corners())
        .ok()?
        .to_rows();
    let luma = LumaSampler::new(image);
    let edges = fit_curve(&edge_samples(&luma, &map, width, height, Side::Top)).and_then(|top| {
        fit_curve(&edge_samples(&luma, &map, width, height, Side::Bottom))
            .map(|bottom| (top, bottom))
    });
    let (top, bottom) = edges.or_else(|| text_line_edges(&luma, &map, width, height))?;
    let (image_width, image_height) = image_size(image);
    let camera = Camera::from_homography(&map, image_width, image_height);
    PageSurface::new(map, width, height, top, bottom, camera)
}

/// Warps the page inside `corners` to a flat image, correcting a curved
/// page as `dewarp` asks; see the [module documentation](self) for the
/// method.
///
/// With [`Dewarp::Off`], or when the page is flat (for
/// [`Dewarp::Auto`]) or neither its edges nor its text lines give a curve,
/// this is [`rectify`].
/// The corrected page is as wide as the unrolled paper; a fixed
/// `options.aspect` applies as for [`rectify`].
///
/// # Errors
///
/// The errors of [`rectify`].
pub fn rectify_page(
    image: ImageView<'_>,
    corners: &Quadrilateral,
    options: &RectifyOptions,
    dewarp: Dewarp,
    limits: &Limits,
) -> Result<(ImageBuffer, DewarpReport), ScannerError> {
    if dewarp == Dewarp::Off {
        return rectify(image, corners, options, limits)
            .map(|page| (page, DewarpReport::default()));
    }
    check_corners(&image, corners, limits)?;
    let surface = fit_surface(&image, corners);
    let curvature = surface.as_ref().map_or(0.0, |s| f64_to_f32(s.curvature()));
    let surface = surface.filter(|_| dewarp == Dewarp::On || curvature >= AUTO_CURVATURE);
    let Some(surface) = surface else {
        let page = rectify(image, corners, options, limits)?;
        return Ok((
            page,
            DewarpReport {
                applied: false,
                curvature,
            },
        ));
    };
    let (_, height) = surface.plane_size();
    let (out_width, out_height) = fit_aspect(
        f64_to_f32(surface.arc_width()),
        f64_to_f32(height),
        options.aspect,
    );
    limits.check_dimensions(out_width, out_height)?;
    let page = surface.render(&image, out_width, out_height, options.interpolation)?;
    Ok((
        page,
        DewarpReport {
            applied: true,
            curvature,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::edges::EdgeCurve;
    use super::*;
    use crate::rectify::Interpolation;
    use scanner_core::num::{u32_to_f32, usize_to_f32};
    use scanner_core::{PixelFormat, Point};

    /// A bright page with a few dark horizontal and vertical bars, on a dark desk.
    fn photo(corners: &Quadrilateral, w: u32, h: u32) -> ImageBuffer {
        let target = Quadrilateral::full_frame(1.0, 1.0);
        let to_page =
            Homography::from_correspondences(&corners.corners(), &target.corners()).unwrap();
        let mut img = ImageBuffer::filled(w, h, PixelFormat::Rgb8, 0).unwrap();
        let row_bytes = img.row_bytes();
        for (y, row) in img.data_mut().chunks_exact_mut(row_bytes).enumerate() {
            for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let p = Point::new(usize_to_f32(x) + 0.5, usize_to_f32(y) + 0.5);
                let q = to_page.apply(p).unwrap();
                let value = if (0.0..=1.0).contains(&q.x) && (0.0..=1.0).contains(&q.y) {
                    let bar = (q.y * 10.0).fract() < 0.1 || (q.x * 8.0).fract() < 0.08;
                    if bar && q.x > 0.1 && q.x < 0.9 && q.y > 0.1 && q.y < 0.9 {
                        30
                    } else {
                        230
                    }
                } else {
                    40
                };
                px.fill(value);
            }
        }
        img
    }

    fn corners() -> Quadrilateral {
        Quadrilateral {
            top_left: Point::new(60.0, 40.0),
            top_right: Point::new(330.0, 55.0),
            bottom_right: Point::new(350.0, 380.0),
            bottom_left: Point::new(40.0, 360.0),
        }
    }

    #[test]
    fn flat_surface_reduces_to_the_homography() {
        let quad = corners();
        let img = photo(&quad, 400, 420);
        let (w, h) = estimate_output_size(&quad, PageAspect::Auto);
        let plane = Quadrilateral::full_frame(u32_to_f32(w), u32_to_f32(h));
        let map = Homography::from_correspondences(&plane.corners(), &quad.corners())
            .unwrap()
            .to_rows();
        let camera = Camera::from_homography(&map, 400.0, 420.0);
        assert!(camera.is_some());
        let surface = PageSurface::new(
            map,
            f64::from(w),
            f64::from(h),
            EdgeCurve::FLAT,
            EdgeCurve::FLAT,
            camera,
        )
        .unwrap();
        assert!((surface.arc_width() - f64::from(w)).abs() < 1e-6);
        let flat = rectify(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            &Limits::new(),
        )
        .unwrap();
        let curved = surface
            .render(&img.view(), w, h, Interpolation::Bilinear)
            .unwrap();
        let worst = flat
            .data()
            .iter()
            .zip(curved.data())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 1, "largest difference {worst}");
    }

    #[test]
    fn flat_page_measures_no_curvature() {
        let quad = corners();
        let img = photo(&quad, 400, 420);
        let surface = fit_surface(&img.view(), &quad).unwrap();
        assert!(surface.curvature() < 0.002, "{}", surface.curvature());
        let (page, report) = rectify_page(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            Dewarp::Auto,
            &Limits::new(),
        )
        .unwrap();
        assert!(!report.applied);
        let flat = rectify(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            &Limits::new(),
        )
        .unwrap();
        assert_eq!(page, flat);
    }

    #[test]
    fn off_is_the_homography() {
        let quad = corners();
        let img = photo(&quad, 400, 420);
        let (page, report) = rectify_page(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            Dewarp::Off,
            &Limits::new(),
        )
        .unwrap();
        assert_eq!(report, DewarpReport::default());
        let flat = rectify(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            &Limits::new(),
        )
        .unwrap();
        assert_eq!(page, flat);
    }

    #[test]
    fn missing_edges_fall_back_to_the_homography() {
        // The page fills the frame, so no edge is visible.
        let img = ImageBuffer::filled(200, 300, PixelFormat::Gray8, 220).unwrap();
        let quad = Quadrilateral::full_frame(200.0, 300.0);
        let (_, report) = rectify_page(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            Dewarp::On,
            &Limits::new(),
        )
        .unwrap();
        assert!(!report.applied);
        assert!(report.curvature.abs() < f32::EPSILON);
    }

    #[test]
    fn bars_inside_a_page_that_fills_the_photo_are_not_edges() {
        // The page reaches beyond the photo on every side.
        let page = Quadrilateral {
            top_left: Point::new(-40.0, -20.0),
            top_right: Point::new(440.0, -20.0),
            bottom_right: Point::new(440.0, 480.0),
            bottom_left: Point::new(-40.0, 480.0),
        };
        let img = photo(&page, 400, 420);
        let frame = Quadrilateral::full_frame(400.0, 420.0);
        let (w, h) = estimate_output_size(&frame, PageAspect::Auto);
        let plane = Quadrilateral::full_frame(u32_to_f32(w), u32_to_f32(h));
        let map = Homography::from_correspondences(&plane.corners(), &frame.corners())
            .unwrap()
            .to_rows();
        let view = img.view();
        let luma = LumaSampler::new(&view);
        for side in [Side::Top, Side::Bottom] {
            let samples = edge_samples(&luma, &map, f64::from(w), f64::from(h), side);
            assert!(
                fit_curve(&samples).is_none(),
                "{side:?}: {} samples",
                samples.len()
            );
        }
    }

    #[test]
    fn bad_corners_are_still_rejected() {
        let img = ImageBuffer::filled(50, 50, PixelFormat::Gray8, 0).unwrap();
        let quad = Quadrilateral::full_frame(400.0, 400.0);
        let result = rectify_page(
            img.view(),
            &quad,
            &RectifyOptions::default(),
            Dewarp::On,
            &Limits::new(),
        );
        assert_eq!(result.unwrap_err(), ScannerError::InvalidGeometry);
    }
}
