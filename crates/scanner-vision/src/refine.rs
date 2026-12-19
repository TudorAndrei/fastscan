use scanner_core::num::{f32_to_u32, u32_to_f32, usize_to_f32};
use scanner_core::{DocumentCandidate, ImageView, Point, Quadrilateral, ScannerError, luma};

use crate::detect::{DetectionOptions, clamp_to_frame, detect};
use crate::downscale::scale_factor;
use crate::line::{Line, LineFit, intersect, line_distance};

/// Half-width of the edge search around a detected side, in analysis pixels.
const SEARCH_ANALYSIS_PX: f32 = 4.0;

/// Full-resolution pixels added to the search half-width.
const SEARCH_MARGIN_PX: f32 = 2.0;

/// Largest accepted search half-width, in pixels; it bounds the cost.
const MAX_SEARCH_RADIUS: f32 = 64.0;

/// Edge samples taken along each side.
const SAMPLES_PER_SIDE: u16 = 64;

/// Fraction of each side skipped at both ends, where corners round the edge.
const END_MARGIN: f32 = 0.08;

/// Weakest edge that counts, as a gray-level change across 2 pixels.
const MIN_EDGE_STRENGTH: f32 = 8.0;

/// Refined sides move this many pixels into the page, so that the
/// rectified page has no background along its border.
const REFINED_INSET: f64 = 1.0;

/// Line fits per side; each later fit drops samples far from the previous line.
const FIT_PASSES: usize = 3;

/// Smallest outlier cut-off, in pixels.
const MIN_OUTLIER_PX: f64 = 1.0;

/// Outlier cut-off as a multiple of the median sample distance.
const OUTLIER_MEDIANS: f64 = 3.0;

/// A smaller frame suppresses thin lines that can close a contour inside the page.
const RETRY_SIZE: u32 = 320;
const RETRY_BELOW: f32 = 0.85;
/// A very weak outline needs support at a second scale before we crop the photo.
const WEAK_OUTLINE: f32 = 0.5;

/// Finds documents in a still photo and refines their corners at full resolution.
///
/// [`detect`] works on a frame shrunk to `options.analysis_size`, so its
/// corners are only accurate to a few photo pixels. This function runs it,
/// retries at a 320-pixel limit for uncertain outlines, then runs [`refine_corners`]
/// with a search band of 4 pixels at the selected scale (plus 2 photo pixels).
/// A weak outline with no second detection leaves the whole photo for review.
///
/// Use [`detect`] for live preview frames, where the corners are smoothed
/// and only drawn.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidGeometry`] if `analysis_size` is zero.
pub fn detect_photo(
    image: &ImageView<'_>,
    options: &DetectionOptions,
) -> Result<Vec<DocumentCandidate>, ScannerError> {
    let mut found = detect(image, options)?;
    let mut factor = scale_factor(image.width(), image.height(), options.analysis_size);
    let coarse_factor = scale_factor(image.width(), image.height(), RETRY_SIZE);
    let score = found.first().map_or(0.0, |c| c.confidence);
    if score < RETRY_BELOW && coarse_factor > factor {
        let coarse = detect(
            image,
            &DetectionOptions {
                analysis_size: RETRY_SIZE,
                ..*options
            },
        )?;
        if coarse.first().is_some_and(|c| c.confidence > score) {
            found = coarse;
            factor = coarse_factor;
        } else if coarse.is_empty() && score < WEAK_OUTLINE {
            found.clear();
        }
    }
    let radius = SEARCH_ANALYSIS_PX.mul_add(u32_to_f32(factor), SEARCH_MARGIN_PX);
    let (width, height) = (u32_to_f32(image.width()), u32_to_f32(image.height()));
    for candidate in &mut found {
        let refined = refine_corners(image, &candidate.corners, radius);
        candidate.corners = clamp_to_frame(&refined, width, height);
    }
    Ok(found)
}

