//! The cylindrical page model and the dense remap from output to source.

use nalgebra::{Matrix3, Vector3};
use scanner_core::num::{f64_to_f32, u32_to_f32, usize_to_f32};
use scanner_core::{ImageBuffer, ImageView, Point, ScannerError};

use super::edges::{EdgeCurve, PlaneMap};
use crate::rectify::Interpolation;
use crate::sampler::Sampler;

/// Assumed focal length, as a fraction of the longer image side. A phone
/// main camera (about 26 mm full-frame equivalent) has 0.7 to 0.8. Only
/// the horizontal spacing (foreshortening) depends on it; the
/// straightening of text lines does not.
const FOCAL_FRACTION: f64 = 0.75;

/// Intervals of the arc-length table across the page.
const ARC_STEPS: u16 = 256;

/// A ruling may be at most this much shorter than the page height (a
/// page that bends away from the camera); shorter means a bad fit.
const MIN_RULING_SCALE: f64 = 0.5;

/// Camera position relative to the corner plane, in plane-frame pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Horizontal plane-frame coordinate of the point below the camera.
    pub foot_x: f64,
    /// Distance of the camera from the corner plane.
    pub distance: f64,
}

impl Camera {
    /// Recovers the camera pose from the corner homography, assuming square
    /// pixels, the principal point at the image centre and a focal length
    /// of [`FOCAL_FRACTION`] times the longer side (`H ~ K [r1 r2 t]`).
    #[expect(
        clippy::many_single_char_names,
        reason = "matrix entries use the textbook names a to i"
    )]
    pub fn from_homography(map: &PlaneMap, image_width: f64, image_height: f64) -> Option<Self> {
        let focal = FOCAL_FRACTION * image_width.max(image_height);
        if focal <= 0.0 {
            return None;
        }
        let (cx, cy) = (image_width / 2.0, image_height / 2.0);
        let k_inv = Matrix3::new(
            1.0 / focal,
            0.0,
            -cx / focal,
            0.0,
            1.0 / focal,
            -cy / focal,
            0.0,
            0.0,
            1.0,
        );
        let [[a, b, c], [d, e, f], [g, h, i]] = *map;
        let m = k_inv * Matrix3::new(a, b, c, d, e, f, g, h, i);
        let (m1, m2, m3): (Vector3<f64>, Vector3<f64>, Vector3<f64>) = (
            m.column(0).into_owned(),
            m.column(1).into_owned(),
            m.column(2).into_owned(),
        );
        let (n1, n2) = (m1.norm(), m2.norm());
        if n1 <= f64::EPSILON || n2 <= f64::EPSILON {
            return None;
        }
        // The plane lies in front of the camera.
        let sign = if m3.z < 0.0 { -1.0 } else { 1.0 };
        let r1 = m1 * (sign / n1);
        let r2 = m2 * (sign / n2);
        let t = m3 * (2.0 * sign / (n1 + n2));
        let r3 = r1.cross(&r2).try_normalize(f64::EPSILON)?;
        let centre = Matrix3::from_columns(&[r1, r2, r3]).try_inverse()? * -t;
        let distance = centre.z.abs();
        (centre.x.is_finite() && distance.is_finite() && distance > f64::EPSILON).then_some(Self {
            foot_x: centre.x,
            distance,
        })
    }
}

/// One output column's mapping: the plane-frame ruling it shows.
#[derive(Debug, Clone, Copy)]
struct Column {
    /// Projective numerators and denominator of the ruling at `y = 0`.
    base: [f64; 3],
    /// Plane-frame `y` of the page's top edge on this ruling.
    top: f64,
    /// Plane-frame `y` step per output row.
    scale: f64,
}

/// A page bent like a cylinder whose rulings run from its top to its
/// bottom edge, seen through the corner homography.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSurface {
    map: PlaneMap,
    width: f64,
    height: f64,
    top: EdgeCurve,
    bottom: EdgeCurve,
    /// `(ruling x, arc length from the left side)`, increasing in both.
    arc: Vec<(f64, f64)>,
}

impl PageSurface {
    /// Builds the surface between a `width` x `height` plane frame's
    /// fitted `top` and `bottom` edges.
    ///
    /// Without `camera`, or if the model gives a fold, the arc length is
    /// the plane-frame distance and only the text lines are straightened.
    pub fn new(
        map: PlaneMap,
        width: f64,
        height: f64,
        top: EdgeCurve,
        bottom: EdgeCurve,
        camera: Option<Camera>,
    ) -> Option<Self> {
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        let mut surface = Self {
            map,
            width,
            height,
            top,
            bottom,
            arc: Vec::new(),
        };
        let arc = camera
            .and_then(|c| surface.arc_table(Some(c)))
            .or_else(|| surface.arc_table(None))?;
        surface.arc = arc;
        Some(surface)
    }

    /// Ruling length at `s` relative to the page height (1 when flat).
    fn ruling_scale(&self, s: f64) -> f64 {
        (self.height + self.bottom.offset(s) - self.top.offset(s)) / self.height
    }

