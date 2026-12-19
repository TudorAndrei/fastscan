//! OCR accuracy: character and word error rates.
//!
//! Both texts are compared as one sequence. Whitespace runs, including line
//! breaks, become one space, so only the characters and their order count.
//! The OCR result is first put in row order ([`rows`]), the order in which
//! the ground truth lists its rows, so that a price printed right of its
//! item does not count as misplaced.

use scanner_core::num::usize_to_f64;
use scanner_ocr::{OcrResult, TextLine};

/// Edit distance (insertions, deletions, substitutions) between two sequences.
#[must_use]
pub fn levenshtein<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; previous.len()];
    for (i, x) in a.iter().enumerate() {
        if let Some(first) = current.first_mut() {
            *first = i.saturating_add(1);
        }
        for (j, y) in b.iter().enumerate() {
            let substitute = previous
                .get(j)
                .map_or(usize::MAX, |&d| d.saturating_add(usize::from(x != y)));
            let delete = previous
                .get(j.saturating_add(1))
                .map_or(usize::MAX, |&d| d.saturating_add(1));
            let insert = current.get(j).map_or(usize::MAX, |&d| d.saturating_add(1));
            if let Some(cell) = current.get_mut(j.saturating_add(1)) {
                *cell = substitute.min(delete).min(insert);
            }
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous.last().copied().unwrap_or(0)
}

/// `text` with every whitespace run replaced by one space, trimmed.
#[must_use]
pub fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Edit distance divided by the reference length; `None` for an empty reference.
fn rate<T: PartialEq>(found: &[T], reference: &[T]) -> Option<f64> {
    if reference.is_empty() {
        return None;
    }
    Some(usize_to_f64(levenshtein(found, reference)) / usize_to_f64(reference.len()))
}

/// Character error rate of `found` against `reference`, after [`normalize`].
///
/// It can exceed 1.0 when `found` is much longer than `reference`.
#[must_use]
pub fn cer(found: &str, reference: &str) -> Option<f64> {
    let found: Vec<char> = normalize(found).chars().collect();
    let reference: Vec<char> = normalize(reference).chars().collect();
    rate(&found, &reference)
}

/// Word error rate of `found` against `reference`; words are split at whitespace.
#[must_use]
pub fn wer(found: &str, reference: &str) -> Option<f64> {
    let found: Vec<&str> = found.split_whitespace().collect();
    let reference: Vec<&str> = reference.split_whitespace().collect();
    rate(&found, &reference)
}

/// The recognized lines as text rows, top to bottom, left to right.
///
/// Lines go into one row when the vertical center of a line lies within the
/// vertical extent of the first line of the row.
#[must_use]
pub fn rows(result: &OcrResult) -> String {
    let mut lines: Vec<&TextLine> = result
        .blocks
        .iter()
        .flat_map(|block| &block.lines)
        .collect();
    let center = |line: &TextLine| line.bounds.height.mul_add(0.5, line.bounds.y);
    lines.sort_by(|a, b| center(a).total_cmp(&center(b)));
    let mut rows: Vec<Vec<&TextLine>> = Vec::new();
    for line in lines {
        let joins = rows
            .last()
            .and_then(|row| row.first())
            .is_some_and(|first| {
                let c = center(line);
                c >= first.bounds.y && c <= first.bounds.y + first.bounds.height
            });
        match rows.last_mut() {
            Some(row) if joins => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    rows.iter_mut()
        .map(|row| {
            row.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
            row.iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::BoundingBox;
    use scanner_ocr::TextBlock;

    #[test]
    fn levenshtein_counts_edits() {
        let d = |a: &str, b: &str| {
            levenshtein(
                &a.chars().collect::<Vec<_>>(),
                &b.chars().collect::<Vec<_>>(),
            )
        };
        assert_eq!(d("kitten", "sitting"), 3);
        assert_eq!(d("", "abc"), 3);
        assert_eq!(d("abc", ""), 3);
        assert_eq!(d("same", "same"), 0);
    }

    #[test]
    fn error_rates_ignore_whitespace_layout() {
        assert_eq!(cer("Total\n 50,000", "Total 50,000"), Some(0.0));
        // One wrong character in twelve.
        let rate = cer("Total 50.000", "Total 50,000").unwrap();
        assert!((rate - 1.0 / 12.0).abs() < 1e-12);
        // One wrong word in two.
        assert_eq!(wer("Total 50.000", "Total 50,000"), Some(0.5));
        assert_eq!(cer("anything", ""), None);
    }

    fn line(text: &str, x: f32, y: f32) -> TextBlock {
        let bounds = BoundingBox {
            x,
            y,
            width: 100.0,
            height: 20.0,
        };
        TextBlock {
            text: text.to_owned(),
            bounds,
            lines: vec![TextLine {
                text: text.to_owned(),
                bounds,
                words: Vec::new(),
            }],
        }
    }

    #[test]
    fn rows_put_side_by_side_lines_on_one_row() {
        let result = OcrResult {
            text: String::new(),
            // Reading order: the price block came after the next row.
            blocks: vec![
                line("Coffee", 10.0, 10.0),
                line("Total", 10.0, 50.0),
                line("4,50", 300.0, 12.0),
                line("9,00", 300.0, 49.0),
            ],
            language: None,
            confidence: None,
        };
        assert_eq!(rows(&result), "Coffee 4,50\nTotal 9,00");
    }
}
