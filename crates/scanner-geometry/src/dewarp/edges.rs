//! Finds the curved top and bottom page edges and fits smooth curves to them.
//!
//! The search runs in the *plane frame*: the rectangle that the homography
//! of the four corners maps onto the page (see [`super`]). There the
//! straight side between two corners is a horizontal line, and a curved
//! edge is a small vertical offset from it.

use nalgebra::{Matrix3, Vector3};
use scanner_core::num::{f64_to_f32, f64_to_u64, u32_to_f32, usize_to_f64};
use scanner_core::{ImageView, PixelFormat, luma};

use crate::sampler::Sampler;

/// Row-major 3x3 homography from plane-frame to source-image coordinates.
pub type PlaneMap = [[f64; 3]; 3];

/// Edge positions searched along each of the top and bottom sides.
const EDGE_SAMPLES: u16 = 64;

/// Fraction of each side skipped at both ends, where the corners are.
const END_MARGIN: f64 = 0.04;

/// The search reaches this fraction of the page height on each side of
/// the straight side. Book pages photographed from above bend their edges
/// by a few percent of the height.
const SEARCH_FRACTION: f64 = 0.12;

/// Fewest and most gray-level samples across a side; about one per photo pixel.
const MIN_PROFILE: usize = 24;
/// See [`MIN_PROFILE`].
const MAX_PROFILE: usize = 1024;

/// Each candidate edge compares the mean gray level of this fraction of the
/// profile on its two sides. A wide window favours the page edge (paper
/// against background) over the thin strokes of text near it.
const WINDOW_DIVISOR: usize = 16;

/// Weakest accepted edge, as a difference of mean gray levels.
const MIN_CONTRAST: f64 = 24.0;

/// Samples next to an edge candidate that [`background_beyond`] skips: the
/// blurred step itself.
const OUTER_GUARD: usize = 2;

/// [`background_beyond`] compares means over this many samples.
const OUTER_SMOOTH: usize = 3;

/// Fits per edge; each later fit drops samples far from the previous curve.
const FIT_PASSES: usize = 4;

/// Smallest outlier cut-off, in plane-frame pixels.
const MIN_OUTLIER: f64 = 1.0;

/// Outlier cut-off as a multiple of the median residual.
const OUTLIER_MEDIANS: f64 = 3.0;

/// Fewest edge samples a curve may rest on: half of [`EDGE_SAMPLES`].
const MIN_FIT_SAMPLES: usize = 32;

/// Positions at which [`EdgeCurve::max_bend`] evaluates the curve.
const CURVE_PROBES: u16 = 64;

/// Maps the plane-frame point `(x, y)` into the source image.
#[expect(
    clippy::many_single_char_names,
    reason = "matrix entries use the textbook names a to i"
)]
pub fn project(map: &PlaneMap, x: f64, y: f64) -> Option<(f64, f64)> {
    let [[a, b, c], [d, e, f], [g, h, i]] = *map;
    let w = g.mul_add(x, h.mul_add(y, i));
    if !w.is_finite() || w.abs() <= f64::EPSILON {
        return None;
    }
    Some((
        a.mul_add(x, b.mul_add(y, c)) / w,
        d.mul_add(x, e.mul_add(y, f)) / w,
    ))
}

/// Reads interpolated gray levels from an image of any pixel format.
#[derive(Debug)]
pub struct LumaSampler<'a> {
    sampler: Sampler<'a>,
    format: PixelFormat,
    width: f64,
    height: f64,
}

impl<'a> LumaSampler<'a> {
    pub fn new(image: &ImageView<'a>) -> Self {
        Self {
            sampler: Sampler::new(image),
            format: image.format(),
            width: f64::from(u32_to_f32(image.width())),
            height: f64::from(u32_to_f32(image.height())),
        }
    }

