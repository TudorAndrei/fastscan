//! Text normalization, tokens and visual rows.
//!
//! OCR engines return lines as the detector found them. On receipts the
//! description and the price of one item are often two detected lines at
//! the same height, so this module joins lines that overlap vertically into
//! one [`Row`], with its tokens from left to right.

use std::cmp::Ordering;

use scanner_core::BoundingBox;
use scanner_ocr::{OcrResult, TextLine};

/// Confidence used for a word when the engine reports none.
pub const DEFAULT_CONFIDENCE: f32 = 0.9;

/// Minimum vertical overlap, as a fraction of the smaller line height, for
/// two lines to share a row.
const ROW_OVERLAP: f32 = 0.5;

/// One whitespace-separated piece of recognized text with its source.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// Original text.
    pub text: String,
    /// Folded key: lowercase, no diacritics, letters and digits only.
    pub key: String,
    /// Position in page pixels.
    pub bounds: BoundingBox,
    /// Recognition confidence in `0.0..=1.0`.
    pub confidence: f32,
    /// Page index.
    pub page: u32,
}

/// Lines at the same height, joined from left to right.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    /// Tokens from left to right.
    pub tokens: Vec<Token>,
}

impl Row {
    /// The folded keys of all tokens, without empty keys.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.tokens
            .iter()
            .map(|t| t.key.as_str())
            .filter(|k| !k.is_empty())
    }

    /// Returns `true` if the row contains one of `phrases` as whole words.
    pub fn has_phrase(&self, phrases: &[&str]) -> bool {
        let keys: Vec<&str> = self.keys().collect();
        phrases.iter().any(|p| contains_phrase(&keys, p))
    }

    /// The original text, tokens joined with spaces.
    pub fn text(&self) -> String {
        let parts: Vec<&str> = self.tokens.iter().map(|t| t.text.as_str()).collect();
        parts.join(" ")
    }

    fn top(&self) -> f32 {
        self.tokens
            .iter()
            .map(|t| t.bounds.y)
            .fold(f32::INFINITY, f32::min)
    }

    fn bottom(&self) -> f32 {
        self.tokens
            .iter()
            .map(|t| t.bounds.y + t.bounds.height)
            .fold(f32::NEG_INFINITY, f32::max)
    }
}

/// Returns `true` if `phrase` (space-separated folded words) occurs in
/// `keys` as consecutive whole words, or as one word written without the
/// spaces (`USt-IdNr.` has the key `ustidnr` and matches `ust idnr`).
pub fn contains_phrase(keys: &[&str], phrase: &str) -> bool {
    let words: Vec<&str> = phrase.split(' ').collect();
    if words.len() > 1 {
        let joined = words.concat();
        if keys.contains(&joined.as_str()) {
            return true;
        }
    }
    if words.is_empty() || words.len() > keys.len() {
        return false;
    }
    keys.windows(words.len()).any(|w| w == words.as_slice())
}

/// Folds one character: lowercase, without diacritics.
///
/// Covers the letters of the six supported languages. Romanian ș and ț are
/// written with a comma below or, by older fonts, a cedilla; both fold.
fn fold_char(c: char, out: &mut String) {
    let base = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ă' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ă' => {
            'a'
        }
        'ç' | 'Ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ñ' | 'Ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ș' | 'ş' | 'Ș' | 'Ş' => 's',
        'ț' | 'ţ' | 'Ț' | 'Ţ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ß' => {
            out.push_str("ss");
            return;
        }
        _ => {
            out.extend(c.to_lowercase());
            return;
        }
    };
    out.push(base);
}

/// Lowercase text without diacritics; other characters stay.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        fold_char(c, &mut out);
    }
    out
}

