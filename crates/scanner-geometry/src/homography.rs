use nalgebra::{Matrix3, SMatrix, SVector, Vector3};
use scanner_core::num::f64_to_f32;
use scanner_core::{Point, ScannerError};

/// A 3x3 projective transform between two image planes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Homography {
    matrix: Matrix3<f64>,
}

/// Similarity transform that moves points to their centroid and scales their
/// mean distance to `sqrt(2)` (Hartley normalisation).
fn normalisation(points: &[Point; 4]) -> Option<Matrix3<f64>> {
    let cx = points.iter().map(|p| f64::from(p.x)).sum::<f64>() / 4.0;
    let cy = points.iter().map(|p| f64::from(p.y)).sum::<f64>() / 4.0;
    let mean = points
        .iter()
        .map(|p| (f64::from(p.x) - cx).hypot(f64::from(p.y) - cy))
        .sum::<f64>()
        / 4.0;
    if !mean.is_finite() || mean <= f64::EPSILON {
        return None;
    }
    let s = std::f64::consts::SQRT_2 / mean;
    Some(Matrix3::new(
        s,
        0.0,
        -s * cx,
        0.0,
        s,
        -s * cy,
        0.0,
        0.0,
        1.0,
    ))
}

fn transform(matrix: &Matrix3<f64>, x: f64, y: f64) -> Option<(f64, f64)> {
    let projected = matrix * Vector3::new(x, y, 1.0);
    let scale = projected.z;
    if !scale.is_finite() || scale.abs() <= f64::EPSILON {
        return None;
    }
    Some((projected.x / scale, projected.y / scale))
}

impl Homography {
    /// Computes the homography that maps each `src` point onto the matching `dst` point.
    ///
    /// Coordinates are normalised before solving, which keeps the linear
    /// system well conditioned for large images.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::InvalidGeometry`] if the points are degenerate,
    /// for example when three of them are collinear.
    pub fn from_correspondences(src: &[Point; 4], dst: &[Point; 4]) -> Result<Self, ScannerError> {
        let t_src = normalisation(src).ok_or(ScannerError::InvalidGeometry)?;
        let t_dst = normalisation(dst).ok_or(ScannerError::InvalidGeometry)?;

        let mut lhs = Vec::with_capacity(64);
        let mut rhs = Vec::with_capacity(8);
        for (from, to) in src.iter().zip(dst) {
            let (x, y) = transform(&t_src, f64::from(from.x), f64::from(from.y))
                .ok_or(ScannerError::InvalidGeometry)?;
            let (u, v) = transform(&t_dst, f64::from(to.x), f64::from(to.y))
                .ok_or(ScannerError::InvalidGeometry)?;
            lhs.extend_from_slice(&[x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u]);
            rhs.push(u);
            lhs.extend_from_slice(&[0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v]);
            rhs.push(v);
        }
        let lhs = SMatrix::<f64, 8, 8>::from_row_iterator(lhs);
        let rhs = SVector::<f64, 8>::from_iterator(rhs);
        let solution = lhs.lu().solve(&rhs).ok_or(ScannerError::InvalidGeometry)?;
        let &[h0, h1, h2, h3, h4, h5, h6, h7] = solution.as_slice() else {
            return Err(ScannerError::InvalidGeometry);
        };
        let normalised = Matrix3::new(h0, h1, h2, h3, h4, h5, h6, h7, 1.0);
        let t_dst_inv = t_dst.try_inverse().ok_or(ScannerError::InvalidGeometry)?;
        let matrix = t_dst_inv * normalised * t_src;
        if matrix.iter().any(|v| !v.is_finite()) || matrix.determinant().abs() <= f64::EPSILON {
            return Err(ScannerError::InvalidGeometry);
        }
        Ok(Self { matrix })
    }

    /// Returns the inverse transform.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::TransformationFailed`] if the matrix is singular.
    pub fn inverse(&self) -> Result<Self, ScannerError> {
        self.matrix
            .try_inverse()
            .map(|matrix| Self { matrix })
            .ok_or(ScannerError::TransformationFailed)
    }

    /// Maps `point` through the transform, or returns `None` at the horizon (`w == 0`).
    #[must_use]
    pub fn apply(&self, point: Point) -> Option<Point> {
        transform(&self.matrix, f64::from(point.x), f64::from(point.y))
            .map(|(x, y)| Point::new(f64_to_f32(x), f64_to_f32(y)))
    }

    /// Returns the matrix in row-major order.
    #[must_use]
    pub fn to_rows(&self) -> [[f64; 3]; 3] {
        let m = &self.matrix;
        [
            [m.m11, m.m12, m.m13],
            [m.m21, m.m22, m.m23],
            [m.m31, m.m32, m.m33],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::Quadrilateral;

    #[test]
    fn maps_corners_onto_targets() {
        let src = [
            Point::new(12.0, 30.0),
            Point::new(410.0, 8.0),
            Point::new(450.0, 600.0),
            Point::new(5.0, 570.0),
        ];
        let dst = Quadrilateral::full_frame(400.0, 560.0).corners();
        let h = Homography::from_correspondences(&src, &dst).unwrap();
        for (s, d) in src.iter().zip(dst) {
            let got = h.apply(*s).unwrap();
            assert!(got.distance(d) < 1e-2, "{s:?} -> {got:?}, want {d:?}");
        }
    }

    #[test]
    fn collinear_points_are_rejected() {
        let src = [
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(2.0, 2.0),
            Point::new(3.0, 3.0),
        ];
        let dst = Quadrilateral::full_frame(10.0, 10.0).corners();
        assert_eq!(
            Homography::from_correspondences(&src, &dst),
            Err(ScannerError::InvalidGeometry)
        );
    }

    proptest::proptest! {
        #[test]
        fn inverse_round_trips(
            jitter in proptest::array::uniform8(-40.0f32..40.0),
            px in 0.0f32..1000.0,
            py in 0.0f32..1000.0,
        ) {
            let [a, b, c, d, e, f, g, k] = jitter;
            let src = [
                Point::new(100.0 + a, 100.0 + b),
                Point::new(900.0 + c, 100.0 + d),
                Point::new(900.0 + e, 900.0 + f),
                Point::new(100.0 + g, 900.0 + k),
            ];
            let dst = Quadrilateral::full_frame(800.0, 800.0).corners();
            let h = Homography::from_correspondences(&src, &dst).unwrap();
            let p = Point::new(px, py);
            if let Some(q) = h.apply(p) {
                let back = h.inverse().unwrap().apply(q).unwrap();
                proptest::prop_assert!(back.distance(p) < 0.05, "{p:?} -> {q:?} -> {back:?}");
            }
        }
    }
}