/// Moves `corners` onto the page edges of the full-resolution `image`.
///
/// For each side, the function samples the gray-level profile across the
/// side at 64 points, within `search_radius` pixels (at most 64), and
/// takes the strongest gradient as the edge, to a fraction of a pixel. A
/// total-least-squares line fit, repeated without outlying samples, gives
/// each side; neighbouring sides cross at the new corners. The fitted
/// sides are then moved 1 pixel into the page.
///
/// A corner whose sides have too few edge samples, or that would move
/// more than twice `search_radius`, keeps its old position. If the result
/// is not convex, `corners` is returned unchanged.
#[must_use]
pub fn refine_corners(
    image: &ImageView<'_>,
    corners: &Quadrilateral,
    search_radius: f32,
) -> Quadrilateral {
    let radius = search_radius.clamp(1.0, MAX_SEARCH_RADIUS);
    let old = corners.corners();
    let centre = Point::new(
        old.iter().map(|p| p.x).sum::<f32>() / 4.0,
        old.iter().map(|p| p.y).sum::<f32>() / 4.0,
    );
    let lines = [0_usize, 1, 2, 3].map(|i| {
        let a = old.get(i).copied()?;
        let b = old
            .get(i.wrapping_add(1).checked_rem(4).unwrap_or(0))
            .copied()?;
        fit_side(image, a, b, centre, radius)
    });
    let mut refined = old;
    // Corner i joins side i-1 (ending at it) and side i (starting at it).
    for ((corner, prev), next) in refined
        .iter_mut()
        .zip(lines.iter().cycle().skip(3))
        .zip(lines.iter())
    {
        if let (Some(a), Some(b)) = (prev, next)
            && let Some(p) = intersect(*a, *b)
            && p.distance(*corner) <= 2.0 * radius
        {
            *corner = p;
        }
    }
    let [top_left, top_right, bottom_right, bottom_left] = refined;
    let quad = Quadrilateral {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    };
    if quad.is_convex() { quad } else { *corners }
}

/// Fits the page edge near the side `a`-`b`, moved inward by [`REFINED_INSET`].
fn fit_side(image: &ImageView<'_>, a: Point, b: Point, centre: Point, radius: f32) -> Option<Line> {
    let len = a.distance(b);
    if len < 1.0 {
        return None;
    }
    let tangent = ((b.x - a.x) / len, (b.y - a.y) / len);
    let mut normal = (-tangent.1, tangent.0);
    let mid = Point::new(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y));
    // Point the normal out of the page.
    if (mid.x - centre.x).mul_add(normal.0, (mid.y - centre.y) * normal.1) < 0.0 {
        normal = (-normal.0, -normal.1);
    }
    let steps = f32_to_u32(radius.ceil());
    let span = 2.0f32.mul_add(-END_MARGIN, 1.0);
    let samples = f32::from(SAMPLES_PER_SIDE);
    let points: Vec<(f64, f64)> = (0..SAMPLES_PER_SIDE)
        .filter_map(|s| {
            let t = span.mul_add((f32::from(s) + 0.5) / samples, END_MARGIN);
            let base = Point::new((b.x - a.x).mul_add(t, a.x), (b.y - a.y).mul_add(t, a.y));
            let offset = edge_offset(image, base, normal, tangent, steps)?;
            Some((
                f64::from(normal.0.mul_add(offset, base.x)),
                f64::from(normal.1.mul_add(offset, base.y)),
            ))
        })
        .collect();
    let line = robust_line(&points)?;
    let ((mx, my), dir) = line;
    let (nx, ny) = (f64::from(normal.0), f64::from(normal.1));
    Some((
        (
            nx.mul_add(-REFINED_INSET, mx),
            ny.mul_add(-REFINED_INSET, my),
        ),
        dir,
    ))
}

