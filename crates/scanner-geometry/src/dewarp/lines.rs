//! Estimates the page curve from its text lines, for a page whose top and
//! bottom edges are not in the photo.
//!
//! The cylinder model of [`super`] maps the paper line at height fraction
//! `v` to the plane-frame curve `y = (1 - v) T(s) + v B(s) + c`: on each
//! ruling, the points between the top edge `T` and the bottom edge `B`
//! project affinely. So every text line is a known mix of the same two
//! edge curves, and the text lines give `T` and `B` even when the edges
//! themselves are outside the photo.
//!
//! 1. The plane frame is sampled at about [`WORK_SIDE`] pixels on its
//!    longer side and binarized against the local mean gray level.
//! 2. In each of [`STRIPS`] vertical strips, the rows with ink form bands,
//!    one per text line; a band's ink-weighted centre row is a point on its
//!    line. Bands much taller than the median (a vertical rule, a picture)
//!    are left out.
//! 3. The points are linked from strip to strip into lines, following each
//!    line's slope.
//! 4. One linear least-squares fit gives `T` and `B` (four coefficients
//!    each: the bend of an [`EdgeCurve`] and a tilt) and an offset per
//!    line, with outlier rejection. The offsets are eliminated per line, so
//!    the system is 8 x 8 whatever the number of lines.

use nalgebra::{SMatrix, SVector};
use scanner_core::num::{f64_to_u64, usize_to_f64};

use super::edges::{EdgeCurve, LumaSampler, PlaneMap, project};

/// Longer side of the working image, in pixels.
const WORK_SIDE: f64 = 640.0;

/// Smallest working image side; smaller pages hold too few lines.
const MIN_WORK_SIDE: usize = 64;

/// The local mean is taken over a square of this fraction of the working
/// height on each side of a pixel.
const MEAN_RADIUS_DIVISOR: usize = 40;

/// A pixel darker than this fraction of its local mean is ink.
const INK_RATIO: f64 = 0.8;

/// Vertical strips across the page.
const STRIPS: usize = 48;

/// A band is at most this many times the median band height.
const MAX_BAND_RATIO: f64 = 2.0;

/// A point joins a line only within this fraction of the line spacing of
/// the line's predicted position.
const LINK_TOLERANCE: f64 = 0.3;

/// A line may skip this many strips (a gap between words, a short line).
const MAX_SKIP: usize = 3;

/// A line's slope is measured over this many of its last points.
const SLOPE_POINTS: usize = 4;

/// Fewest points on a line: a quarter of the strips.
const MIN_LINE_POINTS: usize = 12;

/// Fewest lines for a fit.
const MIN_LINES: usize = 6;

/// The lines must cover at least this fraction of the page height, so
/// that the top and bottom edges are not extrapolated from a narrow band.
const MIN_LINE_SPREAD: f64 = 0.3;

/// Fits; each later fit drops points far from the previous one.
const FIT_PASSES: usize = 3;

/// Outlier cut-off as a multiple of the median residual.
const OUTLIER_MEDIANS: f64 = 3.0;

/// Smallest outlier cut-off, in working pixels.
const MIN_OUTLIER: f64 = 0.75;

/// Unknowns of the fit: four per edge.
const UNKNOWNS: usize = 8;

type Normal = SMatrix<f64, UNKNOWNS, UNKNOWNS>;
type Unknowns = SVector<f64, UNKNOWNS>;

/// The binarized working image.
#[derive(Debug)]
struct InkMap {
    ink: Vec<bool>,
    width: usize,
    height: usize,
}

