use image::GrayImage;
use imageproc::contours::{BorderType, find_contours};
use imageproc::contrast::{ThresholdType, otsu_level, threshold};
use imageproc::distance_transform::Norm;
use imageproc::edges::canny;
use imageproc::geometry::{approximate_polygon_dp, arc_length, convex_hull};
use imageproc::morphology::{close, dilate};
use imageproc::point::Point as IPoint;
use scanner_core::filter::gaussian_blur;
use scanner_core::num::{f32_to_u32, f64_to_f32, i32_to_f32, u32_to_f32, usize_to_f32};
use scanner_core::{DocumentCandidate, ImageView, PixelFormat, Point, Quadrilateral, ScannerError};

use crate::downscale::downscale_gray;

/// Tuning for [`detect`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct DetectionOptions {
    /// Longest side of the analysis frame, in pixels.
    pub analysis_size: u32,
    /// Gaussian blur sigma applied before edge detection.
    pub blur_sigma: f32,
    /// Lower Canny gradient threshold.
    pub canny_low: f32,
    /// Upper Canny gradient threshold.
    pub canny_high: f32,
    /// Smallest document area as a fraction of the frame.
    pub min_area_ratio: f32,
    /// Most candidates to return.
    pub max_candidates: usize,
}

impl DetectionOptions {
    /// Default analysis frame size; matches the live 640 x 480 preview.
    pub const DEFAULT_ANALYSIS_SIZE: u32 = 640;
}

impl Default for DetectionOptions {
    fn default() -> Self {
        Self {
            analysis_size: Self::DEFAULT_ANALYSIS_SIZE,
            blur_sigma: 1.5,
            canny_low: 20.0,
            canny_high: 60.0,
            min_area_ratio: 0.1,
            max_candidates: 3,
        }
    }
}

/// Polygon tolerances to try, as fractions of the hull perimeter.
const DP_EPSILONS: [f64; 4] = [0.02, 0.04, 0.06, 0.1];

/// Corners closer than this fraction of the frame diagonal are duplicates.
const DUPLICATE_DISTANCE: f32 = 0.03;

/// Corners move this many analysis pixels toward the centre after fitting.
///
/// Edge maps sit on the paper boundary, so the fitted outline includes a
/// sliver of background. Moving inward keeps that sliver out of the page.
const EDGE_INSET: f32 = 1.5;

/// Weights of the confidence terms; they sum to 1.
const EDGE_WEIGHT: f32 = 0.5;
const GEOMETRY_WEIGHT: f32 = 0.3;
const AREA_WEIGHT: f32 = 0.2;

/// Gaussian blur of a grayscale frame (see [`scanner_core::filter::gaussian_blur`]).
fn blur(image: &GrayImage, sigma: f32) -> Result<GrayImage, ScannerError> {
    let view = ImageView::try_new(
        image.width(),
        image.height(),
        PixelFormat::Gray8,
        image.as_raw(),
    )?;
    let data = gaussian_blur(&view, sigma).into_data();
    GrayImage::from_raw(image.width(), image.height(), data)
        .ok_or(ScannerError::TransformationFailed)
}

