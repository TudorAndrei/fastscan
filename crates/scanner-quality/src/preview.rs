//! Cheap preview analysis for automatic capture.
//!
//! Each preview frame is reduced once to a small gray thumbnail. The thumbnail
//! gives three signals:
//!
//! - the fraction of pixels that changed since the previous frame (motion),
//! - a coarse signature that tells if the view still shows the last captured page,
//! - eleven brightness and edge features for the embedded page classifier.
//!
//! The classifier weights come from `models/vision/train_capture.py`, which trains
//! on synthetic images only. The feature code here must match that script.

use scanner_core::num::{f64_to_f32, u32_to_usize, usize_to_f32, usize_to_f64};
use scanner_core::{ImageView, PixelFormat, ScannerError};
use scanner_vision::downscale_gray;

use crate::page_model::{B1, B2, FEATURES, HIDDEN, MEAN, SCALE, W1, W2};

/// Smallest sum of horizontal and vertical steps that counts as an edge.
const EDGE_LEVEL: u16 = 48;
/// Gray levels below the white level that still count as paper.
const PLATEAU: u16 = 32;
/// Gray levels below the white level from which a pixel counts as dark.
const DARK: u16 = 64;
/// Cells per side of the grid that measures where edges are.
const GRID: usize = 4;
/// Longest side of the signature that compares a view with the last capture.
const SIGNATURE_SIZE: u32 = 16;

/// Limits for [`AutoCapture::observe_preview`](crate::AutoCapture::observe_preview).
///
/// The motion values come from a replay of public page-turn videos at a
/// similar resolution. At most 3% of pixels may change. Above 1%, localized
/// motion can indicate a page that is still settling after a turn.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct PreviewThresholds {
    /// Longest side of the analysis thumbnail, in pixels. The classifier was trained at 128.
    pub analysis_size: u32,
    /// Smallest classifier score, in `0.0..=1.0`, that accepts the full frame as a page.
    pub min_page_score: f32,
    /// Also check for small dark strokes at preview resolution when the thumbnail is inconclusive.
    pub check_fine_print: bool,
    /// Smallest change of a thumbnail pixel, in gray levels, that counts as motion.
    pub motion_level: u8,
    /// Largest fraction of changed pixels for a still frame.
    pub still_ratio: f32,
    /// Smallest fraction of changed pixels or signature cells that shows a new page.
    pub change_ratio: f32,
}

impl PreviewThresholds {
    /// The default limits.
    pub const DEFAULT: Self = Self {
        analysis_size: 128,
        min_page_score: 0.8,
        check_fine_print: true,
        motion_level: 16,
        still_ratio: 0.03,
        change_ratio: 0.15,
    };
}

impl Default for PreviewThresholds {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The part of the frame that a capture should keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum CaptureRegion {
    /// The detected outline of the candidate.
    Outline,
    /// The whole frame, because the page fills it or its outline is not visible.
    FullFrame,
}

/// Measurements from the last call to
/// [`AutoCapture::observe_preview`](crate::AutoCapture::observe_preview).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct PreviewReport {
    /// Region to keep, or `None` when no usable page is in view.
    pub region: Option<CaptureRegion>,
    /// Classifier score for a readable page in the full frame, in `0.0..=1.0`.
    pub page_score: f32,
    /// Fraction of thumbnail pixels changed since the previous frame, if known.
    pub motion: Option<f32>,
    /// `true` after a capture until the view changes to a new page.
    pub awaiting_new_page: bool,
}

impl PreviewReport {
    pub(crate) const EMPTY: Self = Self {
        region: None,
        page_score: 0.0,
        motion: None,
        awaiting_new_page: false,
    };
}