impl InkMap {
    /// Samples the `width` x `height` plane frame at `scale` working pixels
    /// per plane-frame pixel and binarizes it.
    fn new(
        luma: &LumaSampler<'_>,
        map: &PlaneMap,
        size: (usize, usize),
        scale: f64,
    ) -> Option<Self> {
        let (width, height) = size;
        let mut gray = Vec::with_capacity(width.checked_mul(height)?);
        for gy in 0..height {
            let y = (usize_to_f64(gy) + 0.5) / scale;
            for gx in 0..width {
                let x = (usize_to_f64(gx) + 0.5) / scale;
                // Outside the photo counts as paper.
                let value = project(map, x, y)
                    .and_then(|(sx, sy)| luma.at(sx, sy))
                    .unwrap_or_else(|| f64::from(u8::MAX));
                gray.push(value);
            }
        }
        let integral = Integral::new(&gray, width, height)?;
        let radius = height.checked_div(MEAN_RADIUS_DIVISOR)?.max(4);
        let mut ink = Vec::with_capacity(gray.len());
        for gy in 0..height {
            let y0 = gy.saturating_sub(radius);
            let y1 = gy.saturating_add(radius).saturating_add(1).min(height);
            for gx in 0..width {
                let x0 = gx.saturating_sub(radius);
                let x1 = gx.saturating_add(radius).saturating_add(1).min(width);
                let value = gray.get(gy.checked_mul(width)?.checked_add(gx)?).copied()?;
                let mean = integral.mean(x0, y0, x1, y1)?;
                ink.push(value < INK_RATIO * mean);
            }
        }
        Some(Self { ink, width, height })
    }

    /// Ink pixels in row `y` from column `x0` to before `x1`.
    fn count(&self, y: usize, x0: usize, x1: usize) -> usize {
        let start = y.saturating_mul(self.width);
        self.ink
            .get(start.saturating_add(x0)..start.saturating_add(x1))
            .map_or(0, |row| row.iter().filter(|&&i| i).count())
    }
}

/// Summed-area table of a gray image.
#[derive(Debug)]
struct Integral {
    sums: Vec<f64>,
    stride: usize,
}

impl Integral {
    fn new(gray: &[f64], width: usize, height: usize) -> Option<Self> {
        let stride = width.checked_add(1)?;
        let mut sums = vec![0.0; stride.checked_mul(height.checked_add(1)?)?];
        for y in 0..height {
            let mut row_sum = 0.0;
            for x in 0..width {
                row_sum += gray.get(y.checked_mul(width)?.checked_add(x)?).copied()?;
                let above = sums.get(y.checked_mul(stride)?.checked_add(x)?.checked_add(1)?)?;
                let value = row_sum + above;
                let at = y
                    .checked_add(1)?
                    .checked_mul(stride)?
                    .checked_add(x)?
                    .checked_add(1)?;
                *sums.get_mut(at)? = value;
            }
        }
        Some(Self { sums, stride })
    }

    fn at(&self, x: usize, y: usize) -> Option<f64> {
        self.sums
            .get(y.checked_mul(self.stride)?.checked_add(x)?)
            .copied()
    }