/// Folded text with only ASCII letters and digits.
pub fn key(text: &str) -> String {
    fold(text)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// Index after the first colon that ends a label (`TOTAL:`), if text follows it.
/// A colon between digits (`14:05`) does not split.
fn label_end(text: &str) -> Option<usize> {
    let mut prev: Option<char> = None;
    for (i, c) in text.char_indices() {
        let end = i.saturating_add(1);
        if c == ':' && prev.is_some_and(char::is_alphabetic) && end < text.len() {
            return Some(end);
        }
        prev = Some(c);
    }
    None
}

/// Splits a word into tokens at whitespace and after a label colon, so
/// that `TOTAL:12,50` gives `TOTAL:` and `12,50`. All parts share the word box.
fn push_tokens(text: &str, bounds: BoundingBox, confidence: f32, page: u32, out: &mut Vec<Token>) {
    for part in text.split_whitespace() {
        let mut rest = part;
        while !rest.is_empty() {
            let (head, tail) = label_end(rest).map_or((rest, ""), |i| rest.split_at(i));
            out.push(Token {
                text: head.to_owned(),
                key: key(head),
                bounds,
                confidence,
                page,
            });
            rest = tail;
        }
    }
}

fn line_tokens(line: &TextLine, page: u32) -> Vec<Token> {
    let mut tokens = Vec::new();
    if line.words.is_empty() {
        push_tokens(
            &line.text,
            line.bounds,
            DEFAULT_CONFIDENCE,
            page,
            &mut tokens,
        );
    } else {
        for word in &line.words {
            let confidence = word
                .confidence
                .unwrap_or(DEFAULT_CONFIDENCE)
                .clamp(0.0, 1.0);
            push_tokens(&word.text, word.bounds, confidence, page, &mut tokens);
        }
    }
    tokens
}

fn by_position(a: &BoundingBox, b: &BoundingBox) -> Ordering {
    a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
}

/// Groups the lines of one page into rows, from top to bottom.
///
/// A line joins the current row when its vertical overlap with the row is
/// at least half of the smaller height.
pub fn page_rows(ocr: &OcrResult, page: u32) -> Vec<Row> {
    let mut lines: Vec<&TextLine> = ocr.blocks.iter().flat_map(|b| &b.lines).collect();
    lines.sort_by(|a, b| by_position(&a.bounds, &b.bounds));
    let mut rows: Vec<Row> = Vec::new();
    for line in lines {
        let tokens = line_tokens(line, page);
        if tokens.is_empty() {
            continue;
        }
        let top = line.bounds.y;
        let bottom = line.bounds.y + line.bounds.height;
        let joins = rows.last().is_some_and(|row| {
            let (row_top, row_bottom) = (row.top(), row.bottom());
            let overlap = bottom.min(row_bottom) - top.max(row_top);
            let smaller = line.bounds.height.min(row_bottom - row_top);
            smaller > 0.0 && overlap >= smaller * ROW_OVERLAP
        });
        match rows.last_mut() {
            Some(row) if joins => {
                row.tokens.extend(tokens);
                row.tokens.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
            }
            _ => rows.push(Row { tokens }),
        }
    }
    rows
}

/// Rows of all pages, in page order.
pub fn rows(pages: &[OcrResult]) -> Vec<Row> {
    pages
        .iter()
        .zip(0_u32..)
        .flat_map(|(ocr, page)| page_rows(ocr, page))
        .collect()
}

#[cfg(test)]
mod tests {
    use scanner_ocr::{TextBlock, TextWord};

    use super::*;

    fn word(text: &str, x: f32, y: f32) -> TextWord {
        TextWord {
            text: text.to_owned(),
            bounds: BoundingBox {
                x,
                y,
                width: 40.0,
                height: 20.0,
            },
            confidence: Some(0.95),
        }
    }

    fn line(words: Vec<TextWord>) -> TextLine {
        let first = words
            .first()
            .map_or_else(BoundingBox::default, |w| w.bounds);
        TextLine {
            text: words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            bounds: BoundingBox {
                width: 200.0,
                ..first
            },
            words,
        }
    }

    #[test]
    fn folds_diacritics_of_all_languages() {
        assert_eq!(fold("Mulțumim ŞI Straße"), "multumim si strasse");
        assert_eq!(fold("Façture éàü ñ"), "facture eau n");
        assert_eq!(key("C.I.F.:"), "cif");
    }

    #[test]
    fn phrases_match_whole_words_only() {
        let keys = ["total", "de", "plata"];
        assert!(contains_phrase(&keys, "total de plata"));
        assert!(contains_phrase(&keys, "total"));
        assert!(!contains_phrase(&keys, "tot"));
        assert!(!contains_phrase(&["subtotal"], "total"));
        assert!(contains_phrase(&["ustidnr", "de123"], "ust idnr"));
    }

    #[test]
    fn lines_at_the_same_height_form_one_row() {
        let ocr = OcrResult {
            blocks: vec![
                TextBlock {
                    lines: vec![line(vec![word("Paine", 10.0, 100.0)])],
                    ..TextBlock::default()
                },
                TextBlock {
                    lines: vec![
                        line(vec![word("4,50", 300.0, 102.0)]),
                        line(vec![word("TOTAL:12,50", 10.0, 140.0)]),
                    ],
                    ..TextBlock::default()
                },
            ],
            ..OcrResult::default()
        };
        let rows = page_rows(&ocr, 0);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text(), "Paine 4,50");
        assert_eq!(rows[1].text(), "TOTAL: 12,50");
        let mut tokens = Vec::new();
        push_tokens("ORA:14:05", BoundingBox::default(), 1.0, 0, &mut tokens);
        let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["ORA:", "14:05"]);
        assert!(rows[1].has_phrase(&["total"]));
    }
}