    /// Arc length along the page at each ruling.
    ///
    /// A ruling raised `h` towards a camera at distance `D` appears longer
    /// by `1 + k = D / (D - h)` and moved away from the camera foot by the
    /// same factor. So `k` from the ruling length gives the height
    /// `h = D k / (1 + k)` and the true position `x = x_f + (x_r - x_f) /
    /// (1 + k)`; the arc length sums `hypot(dx, dh)`.
    fn arc_table(&self, camera: Option<Camera>) -> Option<Vec<(f64, f64)>> {
        let steps = f64::from(ARC_STEPS);
        let mut table = Vec::with_capacity(usize::from(ARC_STEPS).checked_add(1)?);
        let mut previous: Option<(f64, f64)> = None;
        let mut length = 0.0;
        for i in 0..=ARC_STEPS {
            let s = f64::from(i) / steps;
            let ruling_x = s * self.width;
            let scale = self.ruling_scale(s);
            if !scale.is_finite() || scale < MIN_RULING_SCALE {
                return None;
            }
            let point = camera.map_or((ruling_x, 0.0), |c| {
                (
                    c.foot_x + (ruling_x - c.foot_x) / scale,
                    c.distance * (1.0 - 1.0 / scale),
                )
            });
            if let Some((px, ph)) = previous {
                let dx = point.0 - px;
                if dx <= 0.0 {
                    return None;
                }
                length += dx.hypot(point.1 - ph);
            }
            previous = Some(point);
            table.push((ruling_x, length));
        }
        Some(table)
    }

    /// Largest bend of the fitted top or bottom edge, relative to the page
    /// height: for a found edge, its distance from the straight side.
    pub fn curvature(&self) -> f64 {
        self.top.max_bend().max(self.bottom.max_bend()) / self.height
    }

    /// Plane-frame size: the measured size of the corner quadrilateral.
    pub const fn plane_size(&self) -> (f64, f64) {
        (self.width, self.height)
    }

    /// Unrolled page width (arc length), in plane-frame pixels.
    pub fn arc_width(&self) -> f64 {
        self.arc.last().map_or(self.width, |&(_, a)| a)
    }

    /// Mapping of each of `out_width` output columns to its ruling.
    fn columns(&self, out_width: u32, out_height: u32) -> Vec<Column> {
        let [[h00, _, h02], [h10, _, h12], [h20, _, h22]] = self.map;
        let column_scale = self.arc_width() / f64::from(out_width);
        let row_scale = self.height / f64::from(out_height);
        let mut cursor = self.arc.windows(2).peekable();
        (0..out_width)
            .map(|x| {
                let target = (f64::from(x) + 0.5) * column_scale;
                // Output columns are in arc order, so the cursor only moves forward.
                while cursor
                    .peek()
                    .is_some_and(|pair| pair.get(1).is_some_and(|&(_, a)| a < target))
                {
                    cursor.next();
                }
                let ruling_x = match cursor.peek().map(|pair| (pair.first(), pair.get(1))) {
                    Some((Some(&(x0, a0)), Some(&(x1, a1)))) if a1 > a0 => ((target - a0)
                        / (a1 - a0))
                        .clamp(0.0, 1.0)
                        .mul_add(x1 - x0, x0),
                    _ => target.clamp(0.0, self.width),
                };
                let s = ruling_x / self.width;
                Column {
                    base: [
                        h00.mul_add(ruling_x, h02),
                        h10.mul_add(ruling_x, h12),
                        h20.mul_add(ruling_x, h22),
                    ],
                    top: self.top.offset(s),
                    scale: self.ruling_scale(s) * row_scale,
                }
            })
            .collect()
    }

    /// Resamples the page into an `out_width` x `out_height` image.
    ///
    /// Output pixel `(X, Y)` shows the point at arc length `X + 0.5` (scaled
    /// to the arc width) on the ruling there, a fraction `(Y + 0.5) /
    /// out_height` of the way from the top edge to the bottom edge. A ruling
    /// is a straight line, so that point is linear in `Y` in the plane frame
    /// (a line parallel to the corner plane projects onto it affinely).
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::InvalidImage`] if the output buffer cannot be allocated.
    #[expect(
        clippy::suboptimal_flops,
        reason = "WASM has no fused multiply-add; mul_add per pixel becomes a slow libm call"
    )]
    pub fn render(
        &self,
        image: &ImageView<'_>,
        out_width: u32,
        out_height: u32,
        interpolation: Interpolation,
    ) -> Result<ImageBuffer, ScannerError> {
        let [[_, h01, _], [_, h11, _], [_, h21, _]] = self.map;
        let columns = self.columns(out_width, out_height);
        let sampler = Sampler::new(image);
        let channels = sampler.channels();
        let mut out = ImageBuffer::filled(out_width, out_height, image.format(), 0)?;
        out.for_each_row_mut(
            || (),
            |(), y, row| {
                let v = f64::from(usize_to_f32(y)) + 0.5;
                for (column, px) in columns.iter().zip(row.chunks_exact_mut(channels)) {
                    let plane_y = column.top + v * column.scale;
                    let [bx, by, bw] = column.base;
                    let w = bw + h21 * plane_y;
                    if w.abs() <= f64::EPSILON {
                        continue;
                    }
                    let src = Point::new(
                        f64_to_f32((bx + h01 * plane_y) / w),
                        f64_to_f32((by + h11 * plane_y) / w),
                    );
                    match interpolation {
                        Interpolation::Bilinear => sampler.bilinear(src.x, src.y, px),
                        Interpolation::Bicubic => sampler.bicubic(src.x, src.y, px),
                    }
                }
            },
        );
        Ok(out)
    }
}

/// Converts image dimensions for [`Camera::from_homography`].
pub fn image_size(image: &ImageView<'_>) -> (f64, f64) {
    (
        f64::from(u32_to_f32(image.width())),
        f64::from(u32_to_f32(image.height())),
    )
}
