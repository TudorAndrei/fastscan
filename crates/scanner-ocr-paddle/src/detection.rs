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
use scanner_core::num::{f32_to_u8, f32_to_u32, u32_to_f32, u32_to_usize, usize_to_f32};

use crate::image::{Frame, Normalize, Rgb, Target, resample};

/// ImageNet statistics in BGR order, from the model's `inference.yml`.
const NORMALIZE: Normalize = Normalize {
    mean: [0.485, 0.456, 0.406],
    std: [0.229, 0.224, 0.225],
};

/// Share of the darkest and of the brightest pixels that become black and
/// white when the detection input is stretched ([`stretch_levels`]).
const LEVELS_CLIP: f32 = 0.05;
/// Highest luma that the stretch maps to black. On a clean page with black
/// ink the darkest pixels are the grey edges of the strokes; mapping them to
/// black would make the strokes thicker and join small characters.
const MAX_BLACK_POINT: f32 = 0.4;
/// Smallest luma range (in `0.0..=1.0`) that is stretched; a flatter image
/// is left as it is, so that noise on a blank page is not amplified.
const MIN_LEVELS_RANGE: f32 = 0.1;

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

/// Mean probability of `map` (`width` × `height`) over the pixels whose
/// centres lie in `rect`, as PaddleOCR's `box_score_fast` fills the box.
///
/// A bounding box of a tilted line would also count the empty corners
/// around it and give a good line a low score.
fn mean_in(map: &[f32], width: usize, height: usize, rect: &RotatedRect) -> f32 {
    let corners = rect.corners();
    let low = |pick: fn(&PointF) -> f32| corners.iter().map(pick).fold(f32::INFINITY, f32::min);
    let high =
        |pick: fn(&PointF) -> f32| corners.iter().map(pick).fold(f32::NEG_INFINITY, f32::max);
    let index = |v: f32, limit: usize| u32_to_usize(f32_to_u32(v.max(0.0))).min(limit);
    let (x0, x1) = (
        index(low(|p| p.x).floor(), width),
        index(high(|p| p.x).ceil() + 1.0, width),
    );
    let (y0, y1) = (
        index(low(|p| p.y).floor(), height),
        index(high(|p| p.y).ceil() + 1.0, height),
    );
    let center = rect.center();
    let up = rect.up_axis();
    // Half a pixel more on each side: the rectangle runs through the centres
    // of the outermost contour pixels.
    let half_width = rect.width().mul_add(0.5, 0.5);
    let half_height = rect.height().mul_add(0.5, 0.5);
    let mut sum = 0.0;
    let mut count = 0_usize;
    for y in y0..y1 {
        let dy = usize_to_f32(y) - center.y;
        let row = y.saturating_mul(width);
        let Some(values) = map.get(row.saturating_add(x0)..row.saturating_add(x1)) else {
            continue;
        };
        for (x, &value) in (x0..x1).zip(values) {
            let dx = usize_to_f32(x) - center.x;
            let across = dx.mul_add(up.x, dy * up.y);
            let along = dx.mul_add(up.y, -(dy * up.x));
            if across.abs() <= half_height && along.abs() <= half_width {
                sum += value;
                count = count.saturating_add(1);
            }
        }
    }
    if count == 0 {
        0.0
    } else {
        sum / usize_to_f32(count)
    }
}

/// The luma (`bin / 255`) of the first histogram bin at which the running
/// count passes `clip`; `bins` start from the dark or from the bright end.
fn level<'a>(bins: impl Iterator<Item = (usize, &'a usize)>, clip: f32) -> f32 {
    let mut seen = 0_usize;
    for (bin, &count) in bins {
        seen = seen.saturating_add(count);
        if usize_to_f32(seen) > clip {
            return usize_to_f32(bin) / 255.0;
        }
    }
    0.0
}

