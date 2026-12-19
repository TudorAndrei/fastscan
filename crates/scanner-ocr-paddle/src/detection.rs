//! Text line detection with the PP-OCRv5 DBNet model.
//!
//! The model returns a text probability map. Post-processing follows
//! PaddleOCR's `DBPostProcess`: threshold the map, trace the outer contours,
//! fit a minimum-area rectangle to each, drop low-scoring boxes, and grow
//! ("unclip") each box, because the model predicts a shrunk text kernel.

use rten::Model;
use rten_imageproc::{Point, PointF, RetrievalMode, RotatedRect, Vec2, find_contours};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use scanner_core::ScannerError;
use scanner_core::num::{f32_to_u32, i32_to_f32, u32_to_f32, u32_to_usize, usize_to_f32};

use crate::image::{Frame, Normalize, Rgb, Target, resample};

/// ImageNet statistics in BGR order, from the model's `inference.yml`.
const NORMALIZE: Normalize = Normalize {
    mean: [0.485, 0.456, 0.406],
    std: [0.229, 0.224, 0.225],
};

/// The network downsamples by 32, so input sides must be multiples of 32.
const SIDE_MULTIPLE: u32 = 32;

/// Detection settings; the defaults are PaddleOCR's for PP-OCRv5.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionParams {
    /// Longest input side; larger pages are downscaled to it.
    pub max_side: u32,
    /// Probability above which a pixel is text.
    pub threshold: f32,
    /// Minimum mean probability of a kept box.
    pub box_threshold: f32,
    /// Box growth factor (`unclip_ratio`).
    pub unclip_ratio: f32,
    /// Minimum box side in model pixels.
    pub min_size: f32,
    /// Maximum number of boxes.
    pub max_candidates: usize,
}

impl Default for DetectionParams {
    fn default() -> Self {
        Self {
            max_side: 1536,
            threshold: 0.3,
            box_threshold: 0.6,
            unclip_ratio: 1.5,
            min_size: 3.0,
            max_candidates: 1000,
        }
    }
}

/// Rounds `side * ratio` to a multiple of 32, at least 32.
fn model_side(side: u32, ratio: f32) -> u32 {
    let steps = f32_to_u32(u32_to_f32(side) * ratio / u32_to_f32(SIDE_MULTIPLE));
    steps.max(1).saturating_mul(SIDE_MULTIPLE)
}

/// Mean probability of `map` inside the pixel rectangle `[x0, x1) × [y0, y1)`.
fn mean_in(map: &[f32], width: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> f32 {
    let mut sum = 0.0;
    let mut count = 0_usize;
    for y in y0..y1 {
        let row = y.saturating_mul(width);
        if let Some(values) = map.get(row.saturating_add(x0)..row.saturating_add(x1)) {
            sum += values.iter().sum::<f32>();
            count = count.saturating_add(values.len());
        }
    }
    if count == 0 {
        0.0
    } else {
        sum / usize_to_f32(count)
    }
}

/// Convex hull of `points` (Andrew's monotone chain), counter-clockwise in
/// image coordinates, without collinear points.
///
/// The hull is computed in `f64` on the integer contour points, so the turn
/// tests are exact. (`rten_imageproc::min_area_rect` sorts by a rounded
/// angle; on long contours with many collinear points it can drop most of the
/// hull and return a rectangle a few pixels high for a whole text line.)
fn convex_hull(points: &[Point]) -> Vec<(f64, f64)> {
    let mut sorted: Vec<(f64, f64)> = points
        .iter()
        .map(|p| (f64::from(p.x), f64::from(p.y)))
        .collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0).mul_add(b.1 - o.1, -((a.1 - o.1) * (b.0 - o.0)))
    };
    let mut hull: Vec<(f64, f64)> = Vec::with_capacity(sorted.len().saturating_mul(2));
    let chain = |hull: &mut Vec<(f64, f64)>, point: (f64, f64), floor: usize| {
        while hull.len() > floor {
            let (Some(&b), Some(&a)) = (hull.last(), hull.iter().rev().nth(1)) else {
                break;
            };
            if cross(a, b, point) <= 0.0 {
                hull.pop();
            } else {
                break;
            }
        }
        hull.push(point);
    };
    for &point in &sorted {
        chain(&mut hull, point, 1);
    }
    let lower = hull.len();
    for &point in sorted.iter().rev().skip(1) {
        chain(&mut hull, point, lower);
    }
    // The last point repeats the first.
    hull.pop();
    hull
}

