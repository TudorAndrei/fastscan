//! Text line recognition with the PP-OCRv5 SVTR model and greedy CTC decoding.
//!
//! Each line is resized to a height of 48 pixels and recognised in batches.
//! The model returns, for every 8-pixel column step, a probability per class:
//! class 0 is the CTC blank, classes `1..=n` are the dictionary entries, and
//! class `n + 1` is a space.

use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use scanner_core::ScannerError;
use scanner_core::num::{f32_to_u32, u32_to_usize, usize_to_f32};
use scanner_ocr::{CancellationToken, TextWord};

use crate::image::{Normalize, Region, Rgb, Target, resample};
use crate::layout::{RecognizedLine, bounding_box_f32};

/// `(v / 255 - 0.5) / 0.5` on every channel.
const NORMALIZE: Normalize = Normalize {
    mean: [0.5; 3],
    std: [0.5; 3],
};

/// Model input height.
const HEIGHT: usize = 48;
/// PaddleOCR pads every batch to at least this width (`rec_image_shape` 3 × 48 × 320).
const MIN_BATCH_WIDTH: usize = 320;
/// Longest line input, from the model's dynamic shape range.
const MAX_WIDTH: usize = 3200;
/// Lines per inference batch; the cancellation token is checked between batches.
const BATCH_SIZE: usize = 8;

/// One decoded character with its column step and probability.
#[derive(Debug, Clone, PartialEq)]
struct DecodedChar {
    text: String,
    step: usize,
    probability: f32,
}

/// Maps a class index to text. `None` for the blank and unknown classes.
fn class_text(dictionary: &[String], class: usize) -> Option<&str> {
    let entry = class.checked_sub(1)?;
    if entry == dictionary.len() {
        return Some(" ");
    }
    dictionary.get(entry).map(String::as_str)
}

/// Greedy CTC decoding of one line: the best class per step, with repeats
/// merged and blanks removed.
fn decode(probabilities: &[f32], classes: usize, dictionary: &[String]) -> Vec<DecodedChar> {
    let mut out = Vec::new();
    let mut previous = 0_usize;
    for (step, row) in probabilities.chunks_exact(classes.max(1)).enumerate() {
        let (class, probability) =
            row.iter()
                .copied()
                .enumerate()
                .fold((0, f32::NEG_INFINITY), |best, (i, p)| {
                    if p > best.1 { (i, p) } else { best }
                });
        if class != previous
            && let Some(text) = class_text(dictionary, class)
        {
            out.push(DecodedChar {
                text: text.to_owned(),
                step,
                probability,
            });
        }
        previous = class;
    }
    out
}

/// Replaces the cedilla forms ş and ţ with the Romanian comma-below letters ș and ț.
fn romanian_commas(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ş' => 'ș',
            'Ş' => 'Ș',
            'ţ' => 'ț',
            'Ţ' => 'Ț',
            other => other,
        })
        .collect()
}

/// Geometry of one line in the batch input.
#[derive(Debug, Clone, Copy)]
struct Placement {
    region: Region,
    /// Resized width in model pixels.
    width: usize,
    /// Model pixels per output step.
    step_width: f32,
}

/// Splits decoded characters at spaces into words with boxes and confidences.
fn words(chars: &[DecodedChar], placement: &Placement, romanian: bool) -> Vec<TextWord> {
    let source_per_model = placement.region.width / usize_to_f32(placement.width.max(1));
    let x_at = |step: usize| {
        let model_x = usize_to_f32(step) * placement.step_width;
        model_x.mul_add(source_per_model, placement.region.x).clamp(
            placement.region.x,
            placement.region.x + placement.region.width,
        )
    };
    chars
        .split(|c| c.text == " ")
        .filter_map(|word| {
            let first = word.first()?;
            let last = word.last()?;
            let text: String = word.iter().map(|c| c.text.as_str()).collect();
            let text = if romanian {
                romanian_commas(&text)
            } else {
                text
            };
            let confidence =
                word.iter().map(|c| c.probability).sum::<f32>() / usize_to_f32(word.len());
            let left = x_at(first.step);
            let right = x_at(last.step.saturating_add(1));
            Some(TextWord {
                text,
                bounds: bounding_box_f32(
                    left,
                    placement.region.y,
                    right,
                    placement.region.y + placement.region.height,
                ),
                confidence: Some(confidence.clamp(0.0, 1.0)),
            })
        })
        .collect()
}

fn resized_width(region: &Region) -> usize {
    let width = f32_to_u32((usize_to_f32(HEIGHT) * region.width / region.height.max(1.0)).ceil());
    u32_to_usize(width).clamp(1, MAX_WIDTH)
}

