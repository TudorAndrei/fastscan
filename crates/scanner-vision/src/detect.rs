use image::GrayImage;
use imageproc::contours::{BorderType, find_contours};
use imageproc::contrast::{ThresholdType, otsu_level, threshold};
use imageproc::geometry::{approximate_polygon_dp, arc_length, convex_hull};
use imageproc::point::Point as IPoint;
use scanner_core::filter::gaussian_blur;
use scanner_core::num::{f32_to_u32, f64_to_f32, i32_to_f32, u32_to_f32};
use scanner_core::{DocumentCandidate, ImageView, PixelFormat, Point, Quadrilateral, ScannerError};

use crate::downscale::downscale_color;
use crate::edges::{EdgeMaps, edge_maps};
use crate::line::{LineFit, intersect};
use crate::morph::{close, dilate};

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
            min_area_ratio: 0.04,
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
const EDGE_WEIGHT: f32 = 0.35;
const EDGE_MIN_WEIGHT: f32 = 0.15;
const CONTRAST_WEIGHT: f32 = 0.25;
const GEOMETRY_WEIGHT: f32 = 0.15;
const AREA_WEIGHT: f32 = 0.1;

/// Color distance across a side that gives the full contrast score.
const FULL_CONTRAST: f32 = 24.0;

/// Distance of the contrast strips from a side, in analysis pixels.
const STRIP_OFFSET: f32 = 4.0;

/// A side closer than this to the frame edge, in analysis pixels, lies on the border.
const BORDER_PX: f32 = 3.0;

/// Confidence factor for each side on the frame border: such a side is
/// usually the edge of the desk or of the photo, not of a page.
const BORDER_PENALTY: f32 = 0.5;

/// Corner cosines up to this value (53 to 127 degrees) are normal for a page.
const FULL_CORNER_COS: f32 = 0.6;
/// Corner cosine (26 or 154 degrees) at which a shape is rejected.
const MAX_CORNER_COS: f32 = 0.9;
/// Opposite side ratio from which a shape is normal for a page.
const FULL_SIDE_RATIO: f32 = 0.5;
/// Opposite side ratio at which a shape is rejected.
const MIN_SIDE_RATIO: f32 = 0.2;

/// Canny thresholds of the color difference planes, relative to the
/// luminance thresholds; color steps between page and desk are small.
const CHROMA_CANNY_SCALE: f32 = 0.5;

/// Candidates below this confidence are dropped. Such weak candidates are
/// mostly text blocks, texture or a crumpled receipt; for them the whole
/// photo is a better page.
const MIN_CONFIDENCE: f32 = 0.35;

/// Closing radius of the edge maps, in analysis pixels.
const EDGE_CLOSING: u8 = 2;

/// Closing radius of the color threshold masks, in analysis pixels. It bridges
/// thin dark lines, such as a cable across the page.
const MASK_CLOSING: u8 = 3;

