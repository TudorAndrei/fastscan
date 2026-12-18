//! Text line detection with the PP-OCRv5 DBNet model.
//!
//! The model returns a text probability map. Post-processing follows
//! PaddleOCR's `DBPostProcess`: threshold the map, trace the outer contours,
//! fit a minimum-area rectangle to each, drop low-scoring boxes, and grow
//! ("unclip") each box, because the model predicts a shrunk text kernel.

use rten::Model;
use rten_imageproc::{RetrievalMode, find_contours, min_area_rect};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use scanner_core::ScannerError;
use scanner_core::num::{f32_to_u32, i32_to_f32, u32_to_f32, u32_to_usize, usize_to_f32};

use crate::image::{Normalize, Region, Rgb, Target, resample};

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

/// Finds text lines. Returns axis-aligned regions in source pixels, unordered.
///
/// # Errors
///
/// Returns [`ScannerError::OcrFailed`] if inference fails or the output has an
/// unexpected shape.
pub fn detect(
    model: &Model,
    src: &Rgb<'_>,
    params: &DetectionParams,
) -> Result<Vec<Region>, ScannerError> {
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
        src.full(),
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
        let points: Vec<_> = polygon.iter().map(|p| p.to_f32()).collect();
        let Some(rect) = min_area_rect(&points) else {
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
        let corners = grown.corners();
        let xs = corners.iter().map(|c| c.x);
        let ys = corners.iter().map(|c| c.y);
        let left = (xs.clone().fold(f32::INFINITY, f32::min) * scale_x).max(0.0);
        let right = (xs.fold(f32::NEG_INFINITY, f32::max) * scale_x).min(u32_to_f32(src.width()));
        let top = (ys.clone().fold(f32::INFINITY, f32::min) * scale_y).max(0.0);
        let bottom = (ys.fold(f32::NEG_INFINITY, f32::max) * scale_y).min(u32_to_f32(src.height()));
        if right - left >= 1.0 && bottom - top >= 1.0 {
            regions.push(Region {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            });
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
    fn mean_covers_only_the_rectangle() {
        let map = [0.0, 1.0, 1.0, 0.0, 1.0, 1.0];
        assert!((mean_in(&map, 3, 1, 0, 3, 2) - 1.0).abs() < f32::EPSILON);
        assert!((mean_in(&map, 3, 0, 0, 3, 2) - 4.0 / 6.0).abs() < 1e-6);
        assert!(mean_in(&map, 3, 0, 0, 0, 0).abs() < f32::EPSILON);
    }
}
