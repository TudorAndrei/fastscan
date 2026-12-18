use scanner_core::Point;
use scanner_core::num::f64_to_f32;

/// A line as a point on it and its unit direction.
pub type Line = ((f64, f64), (f64, f64));

/// Fewest points needed to fit a line.
const MIN_LINE_POINTS: f64 = 8.0;

/// Running sums for a total-least-squares line fit.
#[derive(Debug, Default, Clone, Copy)]
pub struct LineFit {
    n: f64,
    sx: f64,
    sy: f64,
    sxx: f64,
    sxy: f64,
    syy: f64,
}

impl LineFit {
    pub fn add(&mut self, x: f64, y: f64) {
        self.n += 1.0;
        self.sx += x;
        self.sy += y;
        self.sxx = x.mul_add(x, self.sxx);
        self.sxy = x.mul_add(y, self.sxy);
        self.syy = y.mul_add(y, self.syy);
    }

    /// Returns the best-fit line, or `None` with fewer than 8 points.
    pub fn line(&self) -> Option<Line> {
        if self.n < MIN_LINE_POINTS {
            return None;
        }
        let (mx, my) = (self.sx / self.n, self.sy / self.n);
        let cxx = mx.mul_add(-mx, self.sxx / self.n);
        let cxy = mx.mul_add(-my, self.sxy / self.n);
        let cyy = my.mul_add(-my, self.syy / self.n);
        // Principal axis of the 2x2 covariance matrix.
        let angle = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
        Some(((mx, my), (angle.cos(), angle.sin())))
    }
}

/// Returns where two lines cross, or `None` if they are parallel.
pub fn intersect(a: Line, b: Line) -> Option<Point> {
    let (((ax, ay), (adx, ady)), ((bx, by), (bdx, bdy))) = (a, b);
    let det = adx.mul_add(bdy, -(ady * bdx));
    if det.abs() < 1e-9 {
        return None;
    }
    let t = (bx - ax).mul_add(bdy, -((by - ay) * bdx)) / det;
    Some(Point::new(
        f64_to_f32(adx.mul_add(t, ax)),
        f64_to_f32(ady.mul_add(t, ay)),
    ))
}

/// Distance from `(x, y)` to `line`.
pub fn line_distance(line: Line, x: f64, y: f64) -> f64 {
    let ((mx, my), (dx, dy)) = line;
    (x - mx).mul_add(dy, -((y - my) * dx)).abs()
}