    /// Mean over columns `x0..x1` and rows `y0..y1`.
    fn mean(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Option<f64> {
        let area = x1.checked_sub(x0)?.checked_mul(y1.checked_sub(y0)?)?;
        if area == 0 {
            return None;
        }
        let sum = self.at(x1, y1)? - self.at(x0, y1)? - self.at(x1, y0)? + self.at(x0, y0)?;
        Some(sum / usize_to_f64(area))
    }
}

/// One text line crossing one strip.
#[derive(Debug, Clone, Copy)]
struct Band {
    strip: usize,
    /// Working-image column of the strip centre.
    x: f64,
    /// Ink-weighted centre row.
    y: f64,
    height: usize,
}

/// The ink bands of every strip, in strip order and top to bottom.
fn bands(ink: &InkMap) -> Option<Vec<Band>> {
    let mut found = Vec::new();
    for strip in 0..STRIPS {
        let x0 = ink.width.checked_mul(strip)?.checked_div(STRIPS)?;
        let x1 = ink
            .width
            .checked_mul(strip.checked_add(1)?)?
            .checked_div(STRIPS)?;
        let strip_width = x1.checked_sub(x0)?;
        let min_count = strip_width.checked_div(8)?.max(1);
        let min_ink = strip_width.checked_mul(2)?;
        let x = usize_to_f64(x0.checked_add(x1)?) / 2.0;
        // (first row, last inked row, ink, ink-weighted row sum)
        let mut run: Option<(usize, usize, usize, f64)> = None;
        for y in 0..=ink.height {
            let count = if y < ink.height {
                ink.count(y, x0, x1)
            } else {
                0
            };
            if count >= min_count {
                let (start, _, total, moment) = run.unwrap_or((y, y, 0, 0.0));
                run = Some((
                    start,
                    y,
                    total.saturating_add(count),
                    usize_to_f64(count).mul_add(usize_to_f64(y), moment),
                ));
            } else if let Some((start, last, total, moment)) = run {
                // A single row without ink does not end a band.
                if y < ink.height && y.saturating_sub(last) < 2 {
                    continue;
                }
                if total >= min_ink {
                    found.push(Band {
                        strip,
                        x,
                        y: moment / usize_to_f64(total),
                        height: last.checked_sub(start)?.checked_add(1)?,
                    });
                }
                run = None;
            }
        }
    }
    let mut heights: Vec<usize> = found.iter().map(|b| b.height).collect();
    heights.sort_unstable();
    let median = usize_to_f64(heights.get(heights.len().checked_div(2)?).copied()?);
    found.retain(|b| usize_to_f64(b.height) <= MAX_BAND_RATIO * median);
    Some(found)
}

/// Median distance between neighbouring bands in a strip.
fn line_spacing(bands: &[Band]) -> Option<f64> {
    let mut gaps: Vec<f64> = bands
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] if a.strip == b.strip => Some(b.y - a.y),
            _ => None,
        })
        .collect();
    gaps.sort_by(f64::total_cmp);
    gaps.get(gaps.len().checked_div(2)?).copied()
}

/// A text line being followed across the strips.
#[derive(Debug)]
struct Chain {
    points: Vec<Band>,
}

impl Chain {
    fn last(&self) -> Option<&Band> {
        self.points.last()
    }

    /// Predicted row of the line at working column `x`.
    fn predict(&self, x: f64) -> Option<f64> {
        let last = self.last()?;
        let back = self.points.len().saturating_sub(SLOPE_POINTS);
        let first = self.points.get(back)?;
        let run = last.x - first.x;
        let slope = if run > 0.0 {
            (last.y - first.y) / run
        } else {
            0.0
        };
        Some(slope.mul_add(x - last.x, last.y))
    }
}