/// Finds likely document boundaries in `image`, best first.
///
/// Two binary maps are searched: closed Canny edges, and an Otsu threshold
/// that catches a bright page on a darker background. Each outer contour is
/// reduced to its convex hull and simplified with Douglas-Peucker; convex
/// quadrilaterals that are large enough are scored by edge support,
/// shape, and size. Corners are returned in the coordinates of `image`.
///
/// An empty result means no document was found.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidGeometry`] if `analysis_size` is zero.
pub fn detect(
    image: &ImageView<'_>,
    options: &DetectionOptions,
) -> Result<Vec<DocumentCandidate>, ScannerError> {
    let frame = downscale_gray(image, options.analysis_size)?;
    let blurred = blur(&frame.image, options.blur_sigma)?;

    let edges = close(
        &canny(&blurred, options.canny_low, options.canny_high),
        Norm::LInf,
        2,
    );
    let mask = threshold(&blurred, otsu_level(&blurred), ThresholdType::Binary);
    // Thick edges tolerate small offsets when scoring edge support.
    let support = dilate(&edges, Norm::LInf, 2);

    let (w, h) = (u32_to_f32(blurred.width()), u32_to_f32(blurred.height()));
    let frame_area = w * h;
    let diagonal = w.hypot(h);

    let mut found: Vec<DocumentCandidate> = Vec::new();
    for map in [&edges, &mask] {
        for quad in quadrilaterals(map, frame_area * options.min_area_ratio) {
            let area_ratio = (quad.area() / frame_area).clamp(0.0, 1.0);
            let geometry_score = geometry_score(&quad);
            let edge_score = edge_support(&support, &quad);
            let confidence = AREA_WEIGHT.mul_add(
                (area_ratio / 0.5).min(1.0),
                EDGE_WEIGHT.mul_add(edge_score, GEOMETRY_WEIGHT * geometry_score),
            );
            insert_unique(
                &mut found,
                DocumentCandidate {
                    corners: quad,
                    confidence,
                    area_ratio,
                    geometry_score,
                },
                diagonal * DUPLICATE_DISTANCE,
            );
        }
    }

    found.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    found.truncate(options.max_candidates);
    let scale = u32_to_f32(frame.factor);
    for c in &mut found {
        c.corners = c.corners.scaled(scale, scale);
    }
    Ok(found)
}

/// Keeps the better of two near-identical candidates.
fn insert_unique(
    found: &mut Vec<DocumentCandidate>,
    candidate: DocumentCandidate,
    min_distance: f32,
) {
    match found
        .iter_mut()
        .find(|c| c.corners.max_corner_distance(&candidate.corners) < min_distance)
    {
        Some(existing) if existing.confidence < candidate.confidence => *existing = candidate,
        Some(_) => {}
        None => found.push(candidate),
    }
}

/// Returns convex quadrilaterals traced from the outer contours of `map`.
fn quadrilaterals(map: &GrayImage, min_area: f32) -> Vec<Quadrilateral> {
    find_contours::<i32>(map)
        .into_iter()
        .filter(|c| c.border_type == BorderType::Outer && c.points.len() >= 4)
        .filter_map(|contour| {
            let hull = convex_hull(contour.points.clone());
            let perimeter = arc_length(&hull, true);
            let rough = DP_EPSILONS.iter().find_map(|eps| {
                let poly = approximate_polygon_dp(&hull, perimeter * eps, true);
                to_quad(&poly).filter(|q| q.is_convex() && q.area() >= min_area)
            })?;
            let refined = refine(&rough, &contour.points);
            Some(inset(
                if refined.is_convex() {
                    &refined
                } else {
                    &rough
                },
                EDGE_INSET,
            ))
        })
        .collect()
}

/// Running sums for a total-least-squares line fit.
#[derive(Debug, Default, Clone, Copy)]
struct LineFit {
    n: f64,
    sx: f64,
    sy: f64,
    sxx: f64,
    sxy: f64,
    syy: f64,
}

impl LineFit {
    fn add(&mut self, x: f64, y: f64) {
        self.n += 1.0;
        self.sx += x;
        self.sy += y;
        self.sxx = x.mul_add(x, self.sxx);
        self.sxy = x.mul_add(y, self.sxy);
        self.syy = y.mul_add(y, self.syy);
    }