    /// Gray level at `(x, y)`, or `None` outside the image.
    #[expect(
        clippy::many_single_char_names,
        reason = "pixel channels and coordinates use their usual names"
    )]
    pub fn at(&self, x: f64, y: f64) -> Option<f64> {
        if !(0.0..=self.width).contains(&x) || !(0.0..=self.height).contains(&y) {
            return None;
        }
        let mut px = [0_u8; 4];
        let out = px.get_mut(..self.sampler.channels())?;
        self.sampler.bilinear(f64_to_f32(x), f64_to_f32(y), out);
        let [r, g, b, _] = px;
        Some(f64::from(match self.format {
            PixelFormat::Gray8 => r,
            PixelFormat::Rgb8 | PixelFormat::Rgba8 => luma(r, g, b),
        }))
    }
}

/// Which side of the page an edge search runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Between the top-left and top-right corners; the page lies below.
    Top,
    /// Between the bottom-left and bottom-right corners; the page lies above.
    Bottom,
}

/// Finds the page edge across `side` of a `width` x `height` plane frame.
///
/// Returns `(s, offset)` pairs: `s` in `0..1` along the side, `offset` the
/// vertical plane-frame distance of the edge from the straight side
/// (positive down). Positions without a clear edge are left out.
pub fn edge_samples(
    luma: &LumaSampler<'_>,
    map: &PlaneMap,
    width: f64,
    height: f64,
    side: Side,
) -> Vec<(f64, f64)> {
    let reach = SEARCH_FRACTION * height;
    let base = match side {
        Side::Top => 0.0,
        Side::Bottom => height,
    };
    let span = 2.0f64.mul_add(-END_MARGIN, 1.0);
    let count = f64::from(EDGE_SAMPLES);
    (0..EDGE_SAMPLES)
        .filter_map(|i| {
            let s = span.mul_add((f64::from(i) + 0.5) / count, END_MARGIN);
            let offset = edge_offset(luma, map, s * width, base, reach, side)?;
            Some((s, offset))
        })
        .collect()
}