/// Fits a line to `points`, then refits without points far from it.
fn robust_line(points: &[(f64, f64)]) -> Option<Line> {
    let fit = |keep: &dyn Fn(f64, f64) -> bool| {
        let mut sums = LineFit::default();
        for &(x, y) in points.iter().filter(|(x, y)| keep(*x, *y)) {
            sums.add(x, y);
        }
        sums.line()
    };
    let mut line = fit(&|_, _| true)?;
    for _ in 1..FIT_PASSES {
        let mut distances: Vec<f64> = points
            .iter()
            .map(|&(x, y)| line_distance(line, x, y))
            .collect();
        distances.sort_by(f64::total_cmp);
        let median = distances
            .get(distances.len().checked_div(2).unwrap_or(0))
            .copied()
            .unwrap_or(0.0);
        let cut = (OUTLIER_MEDIANS * median).max(MIN_OUTLIER_PX);
        let previous = line;
        line = fit(&|x, y| line_distance(previous, x, y) <= cut)?;
    }
    Some(line)
}

/// Returns the offset along `normal`, in pixels from `base`, of the strongest
/// edge within `steps` pixels, or `None` if there is no clear edge.
fn edge_offset(
    image: &ImageView<'_>,
    base: Point,
    normal: (f32, f32),
    tangent: (f32, f32),
    steps: u32,
) -> Option<f32> {
    let reach = u32_to_f32(steps);
    let count = steps.saturating_mul(2).saturating_add(1);
    let mut profile = Vec::new();
    for k in 0..count {
        let offset = u32_to_f32(k) - reach;
        let x = normal.0.mul_add(offset, base.x);
        let y = normal.1.mul_add(offset, base.y);
        // Average three samples along the side to reduce noise.
        let mut sum = 0.0;
        for along in [-1.0_f32, 0.0, 1.0] {
            sum += luma_at(
                image,
                tangent.0.mul_add(along, x),
                tangent.1.mul_add(along, y),
            )?;
        }
        profile.push(sum / 3.0);
    }
    // gradient[j] is the central difference at profile index j + 1.
    let gradient: Vec<f32> = profile
        .windows(3)
        .map(|w| match *w {
            [before, _, after] => (after - before).abs(),
            _ => 0.0,
        })
        .collect();
    let (best, strength) = gradient
        .iter()
        .copied()
        .enumerate()
        .max_by(|x, y| x.1.total_cmp(&y.1))?;
    if strength < MIN_EDGE_STRENGTH {
        return None;
    }
    let before = best
        .checked_sub(1)
        .and_then(|j| gradient.get(j))
        .copied()
        .unwrap_or(strength);
    let after = gradient
        .get(best.saturating_add(1))
        .copied()
        .unwrap_or(strength);
    // Vertex of the parabola through the peak and its two neighbours.
    let curvature = 2.0f32.mul_add(-strength, before) + after;
    let shift = if curvature < -f32::EPSILON {
        (0.5 * (before - after) / curvature).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    Some(usize_to_f32(best) + 1.0 + shift - reach)
}

fn pixel_luma(px: &[u8]) -> f32 {
    f32::from(match *px {
        [v] => v,
        [r, g, b] | [r, g, b, _] => luma(r, g, b),
        _ => 0,
    })
}

/// Bilinear luminance at `(x, y)`, with pixel centres at whole numbers.
fn luma_at(image: &ImageView<'_>, x: f32, y: f32) -> Option<f32> {
    let max_x = u32_to_f32(image.width().saturating_sub(1));
    let max_y = u32_to_f32(image.height().saturating_sub(1));
    if !(0.0..=max_x).contains(&x) || !(0.0..=max_y).contains(&y) {
        return None;
    }
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (x0, y0) = (f32_to_u32(x.floor()), f32_to_u32(y.floor()));
    let x1 = x0.saturating_add(1).min(image.width().saturating_sub(1));
    let y1 = y0.saturating_add(1).min(image.height().saturating_sub(1));
    let at = |px: u32, py: u32| image.pixel(px, py).map(pixel_luma);
    let top = (at(x1, y0)? - at(x0, y0)?).mul_add(fx, at(x0, y0)?);
    let bottom = (at(x1, y1)? - at(x0, y1)?).mul_add(fx, at(x0, y1)?);
    Some((bottom - top).mul_add(fy, top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};
    use imageproc::drawing::draw_polygon_mut;
    use imageproc::point::Point as IPoint;
    use scanner_core::num::i32_to_f32;
    use scanner_core::{ImageBuffer, PixelFormat};

    fn scene(width: u32, height: u32, corners: [(i32, i32); 4]) -> ImageBuffer {
        let mut img = GrayImage::from_pixel(width, height, Luma([45]));
        let poly: Vec<IPoint<i32>> = corners.iter().map(|&(x, y)| IPoint::new(x, y)).collect();
        draw_polygon_mut(&mut img, &poly, Luma([225]));
        ImageBuffer::try_new(width, height, PixelFormat::Gray8, img.into_raw()).unwrap()
    }

    fn truth(corners: [(i32, i32); 4]) -> Quadrilateral {
        Quadrilateral::from_unordered(
            corners.map(|(x, y)| Point::new(i32_to_f32(x), i32_to_f32(y))),
        )
    }

    fn worst(a: &Quadrilateral, b: &Quadrilateral) -> f32 {
        a.max_corner_distance(b)
    }

    const PAGE: [(i32, i32); 4] = [(400, 300), (2600, 250), (2700, 3600), (300, 3700)];

    #[test]
    fn refines_corners_of_a_large_photo() {
        let img = scene(3000, 4000, PAGE);
        let options = DetectionOptions::default();
        let coarse = detect(&img.view(), &options).unwrap();
        let fine = detect_photo(&img.view(), &options).unwrap();
        let (coarse, fine) = (coarse.first().unwrap(), fine.first().unwrap());
        let want = truth(PAGE);
        assert!(
            worst(&fine.corners, &want) <= 1.5,
            "refined {:?} vs {want:?}",
            fine.corners
        );
        assert!(worst(&fine.corners, &want) < worst(&coarse.corners, &want));
        assert_eq!(fine.confidence.to_bits(), coarse.confidence.to_bits());
    }

    #[test]
    fn pulls_offset_corners_back_onto_the_edges() {
        let img = scene(
            1200,
            900,
            [(200, 150), (1000, 150), (1000, 750), (200, 750)],
        );
        let want = truth([(200, 150), (1000, 150), (1000, 750), (200, 750)]);
        let mut rough = want;
        rough.top_left = Point::new(205.0, 146.0);
        rough.bottom_right = Point::new(994.0, 757.0);
        let fine = refine_corners(&img.view(), &rough, 12.0);
        assert!(worst(&fine, &want) <= 1.0, "{fine:?}");
    }

    #[test]
    fn keeps_corners_without_edges() {
        let img = ImageBuffer::filled(400, 300, PixelFormat::Gray8, 128).unwrap();
        let rough = Quadrilateral::full_frame(400.0, 300.0).scaled(0.8, 0.8);
        assert_eq!(refine_corners(&img.view(), &rough, 10.0), rough);
    }

    #[test]
    fn line_distance_is_perpendicular() {
        let line = ((0.0, 0.0), (1.0, 0.0));
        assert!((line_distance(line, 5.0, -2.0) - 2.0).abs() < 1e-9);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

        #[test]
        fn refined_corners_stay_near_the_input(
            dx in -6.0_f32..6.0,
            dy in -6.0_f32..6.0,
            radius in 0.0_f32..200.0,
        ) {
            let img = scene(600, 500, [(100, 80), (500, 90), (480, 420), (120, 400)]);
            let mut rough = truth([(100, 80), (500, 90), (480, 420), (120, 400)]);
            rough.top_left = Point::new(rough.top_left.x + dx, rough.top_left.y + dy);
            let fine = refine_corners(&img.view(), &rough, radius);
            proptest::prop_assert!(fine.is_convex());
            proptest::prop_assert!(worst(&fine, &rough) <= 2.0 * radius.clamp(1.0, MAX_SEARCH_RADIUS));
        }
    }
}
