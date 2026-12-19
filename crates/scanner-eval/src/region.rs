//! Document region metrics: intersection over union and corner error.

use scanner_core::num::u32_to_f32;
use scanner_core::{Point, Quadrilateral};
use scanner_engine::geometry::Homography;

/// A polygon vertex in `f64`, for exact enough area sums.
type Vertex = (f64, f64);

fn vertices(quad: &Quadrilateral) -> Vec<Vertex> {
    quad.corners()
        .iter()
        .map(|p| (f64::from(p.x), f64::from(p.y)))
        .collect()
}

/// Signed area of a polygon (shoelace formula); positive when the vertices
/// run clockwise on screen (y down).
fn signed_area(polygon: &[Vertex]) -> f64 {
    let twice: f64 = polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum();
    twice / 2.0
}

/// Which side of the directed edge `a -> b` the point `p` lies on; positive
/// on the inner side of a clockwise (y down) polygon.
fn side(a: Vertex, b: Vertex, p: Vertex) -> f64 {
    (b.0 - a.0).mul_add(p.1 - a.1, -((b.1 - a.1) * (p.0 - a.0)))
}

/// Point where the segment `p -> q` crosses the line through `a -> b`.
fn crossing(a: Vertex, b: Vertex, from: Vertex, to: Vertex) -> Vertex {
    let (side_from, side_to) = (side(a, b, from), side(a, b, to));
    let denominator = side_from - side_to;
    if denominator.abs() <= f64::EPSILON {
        return from;
    }
    let t = side_from / denominator;
    (
        t.mul_add(to.0 - from.0, from.0),
        t.mul_add(to.1 - from.1, from.1),
    )
}

/// Clips `subject` against the convex polygon `clip` (Sutherland-Hodgman).
fn clip_polygon(subject: &[Vertex], clip: &[Vertex]) -> Vec<Vertex> {
    // Work with clockwise (positive area) clip polygons only.
    let mut clip = clip.to_vec();
    if signed_area(&clip) < 0.0 {
        clip.reverse();
    }
    let mut output = subject.to_vec();
    for (&a, &b) in clip.iter().zip(clip.iter().cycle().skip(1)) {
        let input = std::mem::take(&mut output);
        let Some(&last) = input.last() else {
            break;
        };
        let mut previous = last;
        for &current in &input {
            let current_in = side(a, b, current) >= 0.0;
            let previous_in = side(a, b, previous) >= 0.0;
            if current_in {
                if !previous_in {
                    output.push(crossing(a, b, previous, current));
                }
                output.push(current);
            } else if previous_in {
                output.push(crossing(a, b, previous, current));
            }
            previous = current;
        }
    }
    output
}

/// Intersection over union of two polygons; `clip` must be convex.
fn polygon_iou(subject: &[Vertex], clip: &[Vertex]) -> f64 {
    let a = signed_area(subject).abs();
    let b = signed_area(clip).abs();
    let intersection = signed_area(&clip_polygon(subject, clip)).abs();
    let union = a + b - intersection;
    if union <= f64::EPSILON {
        0.0
    } else {
        (intersection / union).clamp(0.0, 1.0)
    }
}

/// Intersection over union of the found and the true document region, in
/// image pixels. `truth` must be convex; 1.0 means the same region.
#[must_use]
pub fn iou(found: &Quadrilateral, truth: &Quadrilateral) -> f64 {
    polygon_iou(&vertices(found), &vertices(truth))
}

/// Intersection over union measured in the document's own frame, the
/// SmartDoc 2015 challenge 1 measure (Jaccard index).
///
/// Both regions are mapped by the homography that takes `truth` onto a
/// `width` x `height` rectangle (the page size, for example 2100 x 2970
/// for A4 in tenths of a millimetre), so the score does not depend on how
/// large the page appears in the frame. `None` if `truth` is degenerate or
/// `found` crosses the horizon of that mapping.
#[must_use]
pub fn document_iou(
    found: &Quadrilateral,
    truth: &Quadrilateral,
    width: f32,
    height: f32,
) -> Option<f64> {
    let page = Quadrilateral::full_frame(width, height);
    let to_page = Homography::from_correspondences(&truth.corners(), &page.corners()).ok()?;
    let mapped: Vec<Vertex> = found
        .corners()
        .iter()
        .map(|&p| to_page.apply(p).map(|q| (f64::from(q.x), f64::from(q.y))))
        .collect::<Option<_>>()?;
    Some(polygon_iou(&mapped, &vertices(&page)))
}

