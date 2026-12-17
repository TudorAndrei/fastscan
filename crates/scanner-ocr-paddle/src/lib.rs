//! Text recognition with the PaddleOCR PP-OCRv5 models on the
//! [rten](https://github.com/robertknight/rten) inference runtime.
//!
//! [`PaddleOcrEngine`] implements [`scanner_ocr::OcrEngine`] with three files
//! that are not part of this crate (`models/manifest.json` lists them):
//!
//! - `PP-OCRv5_mobile_det`: DBNet text line detection.
//! - `latin_PP-OCRv5_mobile_rec`: SVTR line recognition for Latin scripts.
//! - `ppocrv5_latin_dict.txt`: the 836 characters of the recognition model,
//!   including the Romanian ă, â, î, ș and ț and the German, French, Spanish
//!   and Italian accented letters.
//!
//! The pipeline: detection on a copy whose longest side is at most
//! [`DetectionParams::max_side`], then recognition of each line at full
//! resolution, then reading order. Lines are cropped as axis-aligned boxes,
//! so the input should be a rectified page with horizontal text.
//!
//! The crate has no platform dependencies; it builds for native targets and
//! for `wasm32-unknown-unknown`.

mod detection;
mod image;
mod layout;
#[cfg(feature = "manifest")]
pub mod manifest;
mod recognition;

use rten::{Dimension, Model, ModelOptions, op_registry};
use scanner_core::{ImageView, ScannerError};
use scanner_ocr::{CancellationToken, Language, OcrEngine, OcrOptions, OcrResult};

pub use crate::detection::DetectionParams;
use crate::image::Rgb;

/// A model file could not be loaded.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ModelLoadError {
    /// The text detection model is not a valid model for this engine.
    #[error("cannot load the text detection model: {0}")]
    Detection(String),
    /// The text recognition model is not a valid model for this engine.
    #[error("cannot load the text recognition model: {0}")]
    Recognition(String),
    /// The dictionary does not match the recognition model.
    #[error("invalid recognition dictionary: {0}")]
    Dictionary(String),
}

/// Loader options with only the operators that the PP-OCRv5 models use.
///
/// A smaller operator set makes the WASM module smaller. A model that needs
/// another operator fails to load with a clear error.
fn model_options() -> ModelOptions {
    ModelOptions::with_ops(op_registry!(
        Add,
        AveragePool,
        BatchNormalization,
        Concat,
        Conv,
        ConvTranspose,
        Div,
        GlobalAveragePool,
        HardSigmoid,
        Identity,
        MatMul,
        Mul,
        Pow,
        ReduceMean,
        Relu,
        Reshape,
        Resize,
        Shape,
        Sigmoid,
        Slice,
        Softmax,
        Sqrt,
        Squeeze,
        Sub,
        Transpose,
        Unsqueeze
    ))
}

/// Parses a PaddleOCR dictionary: one entry per line, in class order.
fn parse_dictionary(text: &str) -> Result<Vec<String>, ModelLoadError> {
    let entries: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect();
    // A trailing newline ends the last entry; it does not add an empty one.
    let entries = match entries.split_last() {
        Some((last, rest)) if last.is_empty() => rest.to_vec(),
        _ => entries,
    };
    if entries.is_empty() || entries.iter().any(String::is_empty) {
        return Err(ModelLoadError::Dictionary(
            "expected one non-empty entry per line".to_owned(),
        ));
    }
    Ok(entries)
}

/// Number of classes in the recognition output, if the model declares it.
fn output_classes(model: &Model) -> Option<usize> {
    let id = *model.output_ids().first()?;
    match model.node_info(id)?.shape()?.last()? {
        Dimension::Fixed(n) => Some(*n),
        Dimension::Symbolic(_) => None,
    }
}

/// OCR backend that runs the PP-OCRv5 detection and recognition models.
pub struct PaddleOcrEngine {
    detector: Model,
    recognizer: Model,
    dictionary: Vec<String>,
    detection: DetectionParams,
}

impl std::fmt::Debug for PaddleOcrEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaddleOcrEngine")
            .field("dictionary_len", &self.dictionary.len())
            .field("detection", &self.detection)
            .finish_non_exhaustive()
    }
}

impl PaddleOcrEngine {
    /// Creates an engine from the model and dictionary files.
    ///
    /// Verify the files against the model manifest first; this function only
    /// checks that they parse and fit together.
    ///
    /// # Errors
    ///
    /// Returns [`ModelLoadError`] if a model does not parse, needs an
    /// operator that this build does not include, or the dictionary size does
    /// not match the recognition model's output.
    pub fn from_model_bytes(
        detection: Vec<u8>,
        recognition: Vec<u8>,
        dictionary: &str,
    ) -> Result<Self, ModelLoadError> {
        let dictionary = parse_dictionary(dictionary)?;
        let options = model_options();
        let detector = options
            .load(detection)
            .map_err(|e| ModelLoadError::Detection(e.to_string()))?;
        let recognizer = options
            .load(recognition)
            .map_err(|e| ModelLoadError::Recognition(e.to_string()))?;
        // Classes: the CTC blank, the dictionary entries and a space.
        let expected = dictionary.len().saturating_add(2);
        if let Some(classes) = output_classes(&recognizer)
            && classes != expected
        {
            return Err(ModelLoadError::Dictionary(format!(
                "the model has {classes} classes; the dictionary needs {expected}"
            )));
        }
        Ok(Self {
            detector,
            recognizer,
            dictionary,
            detection: DetectionParams::default(),
        })
    }

    /// Replaces the detection settings.
    #[must_use]
    pub const fn with_detection_params(mut self, params: DetectionParams) -> Self {
        self.detection = params;
        self
    }
}

impl OcrEngine for PaddleOcrEngine {
    fn recognize(
        &mut self,
        image: &ImageView<'_>,
        options: &OcrOptions,
        cancel: &CancellationToken,
    ) -> Result<OcrResult, ScannerError> {
        cancel.check()?;
        let rgb = image.to_rgb();
        let src = Rgb::new(&rgb).ok_or(ScannerError::UnsupportedFormat)?;
        let regions = detection::detect(&self.detector, &src, &self.detection)?;
        cancel.check()?;
        let romanian = options.languages.contains(&Language::Romanian);
        let lines = recognition::recognize(
            &self.recognizer,
            &src,
            &regions,
            &self.dictionary,
            romanian,
            cancel,
        )?;
        cancel.check()?;
        Ok(layout::build_result(lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_has_one_entry_per_line() {
        assert_eq!(parse_dictionary("a\nb\r\nș\n").unwrap(), ["a", "b", "ș"]);
        assert_eq!(parse_dictionary("a\nb").unwrap(), ["a", "b"]);
        assert!(parse_dictionary("").is_err());
        assert!(parse_dictionary("a\n\nb\n").is_err());
    }

    #[test]
    fn rejects_bytes_that_are_not_a_model() {
        let err =
            PaddleOcrEngine::from_model_bytes(vec![1, 2, 3], vec![4, 5, 6], "a\n").unwrap_err();
        assert!(matches!(err, ModelLoadError::Detection(_)), "{err}");
    }

    #[test]
    fn rejects_an_empty_dictionary_before_loading_models() {
        let err = PaddleOcrEngine::from_model_bytes(Vec::new(), Vec::new(), "\n").unwrap_err();
        assert!(matches!(err, ModelLoadError::Dictionary(_)), "{err}");
    }
}