/// The rotated rectangle of smallest area around `points`. One side of it
/// lies on an edge of the convex hull, so every hull edge is tried.
fn min_area_rect(points: &[Point]) -> Option<RotatedRect> {
    let hull = convex_hull(points);
    let to_f32 = |v: f64| scanner_core::num::f64_to_f32(v);
    let first = *hull.first()?;
    let mut best: Option<(f64, RotatedRect)> = None;
    let edges = hull.iter().zip(hull.iter().cycle().skip(1));
    for (&a, &b) in edges.take(hull.len().max(1)) {
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        // A single point or two equal points: a rectangle of no size.
        let (ux, uy) = if length > 0.0 {
            ((b.0 - a.0) / length, (b.1 - a.1) / length)
        } else {
            (1.0, 0.0)
        };
        let (vx, vy) = (-uy, ux);
        let (mut min_u, mut max_u, mut min_v, mut max_v) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in &hull {
            let (dx, dy) = (x - first.0, y - first.1);
            let u = dx.mul_add(ux, dy * uy);
            let v = dx.mul_add(vx, dy * vy);
            min_u = min_u.min(u);
            max_u = max_u.max(u);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        let area = (max_u - min_u) * (max_v - min_v);
        if best.as_ref().is_none_or(|(smallest, _)| area < *smallest) {
            let along = f64::midpoint(min_u, max_u);
            let across = f64::midpoint(min_v, max_v);
            let cx = along.mul_add(ux, across.mul_add(vx, first.0));
            let cy = along.mul_add(uy, across.mul_add(vy, first.1));
            let rect = RotatedRect::new(
                PointF::from_yx(to_f32(cy), to_f32(cx)),
                Vec2::from_yx(to_f32(vy), to_f32(vx)),
                to_f32(max_u - min_u),
                to_f32(max_v - min_v),
            );
            best = Some((area, rect));
        }
    }
    best.map(|(_, rect)| rect)
}

/// The frame of a rectangle given by its corners in order around it.
///
/// The edge closer to horizontal is the text direction, read left to
/// right, so a line is never turned on its side: the input is a page with
/// horizontal text. Returns `None` for a rectangle smaller than a pixel.
fn upright_frame(corners: [[f32; 2]; 4]) -> Option<Frame> {
    let [a, b, c, _] = corners;
    let first = [b[0] - a[0], b[1] - a[1]];
    let second = [c[0] - b[0], c[1] - b[1]];
    let (along, down) = if first[0].abs() >= first[1].abs() {
        (first, second)
    } else {
        (second, first)
    };
    let flip = |v: [f32; 2], negative: bool| if negative { [-v[0], -v[1]] } else { v };
    let along = flip(along, along[0] < 0.0);
    let down = flip(down, down[1] < 0.0);
    let center = [
        corners.iter().map(|p| p[0]).sum::<f32>() / 4.0,
        corners.iter().map(|p| p[1]).sum::<f32>() / 4.0,
    ];
    let frame = Frame {
        origin: [
            (along[0] + down[0]).mul_add(-0.5, center[0]),
            (along[1] + down[1]).mul_add(-0.5, center[1]),
        ],
        along,
        down,
    };
    (frame.width() >= 1.0 && frame.height() >= 1.0).then_some(frame)
}

/// Finds text lines. Returns their frames in source pixels, unordered.
///
/// # Errors
///
/// Returns [`ScannerError::OcrFailed`] if inference fails or the output has an
/// unexpected shape.
pub fn detect(
    model: &Model,
    src: &Rgb<'_>,
    params: &DetectionParams,
) -> Result<Vec<Frame>, ScannerError> {
    let longest = src.width().max(src.height());
    let ratio = if longest > params.max_side {
        u32_to_f32(params.max_side) / u32_to_f32(longest)
    } else {
        1.0
    };
    let width = model_side(src.width(), ratio);
    let height = model_side(src.height(), ratio);
    let (w, h) = (u32_to_usize(width), u32_to_usize(height));

    let mut input = vec![0.0_f32; w.saturating_mul(h).saturating_mul(3)];
    resample(
        src,
        &src.full(),
        w,
        &mut Target {
            planes: &mut input,
            height: h,
            stride: w,
        },
        &NORMALIZE,
    );
    let input = NdTensor::from_data([1, 3, h, w], input);
    let output = model
        .run_one(input.view().into(), None)
        .map_err(|_| ScannerError::OcrFailed)?;
    let map: NdTensor<f32, 4> = output.try_into().map_err(|_| ScannerError::OcrFailed)?;
    if map.shape() != [1, 1, h, w] {
        return Err(ScannerError::OcrFailed);
    }
    let map = map.into_data();

    let mask = NdTensor::from_data(
        [h, w],
        map.iter()
            .map(|&p| p > params.threshold)
            .collect::<Vec<_>>(),
    );
    let contours = find_contours(mask.view(), RetrievalMode::External);

    let scale_x = u32_to_f32(src.width()) / usize_to_f32(w);
    let scale_y = u32_to_f32(src.height()) / usize_to_f32(h);
    let mut regions = Vec::new();
    for polygon in contours.iter().take(params.max_candidates) {
        let Some(rect) = min_area_rect(polygon) else {
            continue;
        };
        if rect.width().min(rect.height()) < params.min_size {
            continue;
        }
        let to_index = |v: i32| u32_to_usize(f32_to_u32(i32_to_f32(v).max(0.0)));
        let xs = polygon.iter().map(|p| to_index(p.x));
        let ys = polygon.iter().map(|p| to_index(p.y));
        let score = mean_in(
            &map,
            w,
            xs.clone().min().unwrap_or(0),
            ys.clone().min().unwrap_or(0),
            xs.max().unwrap_or(0).saturating_add(1).min(w),
            ys.max().unwrap_or(0).saturating_add(1).min(h),
        );
        if score < params.box_threshold {
            continue;
        }
        // Offset distance of PaddleOCR's polygon unclip: area * ratio / perimeter.
        let (rw, rh) = (rect.width(), rect.height());
        let distance = rw * rh * params.unclip_ratio / (2.0 * (rw + rh));
        let grown = rect.expanded(2.0 * distance, 2.0 * distance);
        if grown.width().min(grown.height()) < params.min_size + 2.0 {
            continue;
        }
        let to_source = |p: PointF| [p.x * scale_x, p.y * scale_y];
        if let Some(frame) = upright_frame(grown.corners().map(to_source)) {
            regions.push(frame);
        }
    }
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_sides_are_multiples_of_32() {
        assert_eq!(model_side(1000, 1.0), 992);
        assert_eq!(model_side(10, 1.0), 32);
        assert_eq!(model_side(3000, 0.512), 1536);
    }

    #[test]
    fn min_area_rect_keeps_the_height_of_a_line_with_collinear_points() {
        // Part of a text line contour from the CORD receipt test-008. Three
        // points are collinear; `rten_imageproc::min_area_rect` returns a
        // rectangle 0.006 pixels high for them, and the line is lost.
        let points: Vec<Point> = [(61, 620), (76, 630), (254, 629), (432, 628), (433, 628)]
            .iter()
            .map(|&(x, y)| Point::from_yx(y, x))
            .collect();
        let rect = min_area_rect(&points).unwrap();
        let short = rect.width().min(rect.height());
        let long = rect.width().max(rect.height());
        assert!(short > 9.0 && short < 11.0, "{short}");
        assert!(long > 371.0 && long < 374.0, "{long}");
    }

    #[test]
    fn min_area_rect_follows_a_tilted_line() {
        // A 2:1 slope; the axis-aligned box would be 200 × 110.
        let corners = [(0, 10), (200, 110), (196, 118), (-4, 18)];
        let points: Vec<Point> = corners.iter().map(|&(x, y)| Point::from_yx(y, x)).collect();
        let rect = min_area_rect(&points).unwrap();
        let (long, short) = (
            rect.width().max(rect.height()),
            rect.width().min(rect.height()),
        );
        // 200 × 100 along the line, 4 × 8 across it.
        assert!((long - 223.6).abs() < 0.1, "{long}");
        assert!((short - 8.94).abs() < 0.1, "{short}");
    }

    #[test]
    fn mean_covers_only_the_rectangle() {
        let map = [0.0, 1.0, 1.0, 0.0, 1.0, 1.0];
        assert!((mean_in(&map, 3, 1, 0, 3, 2) - 1.0).abs() < f32::EPSILON);
        assert!((mean_in(&map, 3, 0, 0, 3, 2) - 4.0 / 6.0).abs() < 1e-6);
        assert!(mean_in(&map, 3, 0, 0, 0, 0).abs() < f32::EPSILON);
    }
}