/// Links the bands into lines of at least [`MIN_LINE_POINTS`] points.
fn link(bands: &[Band], spacing: f64) -> Vec<Vec<Band>> {
    let tolerance = LINK_TOLERANCE * spacing;
    let mut chains: Vec<Chain> = Vec::new();
    let mut start = 0;
    while let Some(first) = bands.get(start) {
        let strip = first.strip;
        let end = bands
            .iter()
            .skip(start)
            .position(|b| b.strip != strip)
            .map_or(bands.len(), |n| start.saturating_add(n));
        let current = bands.get(start..end).unwrap_or_default();
        // Candidate pairs (distance, band, chain), nearest first.
        let mut pairs = Vec::new();
        for (bi, band) in current.iter().enumerate() {
            for (ci, chain) in chains.iter().enumerate() {
                let Some(last) = chain.last() else { continue };
                if strip.saturating_sub(last.strip) > MAX_SKIP.saturating_add(1) {
                    continue;
                }
                if let Some(predicted) = chain.predict(band.x) {
                    let distance = (band.y - predicted).abs();
                    if distance <= tolerance {
                        pairs.push((distance, bi, ci));
                    }
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut band_used = vec![false; current.len()];
        let mut chain_used = vec![false; chains.len()];
        for (_, bi, ci) in pairs {
            let (Some(band_flag), Some(chain_flag)) = (band_used.get(bi), chain_used.get(ci))
            else {
                continue;
            };
            if *band_flag || *chain_flag {
                continue;
            }
            if let (Some(band), Some(chain)) = (current.get(bi), chains.get_mut(ci)) {
                chain.points.push(*band);
            }
            if let Some(flag) = band_used.get_mut(bi) {
                *flag = true;
            }
            if let Some(flag) = chain_used.get_mut(ci) {
                *flag = true;
            }
        }
        for (band, used) in current.iter().zip(&band_used) {
            if !used {
                chains.push(Chain {
                    points: vec![*band],
                });
            }
        }
        start = end;
    }
    chains
        .into_iter()
        .map(|c| c.points)
        .filter(|points| points.len() >= MIN_LINE_POINTS)
        .collect()
}

/// The fit's basis at position `s` on a line at height fraction `v`: the
/// top edge's four functions weighted by `1 - v`, then the bottom edge's
/// weighted by `v`.
fn basis(s: f64, v: f64) -> Unknowns {
    let pin = s * (1.0 - s);
    let edge = [pin, pin * s, pin * s * s, s - 0.5];
    let mut row = Unknowns::zeros();
    for (k, value) in edge.iter().enumerate() {
        if let Some(top) = row.get_mut(k) {
            *top = (1.0 - v) * value;
        }
        if let Some(bottom) = row.get_mut(k.saturating_add(4)) {
            *bottom = v * value;
        }
    }
    row
}

/// A line's points as `(basis, y)`, both minus their means over the line,
/// which removes the line's own offset from the fit.
fn centred_rows(points: &[(f64, f64)], height: f64) -> Option<Vec<(Unknowns, f64)>> {
    let count = usize_to_f64(points.len());
    if points.is_empty() {
        return None;
    }
    let v = points.iter().map(|p| p.1).sum::<f64>() / count / height;
    let rows: Vec<(Unknowns, f64)> = points.iter().map(|&(s, y)| (basis(s, v), y)).collect();
    let mean_basis = rows.iter().fold(Unknowns::zeros(), |acc, r| acc + r.0) / count;
    let mean_y = rows.iter().map(|r| r.1).sum::<f64>() / count;
    Some(
        rows.into_iter()
            .map(|(b, y)| (b - mean_basis, y - mean_y))
            .collect(),
    )
}

/// Least-squares solution over the lines' centred rows.
fn solve(lines: &[Vec<(f64, f64)>], height: f64) -> Option<Unknowns> {
    let mut normal = Normal::zeros();
    let mut rhs = Unknowns::zeros();
    for line in lines {
        for (b, y) in centred_rows(line, height)? {
            normal += b * b.transpose();
            rhs += b * y;
        }
    }
    let solution = normal.lu().solve(&rhs)?;
    solution.iter().all(|v| v.is_finite()).then_some(solution)
}

/// Fits the top and bottom edges to `lines` of `(s, y)` plane-frame points
/// with outlier rejection; `cutoff_floor` is the smallest outlier cut-off.
fn fit_edges(
    mut lines: Vec<Vec<(f64, f64)>>,
    height: f64,
    cutoff_floor: f64,
) -> Option<(EdgeCurve, EdgeCurve)> {
    for _ in 0..FIT_PASSES {
        let solution = solve(&lines, height)?;
        let mut residuals = Vec::new();
        let mut per_line = Vec::with_capacity(lines.len());
        for line in &lines {
            let line_residuals: Vec<f64> = centred_rows(line, height)?
                .iter()
                .map(|(b, y)| (y - b.dot(&solution)).abs())
                .collect();
            residuals.extend_from_slice(&line_residuals);
            per_line.push(line_residuals);
        }
        residuals.sort_by(f64::total_cmp);
        let median = residuals.get(residuals.len().checked_div(2)?).copied()?;
        let cutoff = (OUTLIER_MEDIANS * median).max(cutoff_floor);
        for (line, line_residuals) in lines.iter_mut().zip(&per_line) {
            let mut keep = line_residuals.iter().map(|&r| r <= cutoff);
            line.retain(|_| keep.next().unwrap_or(false));
        }
        lines.retain(|line| line.len() >= MIN_LINE_POINTS);
        if lines.len() < MIN_LINES {
            return None;
        }
    }
    let solution = solve(&lines, height)?;
    let mut rows = lines.iter().map(|line| {
        let count = usize_to_f64(line.len());
        line.iter().map(|p| p.1).sum::<f64>() / count / height
    });
    let first = rows.next()?;
    let (low, high) = rows.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if high - low < MIN_LINE_SPREAD {
        return None;
    }
    let edge = |offset: usize| -> Option<EdgeCurve> {
        let coefficient = |k: usize| solution.get(offset.checked_add(k)?).copied();
        Some(EdgeCurve::centred(
            [coefficient(0)?, coefficient(1)?, coefficient(2)?],
            coefficient(3)?,
        ))
    };
    Some((edge(0)?, edge(4)?))
}

/// The top and bottom edge curves of the `width` x `height` plane frame
/// that [`super`] maps onto the photo with `map`, from the text lines, or
/// `None` if there are too few lines or they do not cover the page.
pub fn text_line_edges(
    luma: &LumaSampler<'_>,
    map: &PlaneMap,
    width: f64,
    height: f64,
) -> Option<(EdgeCurve, EdgeCurve)> {
    let scale = (WORK_SIDE / width.max(height)).min(1.0);
    let side = |length: f64| usize::try_from(f64_to_u64((length * scale).round())).ok();
    let work = (side(width)?, side(height)?);
    if work.0 < MIN_WORK_SIDE || work.1 < MIN_WORK_SIDE {
        return None;
    }
    let ink = InkMap::new(luma, map, work, scale)?;
    let found = bands(&ink)?;
    let spacing = line_spacing(&found)?;
    let work_width = usize_to_f64(ink.width);
    let lines: Vec<Vec<(f64, f64)>> = link(&found, spacing)
        .into_iter()
        .map(|points| {
            points
                .iter()
                .map(|b| (b.x / work_width, b.y / scale))
                .collect()
        })
        .collect();
    if lines.len() < MIN_LINES {
        return None;
    }
    fit_edges(lines, height, MIN_OUTLIER / scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points on lines at heights `rows` bent by the edges `top` and `bottom`.
    fn lines_between(
        top: EdgeCurve,
        bottom: EdgeCurve,
        rows: &[f64],
        height: f64,
    ) -> Vec<Vec<(f64, f64)>> {
        rows.iter()
            .map(|&v| {
                (0..40)
                    .map(|i| {
                        let s = (f64::from(i) + 0.5) / 40.0;
                        let y = (1.0 - v).mul_add(top.offset(s), v * (height + bottom.offset(s)));
                        (s, y)
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn fit_recovers_the_edges_up_to_their_mean() {
        let top = EdgeCurve::centred([-40.0, 25.0, 10.0], 6.0);
        let bottom = EdgeCurve::centred([30.0, -10.0, 5.0], -3.0);
        let rows: Vec<f64> = (0..10)
            .map(|i| 0.08f64.mul_add(f64::from(i), 0.1))
            .collect();
        let mut lines = lines_between(top, bottom, &rows, 600.0);
        // A stray point, as from a neighbouring line.
        if let Some(point) = lines.get_mut(3).and_then(|l| l.get_mut(7)) {
            point.1 += 20.0;
        }
        let (found_top, found_bottom) = fit_edges(lines, 600.0, 0.5).unwrap();
        for i in 0..=20 {
            let s = f64::from(i) / 20.0;
            assert!(
                (found_top.offset(s) - top.offset(s)).abs() < 0.05,
                "top at {s}"
            );
            assert!(
                (found_bottom.offset(s) - bottom.offset(s)).abs() < 0.05,
                "bottom at {s}"
            );
        }
    }

    #[test]
    fn lines_in_a_narrow_band_give_no_edges() {
        let flat = EdgeCurve::centred([0.0; 3], 0.0);
        let rows: Vec<f64> = (0..8).map(|i| 0.02f64.mul_add(f64::from(i), 0.4)).collect();
        assert_eq!(
            fit_edges(lines_between(flat, flat, &rows, 600.0), 600.0, 0.5),
            None
        );
    }
}