/// Gaussian blur of a grayscale frame (see [`scanner_core::filter::gaussian_blur`]).
pub fn blur(image: &GrayImage, sigma: f32) -> Result<GrayImage, ScannerError> {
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
/// The frame is downscaled to luminance and two color difference planes
/// (blue and red minus luminance). Candidates come from these binary maps:
/// closed Canny edges of the luminance; closed Canny edges of the strongest
/// gradient over all planes; an Otsu threshold of the luminance, which
/// catches a bright page on a dark desk; and closed Otsu thresholds of each
/// color plane, in both polarities, which catch a white page on a pale but
/// colored desk. Each outer contour gives its convex hull simplified with
/// Douglas-Peucker and the largest quadrilateral inscribed in the hull.
///
/// Each convex quadrilateral that is large enough is scored by edge support
/// (mean and weakest side), the color contrast across its weakest side,
/// shape and size. A shape that a page cannot have (very sharp corners,
/// very unequal opposite sides) and each side on the frame border lower the
/// score. Corners are returned in the coordinates of `image`.
///
/// Candidates with a confidence below 0.35 are dropped; an empty result
/// means no document was found.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidGeometry`] if `analysis_size` is zero.
pub fn detect(
    image: &ImageView<'_>,
    options: &DetectionOptions,
) -> Result<Vec<DocumentCandidate>, ScannerError> {
    let frame = downscale_color(image, options.analysis_size)?;
    let luma = blur(&frame.luma, options.blur_sigma)?;
    let chroma = frame
        .chroma
        .as_ref()
        .map(|planes| -> Result<[GrayImage; 2], ScannerError> {
            let [blue, red] = planes;
            Ok([
                blur(blue, options.blur_sigma)?,
                blur(red, options.blur_sigma)?,
            ])
        })
        .transpose()?;

    let EdgeMaps {
        luma: luma_edges,
        all: all_edges,
    } = edge_maps(
        &luma,
        chroma.as_ref(),
        options.canny_low,
        options.canny_high,
        1.0 / CHROMA_CANNY_SCALE,
    );
    let mut maps = vec![close(&luma_edges, EDGE_CLOSING)];
    if chroma.is_some() {
        maps.push(close(&all_edges, EDGE_CLOSING));
    }
    maps.push(threshold(&luma, otsu_level(&luma), ThresholdType::Binary));
    for plane in chroma.iter().flatten() {
        let level = otsu_level(plane);
        for kind in [ThresholdType::Binary, ThresholdType::BinaryInverted] {
            maps.push(close(&threshold(plane, level, kind), MASK_CLOSING));
        }
    }

    let mut planes = vec![&luma];
    planes.extend(chroma.iter().flatten());
    let scorer = Scorer {
        planes,
        // Thick edges tolerate small offsets when scoring edge support.
        support: dilate(&all_edges, 2),
    };
    let (width, height) = (u32_to_f32(luma.width()), u32_to_f32(luma.height()));
    let frame_area = width * height;
    let diagonal = width.hypot(height);

    let mut found: Vec<DocumentCandidate> = Vec::new();
    for map in &maps {
        for quad in quadrilaterals(map, frame_area * options.min_area_ratio) {
            insert_unique(
                &mut found,
                scorer.score(quad, frame_area),
                diagonal * DUPLICATE_DISTANCE,
            );
        }
    }

    found.retain(|c| c.confidence >= MIN_CONFIDENCE);
    found.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    found.truncate(options.max_candidates);
    let scale = u32_to_f32(frame.factor);
    let (frame_w, frame_h) = (u32_to_f32(image.width()), u32_to_f32(image.height()));
    for c in &mut found {
        c.corners = clamp_to_frame(&c.corners.scaled(scale, scale), frame_w, frame_h);
    }
    Ok(found)
}

/// Measurements along one side of a candidate.
#[derive(Debug, Clone, Copy, Default)]
struct SideStats {
    /// Fraction of samples on an edge pixel.
    support: f32,
    /// Color distance between the strips inside and outside the side.
    contrast: f32,
    /// Whether most of the side lies on the frame border.
    on_border: bool,
}

/// Scores candidate quadrilaterals on the analysis frame.
struct Scorer<'a> {
    /// Blurred luminance, then the color difference planes if any.
    planes: Vec<&'a GrayImage>,
    /// Dilated edges of every plane.
    support: GrayImage,
}

