/// A point in image coordinates, in pixels, with the origin at the top-left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct Point {
    /// Horizontal position, growing to the right.
    pub x: f32,
    /// Vertical position, growing downward.
    pub y: f32,
}

impl Point {
    /// Creates a point.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Returns the Euclidean distance to `other`.
    #[must_use]
    pub fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// Four document corners in clockwise order, starting at the top-left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct Quadrilateral {
    /// Top-left corner.
    pub top_left: Point,
    /// Top-right corner.
    pub top_right: Point,
    /// Bottom-right corner.
    pub bottom_right: Point,
    /// Bottom-left corner.
    pub bottom_left: Point,
}

impl Quadrilateral {
    /// Builds a quadrilateral from four points in any order.
    ///
    /// The points are sorted clockwise around their centroid, and the point
    /// with the smallest `x + y` becomes the top-left corner.
    #[must_use]
    pub fn from_unordered(mut points: [Point; 4]) -> Self {
        let cx = points.iter().map(|p| p.x).sum::<f32>() / 4.0;
        let cy = points.iter().map(|p| p.y).sum::<f32>() / 4.0;
        // With y growing downward, ascending atan2 is clockwise on screen.
        points.sort_by(|a, b| {
            let ta = (a.y - cy).atan2(a.x - cx);
            let tb = (b.y - cy).atan2(b.x - cx);
            ta.total_cmp(&tb)
        });
        let start = points
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.x + a.y).total_cmp(&(b.x + b.y)))
            .map_or(0, |(i, _)| i);
        points.rotate_left(start);
        let [top_left, top_right, bottom_right, bottom_left] = points;
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// Creates an axis-aligned rectangle covering `width` by `height` pixels.
    #[must_use]
    pub const fn full_frame(width: f32, height: f32) -> Self {
        Self {
            top_left: Point::new(0.0, 0.0),
            top_right: Point::new(width, 0.0),
            bottom_right: Point::new(width, height),
            bottom_left: Point::new(0.0, height),
        }
    }

    /// Returns the corners in clockwise order from the top-left.
    #[must_use]
    pub const fn corners(&self) -> [Point; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
    }

    /// Returns the enclosed area in square pixels (shoelace formula).
    #[must_use]
    pub fn area(&self) -> f32 {
        let c = self.corners();
        let mut twice = 0.0;
        for (a, b) in c.iter().zip(c.iter().cycle().skip(1)) {
            twice += a.x.mul_add(b.y, -(b.x * a.y));
        }
        (twice * 0.5).abs()
    }

    /// Returns `true` if the corners form a strictly convex polygon.
    #[must_use]
    pub fn is_convex(&self) -> bool {
        let c = self.corners();
        let triples = c
            .iter()
            .zip(c.iter().cycle().skip(1))
            .zip(c.iter().cycle().skip(2));
        let mut orientation: Option<bool> = None;
        for ((a, b), d) in triples {
            let cross = (b.x - a.x).mul_add(d.y - b.y, -((b.y - a.y) * (d.x - b.x)));
            if !cross.is_finite() || cross.abs() <= f32::EPSILON {
                return false;
            }
            let positive = cross > 0.0;
            if *orientation.get_or_insert(positive) != positive {
                return false;
            }
        }
        true
    }

    /// Returns `true` if every corner lies inside a `width` by `height` frame.
    #[must_use]
    pub fn is_within(&self, width: f32, height: f32) -> bool {
        self.corners().iter().all(|p| {
            p.x.is_finite()
                && p.y.is_finite()
                && (0.0..=width).contains(&p.x)
                && (0.0..=height).contains(&p.y)
        })
    }

    /// Returns a copy with x scaled by `sx` and y by `sy`.
    #[must_use]
    pub fn scaled(&self, sx: f32, sy: f32) -> Self {
        let s = |p: Point| Point::new(p.x * sx, p.y * sy);
        Self {
            top_left: s(self.top_left),
            top_right: s(self.top_right),
            bottom_right: s(self.bottom_right),
            bottom_left: s(self.bottom_left),
        }
    }

    /// Returns the largest distance between matching corners of two quadrilaterals.
    #[must_use]
    pub fn max_corner_distance(&self, other: &Self) -> f32 {
        self.corners()
            .iter()
            .zip(other.corners().iter())
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f32::max)
    }

    /// Returns the linear interpolation `self + (other - self) * t` per corner.
    #[must_use]
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let l = |a: Point, b: Point| {
            Point::new((b.x - a.x).mul_add(t, a.x), (b.y - a.y).mul_add(t, a.y))
        };
        Self {
            top_left: l(self.top_left, other.top_left),
            top_right: l(self.top_right, other.top_right),
            bottom_right: l(self.bottom_right, other.bottom_right),
            bottom_left: l(self.bottom_left, other.bottom_left),
        }
    }

    /// Returns the smallest axis-aligned box that holds all corners.
    #[must_use]
    pub fn bounding_box(&self) -> BoundingBox {
        let c = self.corners();
        let min_x = c.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let min_y = c.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let max_x = c.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let max_y = c.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        BoundingBox {
            x: min_x,
            y: min_y,
            width: max_x - min_x,
            height: max_y - min_y,
        }
    }
}

/// An axis-aligned rectangle in image coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct BoundingBox {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width in pixels.
    pub width: f32,
    /// Height in pixels.
    pub height: f32,
}

/// A possible document boundary found by detection.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct DocumentCandidate {
    /// Document corners in the coordinates of the analysed image.
    pub corners: Quadrilateral,
    /// Overall confidence in `0.0..=1.0`.
    pub confidence: f32,
    /// Document area divided by frame area, in `0.0..=1.0`.
    pub area_ratio: f32,
    /// Shape quality in `0.0..=1.0`; 1.0 means opposite sides are equal and corners are square.
    pub geometry_score: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Quadrilateral {
        Quadrilateral::full_frame(10.0, 10.0)
    }

    #[test]
    fn orders_shuffled_corners() {
        let q = square();
        let shuffled = [q.bottom_right, q.top_left, q.bottom_left, q.top_right];
        assert_eq!(Quadrilateral::from_unordered(shuffled), q);
    }

    #[test]
    fn area_of_square() {
        assert!((square().area() - 100.0).abs() < 1e-4);
    }

    #[test]
    fn bow_tie_is_not_convex() {
        let mut q = square();
        std::mem::swap(&mut q.top_right, &mut q.bottom_right);
        assert!(!q.is_convex());
        assert!(square().is_convex());
    }

    #[test]
    fn collapsed_quad_is_not_convex() {
        let p = Point::new(1.0, 1.0);
        let q = Quadrilateral {
            top_left: p,
            top_right: p,
            bottom_right: p,
            bottom_left: p,
        };
        assert!(!q.is_convex());
    }

    proptest::proptest! {
        #[test]
        fn reordering_keeps_area(
            dx in 0.0f32..50.0, dy in 0.0f32..50.0, w in 5.0f32..200.0, h in 5.0f32..200.0,
        ) {
            let q = Quadrilateral::full_frame(w, h).scaled(1.0, 1.0);
            let moved = Quadrilateral::from_unordered(q.corners().map(|p| Point::new(p.x + dx, p.y + dy)));
            proptest::prop_assert!((moved.area() - q.area()).abs() < 1e-2 * q.area());
            proptest::prop_assert!(moved.is_convex());
        }
    }
}