    /// Returns a point on the line and its unit direction.
    fn line(&self) -> Option<((f64, f64), (f64, f64))> {
        if self.n < MIN_SIDE_POINTS {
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

/// Fewest contour points needed to fit a side.
const MIN_SIDE_POINTS: f64 = 8.0;

/// Ignore contour points this close to a corner, as a fraction of side length.
const CORNER_MARGIN: f32 = 0.1;

fn intersect(a: ((f64, f64), (f64, f64)), b: ((f64, f64), (f64, f64))) -> Option<Point> {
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

/// Sharpens rough corners by fitting a line to the contour points along
/// each side and intersecting neighbouring lines.
///
/// Douglas-Peucker keeps existing contour vertices, which sit off the true
/// corner when the corner is rounded by blur. A side fit uses every point
/// along the edge, so it is accurate to a fraction of a pixel.
fn refine(rough: &Quadrilateral, contour: &[IPoint<i32>]) -> Quadrilateral {
    let corners = rough.corners();
    let sides: Vec<(Point, Point)> = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| (*a, *b))
        .collect();
    let mut fits = [LineFit::default(); 4];
    for vertex in contour {
        let p = Point::new(i32_to_f32(vertex.x), i32_to_f32(vertex.y));
        let nearest = sides
            .iter()
            .zip(fits.iter_mut())
            .map(|((a, b), fit)| (segment_distance(p, *a, *b), a, b, fit))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((dist, a, b, fit)) = nearest {
            let margin = a.distance(*b) * CORNER_MARGIN;
            if dist <= margin && p.distance(*a) > margin && p.distance(*b) > margin {
                fit.add(f64::from(p.x), f64::from(p.y));
            }
        }
    }
    let lines = fits.map(|f| f.line());
    let mut refined = corners;
    // Corner i joins side i-1 (ending at it) and side i (starting at it).
    for (i, corner) in refined.iter_mut().enumerate() {
        let prev = lines.get(i.checked_sub(1).unwrap_or(3)).copied().flatten();
        let next = lines.get(i).copied().flatten();
        if let (Some(a), Some(b)) = (prev, next)
            && let Some(p) = intersect(a, b)
            && p.distance(*corner)
                <= rough.bounding_box().width.max(rough.bounding_box().height) * CORNER_MARGIN
        {
            *corner = p;
        }
    }
    let [top_left, top_right, bottom_right, bottom_left] = refined;
    Quadrilateral {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

/// Moves each corner `amount` pixels toward the centroid.
fn inset(quad: &Quadrilateral, amount: f32) -> Quadrilateral {
    let c = quad.corners();
    let cx = c.iter().map(|p| p.x).sum::<f32>() / 4.0;
    let cy = c.iter().map(|p| p.y).sum::<f32>() / 4.0;
    let moved = c.map(|p| {
        let len = (cx - p.x).hypot(cy - p.y);
        if len <= amount {
            return p;
        }
        let t = amount / len;
        Point::new((cx - p.x).mul_add(t, p.x), (cy - p.y).mul_add(t, p.y))
    });
    let [top_left, top_right, bottom_right, bottom_left] = moved;
    Quadrilateral {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

/// Distance from `p` to the segment `a`-`b`.
fn segment_distance(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx.mul_add(dx, dy * dy);
    if len2 <= f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    p.distance(Point::new(dx.mul_add(t, a.x), dy.mul_add(t, a.y)))
}

fn to_quad(poly: &[IPoint<i32>]) -> Option<Quadrilateral> {
    let points: &[IPoint<i32>; 4] = poly.try_into().ok()?;
    Some(Quadrilateral::from_unordered(points.map(|vertex| {
        Point::new(i32_to_f32(vertex.x), i32_to_f32(vertex.y))
    })))
}

/// Scores how close the shape is to a rectangle seen head-on, in `0.0..=1.0`.
///
/// Combines the ratio of opposite side lengths and how close each corner
/// angle is to 90 degrees.
fn geometry_score(q: &Quadrilateral) -> f32 {
    let c = q.corners();
    let sides = [
        q.top_left.distance(q.top_right),
        q.top_right.distance(q.bottom_right),
        q.bottom_right.distance(q.bottom_left),
        q.bottom_left.distance(q.top_left),
    ];
    let [top, right, bottom, left] = sides;
    let ratio = |a: f32, b: f32| {
        if a.max(b) > 0.0 {
            a.min(b) / a.max(b)
        } else {
            0.0
        }
    };
    let parallel = f32::midpoint(ratio(top, bottom), ratio(left, right));

    let mut worst_cos = 0.0_f32;
    for ((prev, cur), next) in c
        .iter()
        .cycle()
        .skip(3)
        .zip(c.iter())
        .zip(c.iter().cycle().skip(1))
    {
        let (ax, ay) = (prev.x - cur.x, prev.y - cur.y);
        let (bx, by) = (next.x - cur.x, next.y - cur.y);
        let norm = ax.hypot(ay) * bx.hypot(by);
        if norm > 0.0 {
            worst_cos = worst_cos.max((ax.mul_add(bx, ay * by) / norm).abs());
        }
    }
    (parallel * (1.0 - worst_cos)).clamp(0.0, 1.0)
}

/// Fraction of points sampled along the quadrilateral's edges that lie on an edge pixel.
fn edge_support(support: &GrayImage, quad: &Quadrilateral) -> f32 {
    const SAMPLES_PER_SIDE: u16 = 32;
    let corners = quad.corners();
    let mut hits = 0_usize;
    let mut total = 0_usize;
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        for step in 0..SAMPLES_PER_SIDE {
            let t = (f32::from(step) + 0.5) / f32::from(SAMPLES_PER_SIDE);
            let x = f32_to_u32((end.x - start.x).mul_add(t, start.x));
            let y = f32_to_u32((end.y - start.y).mul_add(t, start.y));
            total = total.saturating_add(1);
            if support.get_pixel_checked(x, y).is_some_and(|p| p.0 != [0]) {
                hits = hits.saturating_add(1);
            }
        }
    }
    if total == 0 {
        return 0.0;
    }
    f64_to_f32(f64::from(usize_to_f32(hits)) / f64::from(usize_to_f32(total)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;
    use imageproc::drawing::draw_polygon_mut;
    use scanner_core::{ImageBuffer, PixelFormat};

    fn scene(width: u32, height: u32, corners: [(i32, i32); 4]) -> ImageBuffer {
        let mut img = GrayImage::from_pixel(width, height, Luma([45]));
        let poly: Vec<IPoint<i32>> = corners.iter().map(|&(x, y)| IPoint::new(x, y)).collect();
        draw_polygon_mut(&mut img, &poly, Luma([225]));
        ImageBuffer::try_new(width, height, PixelFormat::Gray8, img.into_raw()).unwrap()
    }

    fn assert_close(got: &Quadrilateral, want: [(i32, i32); 4], tol: f32) {
        for (g, (x, y)) in got.corners().iter().zip(want) {
            let d = g.distance(Point::new(i32_to_f32(x), i32_to_f32(y)));
            assert!(
                d <= tol,
                "corner {g:?} is {d} px from ({x}, {y}); quad {got:?}"
            );
        }
    }

    #[test]
    fn finds_tilted_page() {
        let corners = [(120, 60), (520, 90), (500, 420), (90, 400)];
        let img = scene(640, 480, corners);
        let found = detect(&img.view(), &DetectionOptions::default()).unwrap();
        let best = found.first().expect("a candidate");
        assert_close(&best.corners, corners, 4.0);
        assert!(best.confidence > 0.7, "confidence {}", best.confidence);
        assert!(best.area_ratio > 0.3);
    }

    #[test]
    fn maps_back_to_full_resolution() {
        let corners = [(400, 300), (2600, 250), (2700, 3600), (300, 3700)];
        let img = scene(3000, 4000, corners);
        let found = detect(&img.view(), &DetectionOptions::default()).unwrap();
        let best = found.first().expect("a candidate");
        assert_close(&best.corners, corners, 15.0);
    }

    #[test]
    fn blank_frame_has_no_document() {
        let img = ImageBuffer::filled(320, 240, PixelFormat::Rgb8, 128).unwrap();
        let found = detect(&img.view(), &DetectionOptions::default()).unwrap();
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn small_document_is_ignored() {
        let img = scene(640, 480, [(300, 200), (340, 200), (340, 240), (300, 240)]);
        let found = detect(&img.view(), &DetectionOptions::default()).unwrap();
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn rectangle_scores_higher_than_skewed_shape() {
        let rect = Quadrilateral::full_frame(100.0, 140.0);
        let mut skew = rect;
        skew.top_right = Point::new(60.0, 30.0);
        assert!(geometry_score(&rect) > 0.99);
        assert!(geometry_score(&skew) < geometry_score(&rect));
    }
}
