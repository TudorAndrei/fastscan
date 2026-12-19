//! WebAssembly bindings for text recognition and optional UVDoc inference.
//!
//! This module is separate from `scanner-wasm`: the scanner module stays
//! small, the app loads this one on demand, and it runs in a separate
//! Web Worker, so a long recognition job does not block live detection.
//!
//! The model files are not part of the module. The caller verifies them
//! against the model manifest and passes their bytes to [`OcrEngine::new`].
//! Every method is synchronous.

mod uvdoc;

use scanner_core::{Limits, ScannerError};
use scanner_ocr::{CancellationToken, OcrEngine as _, OcrOptions};
use scanner_ocr_paddle::PaddleOcrEngine;
use serde::Serialize;
pub use uvdoc::predict_uvdoc;
use wasm_bindgen::prelude::*;

fn js_error(err: &ScannerError) -> JsError {
    JsError::new(&err.to_string())
}

/// The OCR engine with its models loaded.
#[wasm_bindgen]
#[derive(Debug)]
pub struct OcrEngine {
    engine: PaddleOcrEngine,
    limits: Limits,
}

#[wasm_bindgen]
impl OcrEngine {
    /// Loads the detection and recognition models and the dictionary.
    ///
    /// # Errors
    ///
    /// Throws if a model does not load or the dictionary does not fit the
    /// recognition model.
    #[wasm_bindgen(constructor)]
    pub fn new(
        detection: Vec<u8>,
        recognition: Vec<u8>,
        dictionary: &str,
    ) -> Result<Self, JsError> {
        let engine = PaddleOcrEngine::from_model_bytes(detection, recognition, dictionary)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(Self {
            engine,
            limits: Limits::default(),
        })
    }

    /// Returns the engine version stored with each result.
    #[wasm_bindgen(getter, js_name = engineVersion)]
    #[must_use]
    pub fn engine_version() -> String {
        scanner_core::ENGINE_VERSION.to_owned()
    }

    /// Recognizes the text in an encoded JPEG, PNG or WebP page.
    ///
    /// `options` is a partial `OcrOptions` object (`{ languages: ["romanian"] }`)
    /// or `undefined`. Returns an `OcrResult` object; boxes are in page pixels.
    ///
    /// # Errors
    ///
    /// Throws if the image does not decode, is larger than the limits, or
    /// recognition fails.
    pub fn recognize(&mut self, encoded: &[u8], options: JsValue) -> Result<JsValue, JsError> {
        let options: OcrOptions = if options.is_undefined() || options.is_null() {
            OcrOptions::default()
        } else {
            serde_wasm_bindgen::from_value(options)
                .map_err(|e| JsError::new(&format!("invalid options: {e}")))?
        };
        let image = scanner_codecs::decode(encoded, &self.limits).map_err(|e| js_error(&e))?;
        // The worker cannot receive a cancel message while this call runs;
        // the app cancels a job by terminating the worker.
        let result = self
            .engine
            .recognize(&image.view(), &options, &CancellationToken::new())
            .map_err(|e| js_error(&e))?;
        let serializer = serde_wasm_bindgen::Serializer::json_compatible();
        result
            .serialize(&serializer)
            .map_err(|e| JsError::new(&e.to_string()))
    }
}