/// Stretches the levels of the normalised detection input: the luma at
/// [`LEVELS_CLIP`] of the pixels (at most [`MAX_BLACK_POINT`]) becomes black
/// and the luma at `1 - LEVELS_CLIP` becomes white.
///
/// Receipt photos are often pale (faded thermal print, glare, a dim
/// photo). The detection model then misses faint text; the stretched input
/// gives it the contrast of a clean scan. A page that already uses the full
/// range is almost unchanged. Recognition keeps the original pixels.
fn stretch_levels(planes: &mut [f32], plane: usize) {
    let (blue, rest) = planes.split_at_mut(plane.min(planes.len()));
    let (green, red) = rest.split_at_mut(plane.min(rest.len()));
    let pixel = |c: usize, v: f32| {
        let mean = NORMALIZE.mean.get(c).copied().unwrap_or(0.0);
        let std = NORMALIZE.std.get(c).copied().unwrap_or(1.0);
        v.mul_add(std, mean)
    };
    let luma = |b: f32, g: f32, r: f32| (pixel(0, b) + pixel(1, g) + pixel(2, r)) / 3.0;

    let mut histogram = [0_usize; 256];
    let mut total = 0_usize;
    for ((&b, &g), &r) in blue.iter().zip(green.iter()).zip(red.iter()) {
        if let Some(bin) = histogram.get_mut(usize::from(f32_to_u8(luma(b, g, r) * 255.0))) {
            *bin = bin.saturating_add(1);
            total = total.saturating_add(1);
        }
    }
    let clip = usize_to_f32(total) * LEVELS_CLIP;
    let low = level(histogram.iter().enumerate(), clip);
    let high = level(histogram.iter().enumerate().rev(), clip);
    if high - low < MIN_LEVELS_RANGE {
        return;
    }
    let low = low.min(MAX_BLACK_POINT);
    for (c, values) in [blue, green, red].into_iter().enumerate() {
        let mean = NORMALIZE.mean.get(c).copied().unwrap_or(0.0);
        let std = NORMALIZE.std.get(c).copied().unwrap_or(1.0);
        for value in values {
            let stretched = ((pixel(c, *value) - low) / (high - low)).clamp(0.0, 1.0);
            *value = (stretched - mean) / std;
        }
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
    stretch_levels(&mut input, w.saturating_mul(h));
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
        let score = mean_in(&map, w, h, &rect);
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

    /// Normalised planes of a gray image with the given luma values.
    fn gray_planes(values: &[f32]) -> Vec<f32> {
        (0..3)
            .flat_map(|c| {
                values
                    .iter()
                    .map(move |&v| (v - NORMALIZE.mean[c]) / NORMALIZE.std[c])
            })
            .collect()
    }

    fn stretched_luma(values: &[f32]) -> Vec<f32> {
        let mut planes = gray_planes(values);
        stretch_levels(&mut planes, values.len());
        planes
            .iter()
            .take(values.len())
            .map(|v| v.mul_add(NORMALIZE.std[0], NORMALIZE.mean[0]))
            .collect()
    }

    #[test]
    fn levels_give_faint_text_on_pale_paper_more_contrast() {
        // Faint text (0.80) on pale paper (0.95), with a little noise.
        let mut values = vec![0.95; 80];
        values.extend([0.8; 20]);
        values[0] = 0.97;
        values[99] = 0.78;
        let luma = stretched_luma(&values);
        assert!(luma[1] > 0.99, "paper {}", luma[1]);
        // The black point is capped at 0.4: (0.8 - 0.4) / (0.95 - 0.4).
        assert!((luma[98] - 0.727).abs() < 0.01, "text {}", luma[98]);
    }

    #[test]
    fn levels_keep_the_grey_stroke_edges_of_black_ink() {
        // Black ink (2 %), grey stroke edges (0.6, 6 %), white paper.
        let mut values = vec![1.0; 92];
        values.extend([0.6; 6]);
        values.extend([0.0; 2]);
        let luma = stretched_luma(&values);
        // The 5 % level is 0.6; only 0.4 becomes black.
        assert!((luma[92] - 1.0 / 3.0).abs() < 0.01, "edge {}", luma[92]);
        assert!(luma[99] < 0.01);
    }

    #[test]
    fn levels_leave_a_flat_image_alone() {
        let values = vec![0.5; 100];
        let mut planes = gray_planes(&values);
        let before = planes.clone();
        stretch_levels(&mut planes, values.len());
        assert_eq!(planes, before);
    }

    #[test]
    fn score_counts_only_the_pixels_in_a_tilted_rectangle() {
        // A 1:1 diagonal band of ones in a 20 × 20 map of zeros.
        let size: usize = 20;
        let map: Vec<f32> = (0..size * size)
            .map(|i| {
                let (x, y) = (i % size, i / size);
                if x.abs_diff(y) <= 1 { 1.0 } else { 0.0 }
            })
            .collect();
        let band: Vec<Point> = (2..18)
            .flat_map(|t| [Point::from_yx(t, t + 1), Point::from_yx(t + 1, t)])
            .collect();
        let rect = min_area_rect(&band).unwrap();
        assert!(mean_in(&map, size, size, &rect) > 0.9);
        // The axis-aligned box of the same band is mostly zeros.
        let upright = RotatedRect::new(
            PointF::from_yx(10.0, 10.0),
            Vec2::from_yx(1.0, 0.0),
            17.0,
            17.0,
        );
        assert!(mean_in(&map, size, size, &upright) < 0.3);
    }
}