impl Scorer<'_> {
    /// Builds the candidate for `quad` with its confidence.
    fn score(&self, quad: Quadrilateral, frame_area: f32) -> DocumentCandidate {
        let area_ratio = (quad.area() / frame_area).clamp(0.0, 1.0);
        let geometry_score = geometry_score(&quad);
        let c = quad.corners();
        let centre = Point::new(
            c.iter().map(|p| p.x).sum::<f32>() / 4.0,
            c.iter().map(|p| p.y).sum::<f32>() / 4.0,
        );
        let sides = [0_usize, 1, 2, 3].map(|i| {
            match (
                c.get(i),
                c.get(i.wrapping_add(1).checked_rem(4).unwrap_or(0)),
            ) {
                (Some(a), Some(b)) => self.side(*a, *b, centre),
                _ => SideStats::default(),
            }
        });
        let border_sides = sides.iter().filter(|s| s.on_border).count();
        let inner = || sides.iter().filter(|s| !s.on_border);
        let edge_mean = sides
            .iter()
            .map(|s| if s.on_border { 0.0 } else { s.support })
            .sum::<f32>()
            / 4.0;
        let edge_min = inner().map(|s| s.support).fold(1.0_f32, f32::min);
        let contrast = inner().map(|s| s.contrast).fold(f32::INFINITY, f32::min);
        let contrast_score = if contrast.is_finite() {
            (contrast / FULL_CONTRAST).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let area_score = (area_ratio / 0.5).min(1.0).sqrt();
        let weighted = [
            (EDGE_WEIGHT, edge_mean),
            (EDGE_MIN_WEIGHT, edge_min),
            (CONTRAST_WEIGHT, contrast_score),
            (GEOMETRY_WEIGHT, geometry_score),
            (AREA_WEIGHT, area_score),
        ]
        .iter()
        .fold(0.0_f32, |sum, (weight, term)| weight.mul_add(*term, sum));
        let penalty = (0..border_sides).fold(shape_factor(&quad), |p, _| p * BORDER_PENALTY);
        DocumentCandidate {
            corners: quad,
            confidence: (weighted * penalty).clamp(0.0, 1.0),
            area_ratio,
            geometry_score,
        }
    }

    /// Samples the side `start`-`end` of a quadrilateral centred on `centre`.
    fn side(&self, start: Point, end: Point, centre: Point) -> SideStats {
        const SAMPLES: u16 = 32;
        let length = start.distance(end);
        let Some(first) = self.planes.first() else {
            return SideStats::default();
        };
        let size = (u32_to_f32(first.width()), u32_to_f32(first.height()));
        if length < 1.0 {
            return SideStats::default();
        }
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let mut normal = (-dy / length, dx / length);
        let mid = Point::new(f32::midpoint(start.x, end.x), f32::midpoint(start.y, end.y));
        // Point the normal out of the quadrilateral.
        if (mid.x - centre.x).mul_add(normal.0, (mid.y - centre.y) * normal.1) < 0.0 {
            normal = (-normal.0, -normal.1);
        }
        let mut hits = 0_u16;
        let mut border = 0_u16;
        let mut strips = 0_u16;
        let mut inside = [0.0_f32; 3];
        let mut outside = [0.0_f32; 3];
        for step in 0..SAMPLES {
            let t = (f32::from(step) + 0.5) / f32::from(SAMPLES);
            let point = Point::new(dx.mul_add(t, start.x), dy.mul_add(t, start.y));
            if point
                .x
                .min(point.y)
                .min(size.0 - point.x)
                .min(size.1 - point.y)
                <= BORDER_PX
            {
                border = border.saturating_add(1);
            }
            if self
                .support
                .get_pixel_checked(f32_to_u32(point.x), f32_to_u32(point.y))
                .is_some_and(|px| px.0 != [0])
            {
                hits = hits.saturating_add(1);
            }
            let offset = |d: f32| {
                self.sample(
                    normal.0.mul_add(d, point.x),
                    normal.1.mul_add(d, point.y),
                    size,
                )
            };
            if let (Some(near), Some(far)) = (offset(-STRIP_OFFSET), offset(STRIP_OFFSET)) {
                strips = strips.saturating_add(1);
                for (sum, value) in inside.iter_mut().zip(near) {
                    *sum += value;
                }
                for (sum, value) in outside.iter_mut().zip(far) {
                    *sum += value;
                }
            }
        }
        // Too few strips inside the frame: the side runs along the border.
        let contrast = if strips >= SAMPLES / 4 {
            let count = f32::from(strips);
            inside
                .iter()
                .zip(outside)
                .map(|(near, far)| (near - far) / count)
                .map(|diff| diff * diff)
                .sum::<f32>()
                .sqrt()
        } else {
            0.0
        };
        SideStats {
            support: f32::from(hits) / f32::from(SAMPLES),
            contrast,
            on_border: border.saturating_mul(2) >= SAMPLES,
        }
    }

    /// Plane values at `(x, y)`, or `None` outside the frame.
    fn sample(&self, x: f32, y: f32, (width, height): (f32, f32)) -> Option<[f32; 3]> {
        if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
            return None;
        }
        let (px, py) = (f32_to_u32(x), f32_to_u32(y));
        let mut out = [0.0; 3];
        for (o, plane) in out.iter_mut().zip(&self.planes) {
            *o = f32::from(plane.get_pixel_checked(px, py)?.0[0]);
        }
        Some(out)
    }
}