/// Strongest paper-to-background edge on the vertical plane-frame segment
/// at `x` from `base - reach` to `base + reach`, as an offset from `base`.
fn edge_offset(
    luma: &LumaSampler<'_>,
    map: &PlaneMap,
    x: f64,
    base: f64,
    reach: f64,
    side: Side,
) -> Option<f64> {
    let start = base - reach;
    let (x0, y0) = project(map, x, start)?;
    let (x1, y1) = project(map, x, base + reach)?;
    let length = usize::try_from(f64_to_u64((x1 - x0).hypot(y1 - y0).ceil())).ok()?;
    let count = length.clamp(MIN_PROFILE, MAX_PROFILE);
    let step = 2.0 * reach / usize_to_f64(count.checked_sub(1)?);
    let window = count.checked_div(WINDOW_DIVISOR)?.max(2);

    // Prefix sums of the profile and of its missing (off-image) samples.
    let mut sums = Vec::with_capacity(count.checked_add(1)?);
    let mut gaps = Vec::with_capacity(count.checked_add(1)?);
    let (mut sum, mut gap) = (0.0, 0_usize);
    sums.push(sum);
    gaps.push(gap);
    for j in 0..count {
        let y = usize_to_f64(j).mul_add(step, start);
        match project(map, x, y).and_then(|(sx, sy)| luma.at(sx, sy)) {
            Some(value) => sum += value,
            None => gap = gap.checked_add(1)?,
        }
        sums.push(sum);
        gaps.push(gap);
    }
    let mean = |from: usize, to: usize| -> Option<f64> {
        if gaps.get(to)? != gaps.get(from)? {
            return None;
        }
        Some((sums.get(to)? - sums.get(from)?) / usize_to_f64(to.checked_sub(from)?))
    };

    // Candidate j is the boundary between samples j - 1 and j.
    let scores: Vec<Option<f64>> = (0..=count)
        .map(|j| {
            let before = mean(j.checked_sub(window)?, j)?;
            let after = mean(j, j.checked_add(window)?)?;
            Some(match side {
                Side::Top => after - before,
                Side::Bottom => before - after,
            })
        })
        .collect();
    let (best, peak) = scores
        .iter()
        .enumerate()
        .filter_map(|(j, s)| s.map(|s| (j, s)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    if peak < MIN_CONTRAST {
        return None;
    }
    if !background_beyond(&mean, best, window, count, side)? {
        return None;
    }
    // Parabolic peak interpolation over the neighbouring scores.
    let neighbour = |j: Option<usize>| j.and_then(|j| scores.get(j).copied().flatten());
    let delta = match (
        neighbour(best.checked_sub(1)),
        neighbour(best.checked_add(1)),
    ) {
        (Some(left), Some(right)) => {
            let curvature = 2.0f64.mul_add(-peak, left + right);
            if curvature < 0.0 {
                (0.5 * (left - right) / curvature).clamp(-0.5, 0.5)
            } else {
                0.0
            }
        }
        _ => 0.0,
    };
    let position = (usize_to_f64(best) - 0.5 + delta).mul_add(step, start);
    Some(position - base)
}

/// Returns `true` if the profile beyond the edge candidate at boundary
/// `best` stays background: no run of [`OUTER_SMOOTH`] samples there comes
/// back to halfway between the background and the paper. A text line
/// inside a page that fills the photo has paper beyond it; a page edge has
/// the desk.
fn background_beyond(
    mean: &impl Fn(usize, usize) -> Option<f64>,
    best: usize,
    window: usize,
    count: usize,
    side: Side,
) -> Option<bool> {
    let (inner, outer, from, to) = match side {
        Side::Top => (
            mean(best, best.checked_add(window)?)?,
            mean(best.checked_sub(window)?, best)?,
            0,
            best.saturating_sub(OUTER_GUARD),
        ),
        Side::Bottom => (
            mean(best.checked_sub(window)?, best)?,
            mean(best, best.checked_add(window)?)?,
            best.saturating_add(OUTER_GUARD),
            count,
        ),
    };
    let halfway = f64::midpoint(inner, outer);
    Some(
        (from..to.saturating_sub(OUTER_SMOOTH))
            .filter_map(|j| mean(j, j.saturating_add(OUTER_SMOOTH)))
            .all(|level| level < halfway),
    )
}

/// A smooth edge offset along a side: a bend `s (1 - s) (a + b s + c s^2)`,
/// plus a straight part `shift + tilt (s - 1/2)`.
///
/// The factor `s (1 - s)` pins the bend to both ends. Three free
/// coefficients bend the edge asymmetrically, as near the spine of a book,
/// without following noise. A found page edge has no straight part: it
/// runs through the corners. An edge that the text lines give (see
/// [`super::lines`]) is a page line outside the photo and has one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeCurve {
    bend: [f64; 3],
    shift: f64,
    tilt: f64,
}

impl EdgeCurve {
    /// The straight side between the corners.
    #[cfg(test)]
    pub const FLAT: Self = Self::pinned([0.0; 3]);

    /// The curve with bend coefficients `[a, b, c]` and no straight part.
    pub const fn pinned(bend: [f64; 3]) -> Self {
        Self {
            bend,
            shift: 0.0,
            tilt: 0.0,
        }
    }

    /// The curve with bend coefficients `[a, b, c]` and slope `tilt`,
    /// shifted so that its mean offset along the side is zero.
    pub fn centred(bend: [f64; 3], tilt: f64) -> Self {
        let [a, b, c] = bend;
        // The means of s (1 - s), s^2 (1 - s) and s^3 (1 - s) over 0..1.
        let mean = c.mul_add(1.0 / 20.0, b.mul_add(1.0 / 12.0, a / 6.0));
        Self {
            bend,
            shift: -mean,
            tilt,
        }
    }

    /// The bend part at position `s`.
    fn bend_at(self, s: f64) -> f64 {
        let [a, b, c] = self.bend;
        s * (1.0 - s) * c.mul_add(s, b).mul_add(s, a)
    }

    /// Offset at position `s` in `0..=1` along the side.
    pub fn offset(self, s: f64) -> f64 {
        self.tilt.mul_add(s - 0.5, self.shift) + self.bend_at(s)
    }

    /// Largest absolute bend along the side; the straight part does not count.
    pub fn max_bend(self) -> f64 {
        let probes = f64::from(CURVE_PROBES);
        (0..=CURVE_PROBES)
            .map(|i| self.bend_at(f64::from(i) / probes).abs())
            .fold(0.0, f64::max)
    }
}

/// Fits an [`EdgeCurve`] to `(s, offset)` samples with outlier rejection.
///
/// Each pass fits by least squares, then drops samples further from the
/// curve than three times the median residual (at least 1 pixel). Returns
/// `None` if fewer than half of the edge positions remain.
pub fn fit_curve(samples: &[(f64, f64)]) -> Option<EdgeCurve> {
    let mut kept = samples.to_vec();
    for _ in 0..FIT_PASSES {
        if kept.len() < MIN_FIT_SAMPLES {
            return None;
        }
        let curve = least_squares(&kept)?;
        let mut residuals: Vec<f64> = kept
            .iter()
            .map(|&(s, d)| (d - curve.offset(s)).abs())
            .collect();
        residuals.sort_by(f64::total_cmp);
        let median = residuals.get(residuals.len().checked_div(2)?).copied()?;
        let cutoff = (OUTLIER_MEDIANS * median).max(MIN_OUTLIER);
        kept.retain(|&(s, d)| (d - curve.offset(s)).abs() <= cutoff);
    }
    if kept.len() < MIN_FIT_SAMPLES {
        return None;
    }
    least_squares(&kept)
}

/// Least-squares [`EdgeCurve`] through `samples` (normal equations).
fn least_squares(samples: &[(f64, f64)]) -> Option<EdgeCurve> {
    let mut normal = Matrix3::<f64>::zeros();
    let mut rhs = Vector3::<f64>::zeros();
    for &(s, d) in samples {
        let pin = s * (1.0 - s);
        let basis = Vector3::new(pin, pin * s, pin * s * s);
        normal += basis * basis.transpose();
        rhs += basis * d;
    }
    let solution = normal.lu().solve(&rhs)?;
    let bend = [solution.x, solution.y, solution.z];
    bend.iter()
        .all(|v| v.is_finite())
        .then_some(EdgeCurve::pinned(bend))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_is_pinned_at_the_corners() {
        let curve = EdgeCurve::pinned([12.0, -5.0, 3.0]);
        assert!(curve.offset(0.0).abs() < 1e-12);
        assert!(curve.offset(1.0).abs() < 1e-12);
        assert!(curve.max_bend() > 1.0);
    }

    #[test]
    fn centred_curve_has_zero_mean_and_keeps_its_bend() {
        let pinned = EdgeCurve::pinned([12.0, -5.0, 3.0]);
        let curve = EdgeCurve::centred([12.0, -5.0, 3.0], 4.0);
        let mean = (0..1000)
            .map(|i| curve.offset((f64::from(i) + 0.5) / 1000.0))
            .sum::<f64>()
            / 1000.0;
        assert!(mean.abs() < 1e-6, "{mean}");
        assert!((curve.offset(1.0) - curve.offset(0.0) - 4.0).abs() < 1e-12);
        assert!((curve.max_bend() - pinned.max_bend()).abs() < 1e-12);
    }

    #[test]
    fn fit_recovers_a_curve_despite_outliers() {
        let truth = EdgeCurve::pinned([-40.0, 25.0, 10.0]);
        let mut samples: Vec<(f64, f64)> = (0..64)
            .map(|i| {
                let s = (f64::from(i) + 0.5) / 64.0;
                (s, truth.offset(s))
            })
            .collect();
        // Text strokes picked instead of the page edge.
        for (s, d) in samples.iter_mut().step_by(9) {
            *d += 30.0 + *s;
        }
        let fitted = fit_curve(&samples).unwrap();
        for i in 0..=20 {
            let s = f64::from(i) / 20.0;
            assert!((fitted.offset(s) - truth.offset(s)).abs() < 0.05, "s = {s}");
        }
    }

    #[test]
    fn too_few_samples_give_no_curve() {
        let samples: Vec<(f64, f64)> = (0..10).map(|i| (f64::from(i) / 10.0, 0.0)).collect();
        assert_eq!(fit_curve(&samples), None);
    }
}