/// A small gray copy of a preview frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Thumbnail {
    /// Shrinks `image` to gray with its longest side at most `max_side`.
    pub fn from_image(image: &ImageView<'_>, max_side: u32) -> Result<Self, ScannerError> {
        let frame = downscale_gray(image, max_side)?;
        Ok(Self {
            width: u32_to_usize(frame.image.width()),
            height: u32_to_usize(frame.image.height()),
            pixels: frame.image.into_raw(),
        })
    }

    /// Returns a coarse copy that ignores small shifts of the camera.
    pub fn signature(&self) -> Option<Self> {
        let width = u32::try_from(self.width).ok()?;
        let height = u32::try_from(self.height).ok()?;
        let view = ImageView::try_new(width, height, PixelFormat::Gray8, &self.pixels).ok()?;
        Self::from_image(&view, SIGNATURE_SIZE).ok()
    }

    /// Fraction of pixels that differ by at least `level`, or `None` if the sizes differ.
    pub fn changed_ratio(&self, other: &Self, level: u8) -> Option<f32> {
        if !self.same_size(other) {
            return None;
        }
        let changed = self
            .pixels
            .iter()
            .zip(&other.pixels)
            .filter(|&(&a, &b)| a.abs_diff(b) >= level)
            .count();
        Some(ratio(changed, self.pixels.len()))
    }

    /// Small movements of the camera tend to affect the whole page. A turning
    /// corner can change just as many pixels, concentrated in one part of it.
    /// Call only for equal-size thumbnails with motion in the ambiguous range.
    pub fn distributed_motion(&self, other: &Self, level: u8) -> bool {
        let mut tiles = [0_usize; 16];
        let mut total = 0_usize;
        let width = self.width.max(1);
        let rows = self.pixels.chunks(width).zip(other.pixels.chunks(width));
        for (y, (left, right)) in rows.enumerate() {
            let row = y.saturating_mul(4).checked_div(self.height).unwrap_or(0);
            for (x, (&a, &b)) in left.iter().zip(right).enumerate() {
                if a.abs_diff(b) >= level {
                    let col = x.saturating_mul(4).checked_div(width).unwrap_or(0);
                    if let Some(tile) = tiles.get_mut(row.saturating_mul(4).saturating_add(col)) {
                        *tile = tile.saturating_add(1);
                        total = total.saturating_add(1);
                    }
                }
            }
        }
        tiles.iter().all(|&count| count <= total / 4)
    }

    /// As [`Self::changed_ratio`], after removing the mean brightness change.
    ///
    /// This keeps an exposure change of the whole view from counting as a new page.
    pub fn content_change_ratio(&self, other: &Self, level: u8) -> Option<f32> {
        if !self.same_size(other) {
            return None;
        }
        let diffs = || {
            self.pixels
                .iter()
                .zip(&other.pixels)
                .map(|(&a, &b)| f32::from(a) - f32::from(b))
        };
        let shift = diffs().sum::<f32>() / usize_to_f32(self.pixels.len());
        let changed = diffs()
            .filter(|d| (d - shift).abs() >= f32::from(level))
            .count();
        Some(ratio(changed, self.pixels.len()))
    }

    const fn same_size(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height && !self.pixels.is_empty()
    }

    /// Computes the classifier features. They match `features` in `train_capture.py`.
    pub fn features(&self) -> [f32; FEATURES] {
        let (w, h) = (self.width, self.height);
        let n = self.pixels.len();
        if w < 2 || h < 2 || n != w.saturating_mul(h) {
            return [0.0; FEATURES];
        }
        let mut hist = [0_usize; 256];
        let mut sum = 0_usize;
        for &v in &self.pixels {
            if let Some(slot) = hist.get_mut(usize::from(v)) {
                *slot = slot.saturating_add(1);
            }
            sum = sum.saturating_add(usize::from(v));
        }
        let p5 = percentile(&hist, n, 5);
        let p95 = percentile(&hist, n, 95);
        let nf = usize_to_f64(n);
        let mean = usize_to_f64(sum) / nf;
        let var = self
            .pixels
            .iter()
            .map(|&v| {
                let d = f64::from(v) - mean;
                d * d
            })
            .sum::<f64>()
            / nf;
        let plateau = self
            .pixels
            .iter()
            .filter(|&&v| u16::from(v).saturating_add(PLATEAU) >= p95)
            .count();
        let dark = self
            .pixels
            .iter()
            .filter(|&&v| u16::from(v).saturating_add(DARK) < p95)
            .count();

        let edges = self.edges(p95);
        let nm = usize_to_f64(edges.pixels);
        let edge_count = edges.edges;
        let spread = edges
            .cells
            .iter()
            .filter(|c| c.count > 0 && c.density() >= 0.02)
            .count();
        let dense = edges
            .cells
            .iter()
            .filter(|c| c.count > 0 && c.density() >= 0.25)
            .count();
        let cells = usize_to_f64(GRID.saturating_mul(GRID));
        [
            mean / 255.0,
            var.sqrt() / 255.0,
            f64::from(p95.saturating_sub(p5)) / 255.0,
            f64::from(p95) / 255.0,
            usize_to_f64(plateau) / nf,
            usize_to_f64(dark) / nf,
            usize_to_f64(edges.gradient) / nm / 255.0,
            usize_to_f64(edge_count) / nm,
            usize_to_f64(edges.ink) / usize_to_f64(edge_count.max(1)),
            usize_to_f64(spread) / cells,
            usize_to_f64(dense) / cells,
        ]
        .map(f64_to_f32)
    }

    /// Measures steps to the right and down for every pixel but the last row and column.
    fn edges(&self, p95: u16) -> EdgeStats {
        let (w, h) = (self.width, self.height);
        let inner_w = w.saturating_sub(1).max(1);
        let inner_h = h.saturating_sub(1).max(1);
        let column_cell: Vec<usize> = (0..inner_w)
            .map(|x| x.saturating_mul(GRID).checked_div(inner_w).unwrap_or(0))
            .collect();
        let mut stats = EdgeStats::default();
        let rows = self.pixels.chunks_exact(w);
        for (y, (row, next)) in rows.clone().zip(rows.skip(1)).enumerate() {
            let cell_row = y
                .saturating_mul(GRID)
                .checked_div(inner_h)
                .unwrap_or(0)
                .saturating_mul(GRID);
            let steps = row.iter().zip(row.iter().skip(1)).zip(next);
            for (((&a, &right), &down), &cell_col) in steps.zip(&column_cell) {
                let step = u16::from(a.abs_diff(right)).saturating_add(u16::from(a.abs_diff(down)));
                let edge = step >= EDGE_LEVEL;
                stats.pixels = stats.pixels.saturating_add(1);
                stats.gradient = stats.gradient.saturating_add(usize::from(step));
                if let Some(cell) = stats.cells.get_mut(cell_row.saturating_add(cell_col)) {
                    cell.count = cell.count.saturating_add(1);
                    cell.edges = cell.edges.saturating_add(usize::from(edge));
                }
                if edge {
                    stats.edges = stats.edges.saturating_add(1);
                    let top = a.max(right).max(down);
                    if u16::from(top).saturating_add(PLATEAU) >= p95 {
                        stats.ink = stats.ink.saturating_add(1);
                    }
                }
            }
        }
        stats.pixels = stats.pixels.max(1);
        stats
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Cell {
    count: usize,
    edges: usize,
}

impl Cell {
    fn density(self) -> f64 {
        usize_to_f64(self.edges) / usize_to_f64(self.count.max(1))
    }
}

#[derive(Debug, Default)]
struct EdgeStats {
    pixels: usize,
    gradient: usize,
    edges: usize,
    ink: usize,
    cells: [Cell; GRID * GRID],
}

/// Smallest gray value whose cumulative count reaches `q` percent of `n`.
fn percentile(hist: &[usize; 256], n: usize, q: usize) -> u16 {
    let goal = q.saturating_mul(n);
    let mut cum = 0_usize;
    for (value, &count) in (0_u16..).zip(hist) {
        cum = cum.saturating_add(count);
        if cum.saturating_mul(100) >= goal {
            return value;
        }
    }
    255
}

fn ratio(part: usize, whole: usize) -> f32 {
    f64_to_f32(usize_to_f64(part) / usize_to_f64(whole.max(1)))
}

/// Probability that the features show a readable page that fills the frame.
pub fn page_score(features: &[f32; FEATURES]) -> f32 {
    let mut hidden: [f32; HIDDEN] = B1;
    for ((&value, (&mean, &scale)), weights) in
        features.iter().zip(MEAN.iter().zip(&SCALE)).zip(&W1)
    {
        let z = (value - mean) / scale;
        for (h, &w) in hidden.iter_mut().zip(weights) {
            *h = z.mul_add(w, *h);
        }
    }
    let logit = hidden
        .iter()
        .zip(&W2)
        .fold(B2, |acc, (&h, &w)| h.tanh().mul_add(w, acc));
    1.0 / (1.0 + (-logit).exp())
}

#[cfg(test)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "test pixel formulas stay far below u32::MAX"
)]
pub mod tests {
    use super::*;
    use crate::page_model::{
        PARITY_TEXT_FEATURES, PARITY_TEXT_SCORE, PARITY_TEXTURE_FEATURES, PARITY_TEXTURE_SCORE,
    };
    use scanner_core::ImageBuffer;