/// `quad` with its corners shifted `steps` places clockwise.
const fn rotated(quad: &Quadrilateral, steps: usize) -> Quadrilateral {
    let mut corners = quad.corners();
    corners.rotate_left(steps % 4);
    let [top_left, top_right, bottom_right, bottom_left] = corners;
    Quadrilateral {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

/// `found` with its corners renamed to match `truth` as closely as possible.
///
/// Detection names corners by their position in the frame; a ground truth
/// names them by their position on the page. For a page that lies rotated
/// in the frame, the names differ by a cyclic shift.
#[must_use]
pub fn aligned(found: &Quadrilateral, truth: &Quadrilateral) -> Quadrilateral {
    (0..4)
        .map(|steps| rotated(found, steps))
        .min_by(|a, b| {
            a.max_corner_distance(truth)
                .total_cmp(&b.max_corner_distance(truth))
        })
        .unwrap_or(*found)
}

/// Largest distance between matching corners, after [`aligned`], divided by
/// the diagonal of the `width` x `height` frame.
#[must_use]
pub fn corner_error(found: &Quadrilateral, truth: &Quadrilateral, width: u32, height: u32) -> f64 {
    let diagonal = u32_to_f32(width).hypot(u32_to_f32(height));
    f64::from(aligned(found, truth).max_corner_distance(truth)) / f64::from(diagonal)
}

/// A quadrilateral from four `[x, y]` pairs in page order: top-left,
/// top-right, bottom-right, bottom-left.
#[must_use]
pub fn quad_from_pairs(pairs: [[f32; 2]; 4]) -> Quadrilateral {
    let [tl, tr, br, bl] = pairs;
    let point = |[x, y]: [f32; 2]| Point::new(x, y);
    Quadrilateral {
        top_left: point(tl),
        top_right: point(tr),
        bottom_right: point(br),
        bottom_left: point(bl),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Quadrilateral {
        quad_from_pairs([[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
    }

    #[test]
    fn identical_regions_have_iou_one() {
        let a = rect(10.0, 20.0, 100.0, 50.0);
        assert!((iou(&a, &a) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn half_overlap_has_iou_one_third() {
        // Two 100 x 100 squares overlapping by 50 x 100: 5000 / 15000.
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(50.0, 0.0, 100.0, 100.0);
        assert!((iou(&a, &b) - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn disjoint_regions_have_iou_zero() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(20.0, 0.0, 10.0, 10.0);
        assert!(iou(&a, &b).abs() < 1e-12);
    }

    #[test]
    fn counter_clockwise_input_gives_the_same_iou() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(50.0, 0.0, 100.0, 100.0);
        let reversed = Quadrilateral {
            top_left: b.top_left,
            top_right: b.bottom_left,
            bottom_right: b.bottom_right,
            bottom_left: b.top_right,
        };
        assert!((iou(&a, &reversed) - iou(&a, &b)).abs() < 1e-9);
    }

    #[test]
    fn document_iou_ignores_the_page_scale_in_the_frame() {
        // A found region one tenth too wide scores the same for a small
        // and a large page.
        let small = rect(100.0, 100.0, 200.0, 280.0);
        let small_found = rect(100.0, 100.0, 220.0, 280.0);
        let large = rect(10.0, 10.0, 1000.0, 1400.0);
        let large_found = rect(10.0, 10.0, 1100.0, 1400.0);
        let a = document_iou(&small_found, &small, 2100.0, 2970.0).unwrap();
        let b = document_iou(&large_found, &large, 2100.0, 2970.0).unwrap();
        assert!((a - 1.0 / 1.1).abs() < 1e-4, "{a}");
        assert!((a - b).abs() < 1e-4);
    }

    #[test]
    fn corner_error_matches_rotated_names() {
        let truth = rect(0.0, 0.0, 300.0, 400.0);
        // The same corners named one place further clockwise.
        let found = rotated(&truth, 1);
        assert!(corner_error(&found, &truth, 300, 400).abs() < 1e-9);
        assert_eq!(aligned(&found, &truth), truth);
    }

    #[test]
    fn corner_error_is_relative_to_the_frame_diagonal() {
        let truth = rect(0.0, 0.0, 300.0, 400.0);
        let mut found = truth;
        found.top_left.x += 5.0;
        assert!((corner_error(&found, &truth, 300, 400) - 0.01).abs() < 1e-6);
    }
}
