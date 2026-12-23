//! Backend-agnostic text recognition interface.
//!
//! This crate defines the [`OcrEngine`] trait and the result types. Engine
//! implementations (PaddleOCR PP-OCRv5 on `rten` in `scanner-ocr-paddle`)
//! live in separate crates, so the scanner does not depend on one model
//! format.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use scanner_core::{BoundingBox, ImageView, ScannerError};

/// A recognition language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
#[non_exhaustive]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum Language {
    /// English.
    English,
    /// Romanian, including the ă, â, î, ș and ț diacritics.
    Romanian,
    /// German.
    German,
    /// French.
    French,
    /// Spanish.
    Spanish,
    /// Italian.
    Italian,
}

impl Language {
    /// Returns the ISO 639-1 code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Romanian => "ro",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
            Self::Italian => "it",
        }
    }
}

/// Options for one recognition job.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct OcrOptions {
    /// Expected languages, most likely first. Empty means the engine default.
    pub languages: Vec<Language>,
}

/// Recognised text of one page, in reading order.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct OcrResult {
    /// Full page text; blocks are separated by blank lines.
    pub text: String,
    /// Text blocks in reading order.
    pub blocks: Vec<TextBlock>,
    /// Detected language, if the engine reports one.
    pub language: Option<Language>,
    /// Mean confidence in `0.0..=1.0`, if the engine reports one.
    pub confidence: Option<f32>,
}

/// A paragraph or column of text.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct TextBlock {
    /// Block text; lines are separated by `\n`.
    pub text: String,
    /// Block position in page pixels.
    pub bounds: BoundingBox,
    /// Lines from top to bottom.
    pub lines: Vec<TextLine>,
}

/// One line of text.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct TextLine {
    /// Line text; words are separated by spaces.
    pub text: String,
    /// Line position in page pixels.
    pub bounds: BoundingBox,
    /// Words in reading order.
    pub words: Vec<TextWord>,
}

/// One recognised word.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct TextWord {
    /// Word text.
    pub text: String,
    /// Word position in page pixels.
    pub bounds: BoundingBox,
    /// Confidence in `0.0..=1.0`, if the engine reports one.
    pub confidence: Option<f32>,
}

/// A shared flag that asks a running job to stop.
///
/// Clones share the same flag. Engines check it between pipeline stages
/// and return [`ScannerError::Cancelled`].
#[derive(Debug, Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    /// Creates a token that is not cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Returns `true` once [`cancel`](Self::cancel) was called on any clone.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Returns [`ScannerError::Cancelled`] if cancellation was requested.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::Cancelled`] when the token is cancelled.
    pub fn check(&self) -> Result<(), ScannerError> {
        if self.is_cancelled() {
            Err(ScannerError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// A text recognition backend.
pub trait OcrEngine {
    /// Recognises the text in `image`.
    ///
    /// # Errors
    ///
    /// - [`ScannerError::ModelNotLoaded`] if the engine has no model.
    /// - [`ScannerError::Cancelled`] if `cancel` was triggered.
    /// - [`ScannerError::OcrFailed`] for other recognition failures.
    fn recognize(
        &mut self,
        image: &ImageView<'_>,
        options: &OcrOptions,
        cancel: &CancellationToken,
    ) -> Result<OcrResult, ScannerError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_cancellation() {
        let token = CancellationToken::new();
        let clone = token.clone();
        assert_eq!(clone.check(), Ok(()));
        token.cancel();
        assert_eq!(clone.check(), Err(ScannerError::Cancelled));
    }

    #[test]
    fn language_codes_are_unique() {
        let all = [
            Language::English,
            Language::Romanian,
            Language::German,
            Language::French,
            Language::Spanish,
            Language::Italian,
        ];
        let mut codes: Vec<&str> = all.iter().map(|l| l.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
    }
}