/// `quad` with every corner moved into the `width` x `height` frame.
///
/// A side fit can cross the frame edge when the page runs off the photo;
/// rectification accepts only corners inside the frame.
pub fn clamp_to_frame(quad: &Quadrilateral, width: f32, height: f32) -> Quadrilateral {
    let clamp = |p: Point| Point::new(p.x.clamp(0.0, width), p.y.clamp(0.0, height));
    Quadrilateral {
        top_left: clamp(quad.top_left),
        top_right: clamp(quad.top_right),
        bottom_right: clamp(quad.bottom_right),
        bottom_left: clamp(quad.bottom_left),
    }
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
    let mut quads = Vec::new();
    for contour in find_contours::<i32>(map)
        .into_iter()
        .filter(|c| c.border_type == BorderType::Outer && c.points.len() >= 4)
    {
        let hull = convex_hull(contour.points.clone());
        if polygon_area(&hull) < min_area {
            continue;
        }
        let perimeter = arc_length(&hull, true);
        let simplified = DP_EPSILONS.iter().find_map(|eps| {
            let poly = approximate_polygon_dp(&hull, perimeter * eps, true);
            to_quad(&poly).filter(|q| q.is_convex() && q.area() >= min_area)
        });
        let largest = largest_quad(&approximate_polygon_dp(
            &hull,
            perimeter * HULL_EPSILON,
            true,
        ))
        .filter(|q| q.is_convex() && q.area() >= min_area);
        for rough in simplified.into_iter().chain(largest) {
            let refined = refine(&rough, &contour.points);
            quads.push(inset(
                if refined.is_convex() {
                    &refined
                } else {
                    &rough
                },
                EDGE_INSET,
            ));
        }
    }
    quads
}

/// Hull simplification before the largest inscribed quadrilateral search,
/// as a fraction of the hull perimeter.
const HULL_EPSILON: f64 = 0.005;

/// Most hull vertices searched for the largest inscribed quadrilateral.
const MAX_HULL_VERTICES: usize = 48;

/// Area of a polygon (shoelace formula).
fn polygon_area(poly: &[IPoint<i32>]) -> f32 {
    let twice: f64 = poly
        .iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| f64::from(a.x).mul_add(f64::from(b.y), -f64::from(b.x) * f64::from(a.y)))
        .sum();
    f64_to_f32(twice.abs() / 2.0)
}

/// The quadrilateral of largest area with its corners on vertices of the
/// convex polygon `hull`.
///
/// A page contour with a small bump, such as a shadow or a finger, has more
/// than four hull corners, and Douglas-Peucker may keep the bump and drop a
/// page corner. The largest inscribed quadrilateral keeps the page corners.
fn largest_quad(hull: &[IPoint<i32>]) -> Option<Quadrilateral> {
    let count = hull.len();
    if !(4..=MAX_HULL_VERTICES).contains(&count) {
        return None;
    }
    let vertex = |i: usize| hull.get(i.checked_rem(count).unwrap_or(0)).copied();
    // Twice the triangle area; exact in f64 for pixel coordinates.
    let triangle = |i: usize, j: usize, k: usize| -> f64 {
        match (vertex(i), vertex(j), vertex(k)) {
            (Some(p), Some(q), Some(r)) => {
                let (ux, uy) = (
                    f64::from(q.x) - f64::from(p.x),
                    f64::from(q.y) - f64::from(p.y),
                );
                let (vx, vy) = (
                    f64::from(r.x) - f64::from(p.x),
                    f64::from(r.y) - f64::from(p.y),
                );
                ux.mul_add(vy, -(vx * uy)).abs()
            }
            _ => 0.0,
        }
    };
    let widest = |range: std::ops::Range<usize>, from: usize, to: usize| {
        range
            .map(|k| (triangle(from, k, to), k))
            .max_by(|x, y| x.0.total_cmp(&y.0))
    };
    let mut best: Option<(f64, [usize; 4])> = None;
    for i in 0..count {
        for j in i.saturating_add(2)..count {
            // One corner on each side of the diagonal i-j.
            let left = widest(i.saturating_add(1)..j, i, j);
            let right = widest(j.saturating_add(1)..i.saturating_add(count), j, i);
            if let (Some((near, k)), Some((far, l))) = (left, right)
                && near > 0.0
                && far > 0.0
                && best.is_none_or(|(area, _)| near + far > area)
            {
                best = Some((near + far, [i, k, j, l]));
            }
        }
    }
    let (_, corners) = best?;
    let [Some(p0), Some(p1), Some(p2), Some(p3)] = corners.map(vertex) else {
        return None;
    };
    to_quad(&[p0, p1, p2, p3])
}

