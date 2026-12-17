//! Reading order and blocks.
//!
//! Detection returns text lines without order. Lines are sorted from top to
//! bottom, then grouped into blocks: a line joins a block when it overlaps
//! the block's last line horizontally and starts at most [`MAX_BLOCK_GAP`]
//! line heights below it. Blocks are read from top to bottom; blocks that
//! start on the same text row are read from left to right, so side-by-side
//! columns come out one after the other.

use std::cmp::Ordering;

use scanner_core::BoundingBox;
use scanner_ocr::{OcrResult, TextBlock, TextLine, TextWord};

/// Largest gap between two lines of one block, in heights of the upper line.
const MAX_BLOCK_GAP: f32 = 1.0;

/// Converts edges to a [`BoundingBox`]; a negative size becomes zero.
pub fn bounding_box_f32(left: f32, top: f32, right: f32, bottom: f32) -> BoundingBox {
    BoundingBox {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}

fn union(a: BoundingBox, b: BoundingBox) -> BoundingBox {
    bounding_box_f32(
        a.x.min(b.x),
        a.y.min(b.y),
        (a.x + a.width).max(b.x + b.width),
        (a.y + a.height).max(b.y + b.height),
    )
}

fn joined<'a>(parts: impl Iterator<Item = &'a str>, separator: &str) -> String {
    parts.collect::<Vec<_>>().join(separator)
}

/// One recognised line with at least one word.
#[derive(Debug, Clone, PartialEq)]
pub struct RecognizedLine(TextLine);

impl RecognizedLine {
    /// Builds a line from its words in reading order. Returns `None` when no
    /// word has text.
    pub fn new(words: Vec<TextWord>) -> Option<Self> {
        let words: Vec<TextWord> = words
            .into_iter()
            .filter(|w| !w.text.trim().is_empty())
            .collect();
        let bounds = words.iter().map(|w| w.bounds).reduce(union)?;
        let text = joined(words.iter().map(|w| w.text.as_str()), " ");
        Some(Self(TextLine {
            text,
            bounds,
            words,
        }))
    }
}

/// Returns `true` if `next` continues the block that ends with `prev`.
fn continues_block(prev: &BoundingBox, next: &BoundingBox) -> bool {
    let gap = next.y - (prev.y + prev.height);
    let below = gap >= -prev.height * 0.5 && gap <= prev.height * MAX_BLOCK_GAP;
    let overlaps = next.x < prev.x + prev.width && prev.x < next.x + next.width;
    below && overlaps
}

fn finish_block(lines: Vec<TextLine>) -> Option<TextBlock> {
    let bounds = lines.iter().map(|l| l.bounds).reduce(union)?;
    let text = joined(lines.iter().map(|l| l.text.as_str()), "\n");
    Some(TextBlock {
        text,
        bounds,
        lines,
    })
}

fn by_top(a: &BoundingBox, b: &BoundingBox) -> Ordering {
    a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
}

/// Orders blocks top to bottom; blocks whose tops are within one line height
/// of each other are on the same row and go left to right.
fn order_blocks(blocks: &mut [TextBlock]) {
    blocks.sort_by(|a, b| by_top(&a.bounds, &b.bounds));
    // Insertion pass: move a block before earlier blocks of the same row that are to its right.
    for i in 1..blocks.len() {
        let mut j = i;
        while let (Some(prev), Some(cur)) = (blocks.get(j.wrapping_sub(1)), blocks.get(j)) {
            let row_height = prev
                .lines
                .first()
                .map_or(prev.bounds.height, |l| l.bounds.height)
                .min(
                    cur.lines
                        .first()
                        .map_or(cur.bounds.height, |l| l.bounds.height),
                );
            let same_row = (cur.bounds.y - prev.bounds.y).abs() < row_height;
            if same_row && cur.bounds.x < prev.bounds.x {
                blocks.swap(j.wrapping_sub(1), j);
                j = j.saturating_sub(1);
            } else {
                break;
            }
        }
    }
}

/// Groups lines into blocks, puts them in reading order and builds the page result.
pub fn build_result(lines: Vec<RecognizedLine>) -> OcrResult {
    let mut lines: Vec<TextLine> = lines.into_iter().map(|RecognizedLine(l)| l).collect();
    lines.sort_by(|a, b| by_top(&a.bounds, &b.bounds));

    let mut open: Vec<Vec<TextLine>> = Vec::new();
    for line in lines {
        let block = open.iter_mut().find(|block| {
            block
                .last()
                .is_some_and(|prev| continues_block(&prev.bounds, &line.bounds))
        });
        match block {
            Some(block) => block.push(line),
            None => open.push(vec![line]),
        }
    }
    let mut blocks: Vec<TextBlock> = open.into_iter().filter_map(finish_block).collect();
    order_blocks(&mut blocks);

    let confidences: Vec<f32> = blocks
        .iter()
        .flat_map(|b| &b.lines)
        .flat_map(|l| &l.words)
        .filter_map(|w| w.confidence)
        .collect();
    let confidence = (!confidences.is_empty()).then(|| {
        confidences.iter().sum::<f32>() / scanner_core::num::usize_to_f32(confidences.len())
    });
    let text = joined(blocks.iter().map(|b| b.text.as_str()), "\n\n");
    OcrResult {
        text,
        blocks,
        language: None,
        confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, l: f32, t: f32, r: f32, b: f32) -> TextWord {
        TextWord {
            text: text.to_owned(),
            bounds: bounding_box_f32(l, t, r, b),
            confidence: Some(0.5),
        }
    }

    fn line(text: &str, l: f32, t: f32, r: f32, b: f32) -> RecognizedLine {
        RecognizedLine::new(vec![word(text, l, t, r, b)]).unwrap()
    }

    #[test]
    fn line_text_joins_words_and_bounds_cover_them() {
        let l = RecognizedLine::new(vec![
            word("Hello", 10.0, 20.0, 60.0, 40.0),
            word(" ", 60.0, 20.0, 65.0, 40.0),
            word("world", 70.0, 22.0, 120.0, 42.0),
        ])
        .unwrap();
        assert_eq!(l.0.text, "Hello world");
        assert_eq!(l.0.bounds, bounding_box_f32(10.0, 20.0, 120.0, 42.0));
        assert_eq!(l.0.words.len(), 2);
        assert!(RecognizedLine::new(Vec::new()).is_none());
    }

    #[test]
    fn close_lines_form_one_block_and_a_gap_starts_another() {
        let result = build_result(vec![
            line("Second", 10.0, 200.0, 100.0, 220.0),
            line("Title", 10.0, 10.0, 100.0, 30.0),
            line("First", 10.0, 35.0, 100.0, 55.0),
        ]);
        assert_eq!(result.text, "Title\nFirst\n\nSecond");
        assert_eq!(result.blocks.len(), 2);
        assert_eq!(
            result.blocks[0].bounds,
            bounding_box_f32(10.0, 10.0, 100.0, 55.0)
        );
        assert_eq!(result.confidence, Some(0.5));
    }

    #[test]
    fn columns_are_read_one_after_the_other() {
        let result = build_result(vec![
            line("R1", 300.0, 8.0, 400.0, 28.0),
            line("L1", 10.0, 10.0, 100.0, 30.0),
            line("R2", 300.0, 33.0, 400.0, 53.0),
            line("L2", 10.0, 35.0, 100.0, 55.0),
        ]);
        assert_eq!(result.text, "L1\nL2\n\nR1\nR2");
    }

    #[test]
    fn empty_page_has_no_text() {
        assert_eq!(build_result(Vec::new()), OcrResult::default());
    }
}