    /// Builds a gray image from a function of the pixel position.
    pub fn gray(width: u32, height: u32, f: impl Fn(u32, u32) -> u8) -> ImageBuffer {
        let mut img = ImageBuffer::filled(width, height, PixelFormat::Gray8, 0).unwrap();
        for (y, row) in (0_u32..).zip(img.rows_mut()) {
            for (x, v) in (0_u32..).zip(row.iter_mut()) {
                *v = f(x, y);
            }
        }
        img
    }

    /// A 640 × 480 frame with a page of text bars that fills it, shifted by `dx`.
    pub fn text_page(dx: u32, seed: u32) -> ImageBuffer {
        gray(640, 480, |x, y| {
            let x = x + dx;
            let line = (y / 14 + seed) % 7;
            let word = (x / 23 + y / 14 * 3 + seed) % 5;
            if y % 14 < 7 && x % 23 < 18 && line != 0 && word != 0 && (30..600).contains(&x) {
                35
            } else {
                225
            }
        })
    }

    fn thumb(img: &ImageBuffer) -> Thumbnail {
        Thumbnail::from_image(&img.view(), 128).unwrap()
    }

    fn assert_close(a: &[f32], b: &[f32], tol: f32) {
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            assert!((x - y).abs() <= tol, "feature {i}: rust {x} python {y}");
        }
    }

    #[test]
    fn features_and_score_match_the_training_script() {
        let texture = gray(128, 96, |x, y| {
            u8::try_from((x * 37 + y * 91 + (x * y) % 23 * 11) % 256).unwrap()
        });
        let text = gray(128, 96, |x, y| {
            if y % 8 < 2 && (x / 6) % 5 != 0 && x > 10 && x < 118 {
                40
            } else {
                230
            }
        });
        for (img, features, score) in [
            (texture, PARITY_TEXTURE_FEATURES, PARITY_TEXTURE_SCORE),
            (text, PARITY_TEXT_FEATURES, PARITY_TEXT_SCORE),
        ] {
            let f = thumb(&img).features();
            assert_close(&f, &features, 1e-5);
            assert!((page_score(&f) - score).abs() < 1e-4);
        }
    }

    #[test]
    fn classifier_accepts_a_full_text_page() {
        let score = page_score(&thumb(&text_page(0, 0)).features());
        assert!(score >= 0.8, "{score}");
    }

    #[test]
    fn classifier_rejects_blank_views() {
        for level in [30, 128, 240] {
            let score = page_score(&thumb(&gray(640, 480, |_, _| level)).features());
            assert!(score < 0.2, "level {level}: {score}");
        }
        let gradient = gray(640, 480, |x, y| u8::try_from(60 + (x + y) / 8).unwrap());
        let score = page_score(&thumb(&gradient).features());
        assert!(score < 0.2, "gradient: {score}");
    }

    #[test]
    fn classifier_rejects_busy_texture() {
        // Deterministic hash noise at several scales, as in gravel or foliage.
        let busy = gray(640, 480, |x, y| {
            let h = |s: u32| {
                let v = (x / s).wrapping_mul(73_856_093) ^ (y / s).wrapping_mul(19_349_663);
                v.wrapping_mul(2_654_435_761) >> 24
            };
            u8::try_from((h(3) + h(9) + h(27)) / 3).unwrap()
        });
        let score = page_score(&thumb(&busy).features());
        assert!(score < 0.5, "{score}");
    }

    #[test]
    fn motion_counts_changed_pixels_and_ignores_size_changes() {
        let a = thumb(&text_page(0, 0));
        assert_eq!(a.changed_ratio(&a, 16), Some(0.0));
        let other = thumb(&text_page(0, 3));
        assert!(a.changed_ratio(&other, 16).unwrap() > 0.15);
        let small = thumb(&gray(64, 48, |_, _| 0));
        assert_eq!(a.changed_ratio(&small, 16), None);
    }

    #[test]
    fn signature_ignores_exposure_and_small_shifts_but_sees_a_new_page() {
        let base = thumb(&text_page(0, 0)).signature().unwrap();
        let shifted = thumb(&text_page(4, 0)).signature().unwrap();
        let mut darker = text_page(0, 0);
        for v in darker.data_mut() {
            *v = v.saturating_sub(30);
        }
        let darker = thumb(&darker).signature().unwrap();
        let next = thumb(&text_page(0, 3)).signature().unwrap();
        assert!(base.content_change_ratio(&shifted, 16).unwrap() < 0.15);
        assert!(base.content_change_ratio(&darker, 16).unwrap() < 0.15);
        assert!(base.content_change_ratio(&next, 16).unwrap() >= 0.15);
    }
}