/// Ignore contour points this close to a corner, as a fraction of side length.
const CORNER_MARGIN: f32 = 0.1;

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

/// `1.0` for a shape that a photographed page can have, falling to `0.0`
/// for very sharp or flat corners and for very unequal opposite sides.
///
/// Douglas-Peucker on a contour that follows two sides of a page and a
/// stray edge gives such shapes; their sides lie on real edges, so edge
/// support alone does not reject them.
fn shape_factor(q: &Quadrilateral) -> f32 {
    let c = q.corners();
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
        if norm <= 0.0 {
            return 0.0;
        }
        worst_cos = worst_cos.max((ax.mul_add(bx, ay * by) / norm).abs());
    }
    let ratio = |a: f32, b: f32| a.min(b) / a.max(b).max(f32::EPSILON);
    let [tl, tr, br, bl] = c;
    let worst_ratio =
        ratio(tl.distance(tr), bl.distance(br)).min(ratio(tl.distance(bl), tr.distance(br)));
    let angle = ((MAX_CORNER_COS - worst_cos) / (MAX_CORNER_COS - FULL_CORNER_COS)).clamp(0.0, 1.0);
    let sides =
        ((worst_ratio - MIN_SIDE_RATIO) / (FULL_SIDE_RATIO - MIN_SIDE_RATIO)).clamp(0.0, 1.0);
    angle * sides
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

#[cfg(test)]
mod tests {
    #[test]
    fn corners_outside_the_frame_are_clamped() {
        let quad = Quadrilateral {
            top_left: Point::new(-35.2, 183.8),
            top_right: Point::new(428.3, -5.9),
            bottom_right: Point::new(433.0, 645.3),
            bottom_left: Point::new(10.0, 650.0),
        };
        let clamped = clamp_to_frame(&quad, 432.0, 648.0);
        assert_eq!(clamped.top_left, Point::new(0.0, 183.8));
        assert_eq!(clamped.top_right, Point::new(428.3, 0.0));
        assert_eq!(clamped.bottom_right, Point::new(432.0, 645.3));
        assert!(clamped.is_within(432.0, 648.0));
    }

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
    fn largest_inscribed_quad_skips_a_bump_on_the_outline() {
        // A page outline with a shadow bump on its right side.
        let hull: Vec<IPoint<i32>> = [(10, 10), (200, 12), (230, 120), (205, 300), (8, 290)]
            .iter()
            .map(|&(x, y)| IPoint::new(x, y))
            .collect();
        let quad = largest_quad(&hull).expect("a quadrilateral");
        assert_close(&quad, [(10, 10), (200, 12), (205, 300), (8, 290)], 0.0);
    }

    #[test]
    fn shape_factor_rejects_shapes_a_page_cannot_have() {
        let page = Quadrilateral::from_unordered(
            [(120.0, 60.0), (520.0, 90.0), (500.0, 420.0), (90.0, 400.0)]
                .map(|(x, y)| Point::new(x, y)),
        );
        // Two sides of a page and a stray edge: one corner is almost flat.
        let sliver = Quadrilateral::from_unordered(
            [(120.0, 60.0), (520.0, 90.0), (500.0, 420.0), (330.0, 250.0)]
                .map(|(x, y)| Point::new(x, y)),
        );
        assert!((shape_factor(&page) - 1.0).abs() < f32::EPSILON);
        assert!(shape_factor(&sliver) < 0.1, "{}", shape_factor(&sliver));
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