/// Recognises the text of each region. Returns lines in region order; lines
/// without text are dropped.
///
/// # Errors
///
/// - [`ScannerError::Cancelled`] if `cancel` is triggered between batches.
/// - [`ScannerError::OcrFailed`] if inference fails or the output does not
///   match the dictionary.
pub fn recognize(
    model: &Model,
    src: &Rgb<'_>,
    regions: &[Region],
    dictionary: &[String],
    romanian: bool,
    cancel: &CancellationToken,
) -> Result<Vec<RecognizedLine>, ScannerError> {
    let classes = dictionary.len().saturating_add(2);
    let widths: Vec<usize> = regions.iter().map(resized_width).collect();
    // Similar widths in one batch waste less padding.
    let mut order: Vec<usize> = (0..regions.len()).collect();
    order.sort_by_key(|&i| widths.get(i).copied().unwrap_or(0));

    let mut lines: Vec<Option<RecognizedLine>> = vec![None; regions.len()];
    for batch in order.chunks(BATCH_SIZE) {
        cancel.check()?;
        let batch_width = batch
            .iter()
            .filter_map(|&i| widths.get(i).copied())
            .max()
            .unwrap_or(0)
            .max(MIN_BATCH_WIDTH);
        let image_len = 3_usize.saturating_mul(HEIGHT).saturating_mul(batch_width);
        let mut input = vec![0.0_f32; image_len.saturating_mul(batch.len())];
        for (slot, planes) in batch.iter().zip(input.chunks_exact_mut(image_len)) {
            if let (Some(region), Some(&width)) = (regions.get(*slot), widths.get(*slot)) {
                let mut target = Target {
                    planes,
                    height: HEIGHT,
                    stride: batch_width,
                };
                resample(src, *region, width, &mut target, &NORMALIZE);
            }
        }
        let input = NdTensor::from_data([batch.len(), 3, HEIGHT, batch_width], input);
        let output = model
            .run_one(input.view().into(), None)
            .map_err(|_| ScannerError::OcrFailed)?;
        let output: NdTensor<f32, 3> = output.try_into().map_err(|_| ScannerError::OcrFailed)?;
        let [count, steps, out_classes] = output.shape();
        if count != batch.len() || out_classes != classes || steps == 0 {
            return Err(ScannerError::OcrFailed);
        }
        let step_width = usize_to_f32(batch_width) / usize_to_f32(steps);
        let data = output.into_data();
        for (&slot, probabilities) in batch
            .iter()
            .zip(data.chunks_exact(steps.saturating_mul(classes)))
        {
            let (Some(region), Some(&width)) = (regions.get(slot), widths.get(slot)) else {
                continue;
            };
            let placement = Placement {
                region: *region,
                width,
                step_width,
            };
            let chars = decode(probabilities, classes, dictionary);
            if let Some(line) = lines.get_mut(slot) {
                *line = RecognizedLine::new(words(&chars, &placement, romanian));
            }
        }
    }
    Ok(lines.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictionary() -> Vec<String> {
        ["a", "b", "ş"].iter().map(|s| (*s).to_owned()).collect()
    }

    /// One-hot probability rows for the given classes.
    fn steps(classes: &[usize]) -> Vec<f32> {
        classes
            .iter()
            .flat_map(|&class| (0..5).map(move |i| if i == class { 0.9 } else { 0.0 }))
            .collect()
    }

    #[test]
    fn merges_repeats_and_drops_blanks() {
        // a a blank a b space b
        let chars = decode(&steps(&[1, 1, 0, 1, 2, 4, 2]), 5, &dictionary());
        let text: String = chars.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(text, "aab b");
        assert_eq!(chars.first().unwrap().step, 0);
        assert_eq!(chars.get(1).unwrap().step, 3);
    }

    #[test]
    fn word_boxes_follow_the_column_steps() {
        let chars = decode(&steps(&[1, 2, 0, 4, 3, 1]), 5, &dictionary());
        let placement = Placement {
            region: Region {
                x: 100.0,
                y: 10.0,
                width: 48.0,
                height: 20.0,
            },
            width: 48,
            step_width: 8.0,
        };
        let found = words(&chars, &placement, true);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].text, "ab");
        assert_eq!(found[0].bounds, bounding_box_f32(100.0, 10.0, 116.0, 30.0));
        // Romanian turns the cedilla ş into the comma-below ș.
        assert_eq!(found[1].text, "șa");
        assert_eq!(found[1].bounds, bounding_box_f32(132.0, 10.0, 148.0, 30.0));
        assert!((found[1].confidence.unwrap() - 0.9).abs() < 1e-6);
    }

    #[test]
    fn keeps_cedillas_for_other_languages() {
        let chars = decode(&steps(&[3]), 5, &dictionary());
        let placement = Placement {
            region: Region {
                x: 0.0,
                y: 0.0,
                width: 8.0,
                height: 8.0,
            },
            width: 8,
            step_width: 8.0,
        };
        assert_eq!(words(&chars, &placement, false)[0].text, "ş");
    }

    #[test]
    fn line_width_keeps_the_aspect_ratio() {
        let region = Region {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 24.0,
        };
        assert_eq!(resized_width(&region), 400);
    }
}
