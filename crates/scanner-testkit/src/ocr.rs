//! Synthetic OCR results.
//!
//! [`OcrPage`] lays out text rows the way a text detector returns them: a
//! left column and an optional right-aligned column are separate lines at
//! the same height, as the description and the price of a receipt item are.

use scanner_core::BoundingBox;
use scanner_core::num::usize_to_f32;
use scanner_ocr::{OcrResult, TextBlock, TextLine, TextWord};

/// Width of one character in pixels.
const CHAR_WIDTH: f32 = 12.0;
/// Height of a text row in pixels.
const ROW_HEIGHT: f32 = 24.0;
/// Distance between row tops in pixels.
const ROW_PITCH: f32 = 34.0;
/// Page margin in pixels.
const MARGIN: f32 = 20.0;

/// A page of synthetic recognized text.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrPage {
    width: f32,
    rows: Vec<(String, Option<String>)>,
    confidence: f32,
}

impl OcrPage {
    /// An empty page `width` pixels wide, with word confidence 0.95.
    #[must_use]
    pub const fn new(width: f32) -> Self {
        Self {
            width,
            rows: Vec::new(),
            confidence: 0.95,
        }
    }

    /// Adds a row with left-aligned text.
    #[must_use]
    pub fn line(mut self, text: &str) -> Self {
        self.rows.push((text.to_owned(), None));
        self
    }

    /// Adds a row with left-aligned and right-aligned text, detected as two lines.
    #[must_use]
    pub fn columns(mut self, left: &str, right: &str) -> Self {
        self.rows.push((left.to_owned(), Some(right.to_owned())));
        self
    }

    /// Sets the confidence of every word.
    #[must_use]
    pub const fn confidence(mut self, confidence: f32) -> Self {
        self.confidence = confidence;
        self
    }

    /// Page width in pixels.
    #[must_use]
    pub const fn width(&self) -> f32 {
        self.width
    }

    /// Page height in pixels: the rows plus margins.
    #[must_use]
    pub fn height(&self) -> f32 {
        usize_to_f32(self.rows.len()).mul_add(ROW_PITCH, MARGIN * 2.0)
    }

    fn text_line(&self, text: &str, x: f32, y: f32) -> TextLine {
        let mut words = Vec::new();
        let mut cursor = x;
        for word in text.split_whitespace() {
            let width = usize_to_f32(word.chars().count()) * CHAR_WIDTH;
            words.push(TextWord {
                text: word.to_owned(),
                bounds: BoundingBox {
                    x: cursor,
                    y,
                    width,
                    height: ROW_HEIGHT,
                },
                confidence: Some(self.confidence),
            });
            cursor += width + CHAR_WIDTH;
        }
        TextLine {
            text: text.to_owned(),
            bounds: BoundingBox {
                x,
                y,
                width: (cursor - x - CHAR_WIDTH).max(0.0),
                height: ROW_HEIGHT,
            },
            words,
        }
    }

    /// Builds the OCR result: one block per detected line, in reading order.
    #[must_use]
    pub fn build(&self) -> OcrResult {
        let mut blocks = Vec::new();
        let mut y = MARGIN;
        for (left, right) in &self.rows {
            let mut lines = vec![self.text_line(left, MARGIN, y)];
            if let Some(right) = right {
                let width = usize_to_f32(right.chars().count()) * CHAR_WIDTH;
                lines.push(self.text_line(right, self.width - MARGIN - width, y));
            }
            for line in lines.into_iter().filter(|l| !l.words.is_empty()) {
                blocks.push(TextBlock {
                    text: line.text.clone(),
                    bounds: line.bounds,
                    lines: vec![line],
                });
            }
            y += ROW_PITCH;
        }
        let text = blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        OcrResult {
            text,
            blocks,
            language: None,
            confidence: Some(self.confidence),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_column_is_a_separate_line_at_the_same_height() {
        let ocr = OcrPage::new(400.0).columns("PAINE", "4,50").build();
        assert_eq!(ocr.blocks.len(), 2);
        let (left, right) = (&ocr.blocks[0].bounds, &ocr.blocks[1].bounds);
        assert!((left.y - right.y).abs() < f32::EPSILON);
        assert!((right.x + right.width - 380.0).abs() < 0.01);
    }
}
