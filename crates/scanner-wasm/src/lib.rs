//! WebAssembly bindings for the scanner engine.
//!
//! This is the only crate that depends on browser bindings. Options and
//! results cross the boundary as plain JS objects (camelCase keys); pixel
//! data crosses as `Uint8Array`. Every method is synchronous; run it in a
//! Web Worker so the UI thread stays responsive.

mod raster;

use js_sys::Uint8Array;
use scanner_engine::codecs::EncodeFormat;
use scanner_engine::core::num::{f64_to_u64, u32_to_f32};
use scanner_engine::core::{
    DocumentCandidate, ImageView, PixelFormat, Quadrilateral, ScannerError,
};
use scanner_engine::enhance::EnhancementOptions;
use scanner_engine::extract::PageSize;
use scanner_engine::geometry::{DewarpReport, RectifyOptions, Rotation};
use scanner_engine::ocr::OcrResult;
use scanner_engine::pdf::{PageRange, PdfOptions, PdfPage, PdfPassword, SearchablePage};
use scanner_engine::quality::{
    AutoCapture, CaptureDecision, CaptureRegion, FrameObservation, ScanQuality,
};
use scanner_engine::vision::CornerSmoother;
use scanner_engine::{ScanOptions, ScannerConfig, ScannerEngine};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

pub use raster::RasterImage;
/// `initThreadPool(n)` in JS: starts `n` Web Workers for the rayon pool. Only the threaded
/// build (`+atomics`) has it; call it once, after the module is initialized.
#[cfg(all(target_arch = "wasm32", target_feature = "atomics"))]
pub use wasm_bindgen_rayon::init_thread_pool;

/// Corner jump, as a fraction of the frame diagonal, that restarts smoothing.
const SMOOTHER_RESET_FRACTION: f32 = 0.08;

fn js_error(err: &ScannerError) -> JsError {
    JsError::new(&err.to_string())
}

fn from_js<T: DeserializeOwned + Default>(value: JsValue) -> Result<T, JsError> {
    if value.is_undefined() || value.is_null() {
        return Ok(T::default());
    }
    serde_wasm_bindgen::from_value(value)
        .map_err(|e| JsError::new(&format!("invalid options: {e}")))
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    value
        .serialize(&serializer)
        .map_err(|e| JsError::new(&e.to_string()))
}

fn rgba_view(width: u32, height: u32, rgba: &[u8]) -> Result<ImageView<'_>, JsError> {
    ImageView::try_new(width, height, PixelFormat::Rgba8, rgba).map_err(|e| js_error(&e.into()))
}

/// Result of [`Scanner::analyze_frame`].
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FrameAnalysis {
    candidates: Vec<DocumentCandidate>,
    /// Best candidate's corners after temporal smoothing.
    corners: Option<Quadrilateral>,
    quality: ScanQuality,
    decision: CaptureDecision,
}

/// Result of [`Scanner::scan`].
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanSummary {
    corners: Quadrilateral,
    rotation: Rotation,
    /// Whether the curved page correction ran, and the measured curvature.
    dewarp: DewarpReport,
    enhancement: EnhancementOptions,
    width: u32,
    height: u32,
    engine_version: &'static str,
}

/// The scanner engine plus live-capture state for one camera session.
#[wasm_bindgen]
#[derive(Debug)]
pub struct Scanner {
    engine: ScannerEngine,
    capture: AutoCapture,
    smoother: CornerSmoother,
}

#[wasm_bindgen]
impl Scanner {
    /// Creates a scanner. `config` is a partial `ScannerConfig` object or `undefined`.
    ///
    /// # Errors
    ///
    /// Throws if the config is malformed or has zero limits.
    #[wasm_bindgen(constructor)]
    pub fn new(config: JsValue) -> Result<Self, JsError> {
        let config: ScannerConfig = from_js(config)?;
        let capture = AutoCapture::new(config.capture);
        let engine = ScannerEngine::new(config).map_err(|e| js_error(&e))?;
        Ok(Self {
            engine,
            capture,
            smoother: CornerSmoother::new(CornerSmoother::DEFAULT_ALPHA, 0.0),
        })
    }

    /// Returns the engine version stored with each page.
    #[wasm_bindgen(getter, js_name = engineVersion)]
    #[must_use]
    pub fn engine_version() -> String {
        scanner_engine::core::ENGINE_VERSION.to_owned()
    }

    /// Finds document candidates in an RGBA frame, best first.
    ///
    /// # Errors
    ///
    /// Throws if the buffer does not match the dimensions.
    pub fn detect(&self, width: u32, height: u32, rgba: &[u8]) -> Result<JsValue, JsError> {
        let found = self
            .engine
            .detect(&rgba_view(width, height, rgba)?)
            .map_err(|e| js_error(&e))?;
        to_js(&found)
    }

    /// Finds document candidates in a decoded photo, best first, with
    /// corners refined at full resolution and given in photo pixels.
    ///
    /// # Errors
    ///
    /// Throws if the photo exceeds the configured limits.
    #[wasm_bindgen(js_name = detectPhoto)]
    pub fn detect_photo(&self, image: &RasterImage) -> Result<JsValue, JsError> {
        let found = self
            .engine
            .detect_photo(&image.view())
            .map_err(|e| js_error(&e))?;
        to_js(&found)
    }

    /// Returns left and right book pages, or null when no binding is visible.
    ///
    /// # Errors
    ///
    /// Returns an error if image analysis or result serialization fails.
    #[wasm_bindgen(js_name = detectBook)]
    pub fn detect_book(&self, image: &RasterImage) -> Result<JsValue, JsError> {
        let pages = scanner_engine::vision::detect_book(&image.view()).map_err(|e| js_error(&e))?;
        to_js(&pages)
    }

    /// Measures blur, glare and exposure of an RGBA frame.
    ///
    /// # Errors
    ///
    /// Throws if the buffer does not match the dimensions.
    #[wasm_bindgen(js_name = assessQuality)]
    pub fn assess_quality(&self, width: u32, height: u32, rgba: &[u8]) -> Result<JsValue, JsError> {
        let quality = self
            .engine
            .assess_quality(&rgba_view(width, height, rgba)?)
            .map_err(|e| js_error(&e))?;
        to_js(&quality)
    }

    /// Runs detection, quality checks, smoothing and auto-capture on one live frame.
    ///
    /// `timestamp_ms` is a monotonic time such as `performance.now()`.
    /// Returns `{ candidates, corners, quality, decision }`.
    ///
    /// # Errors
    ///
    /// Throws if the buffer does not match the dimensions.
    #[wasm_bindgen(js_name = analyzeFrame)]
    pub fn analyze_frame(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        timestamp_ms: f64,
    ) -> Result<JsValue, JsError> {
        let view = rgba_view(width, height, rgba)?;
        let candidates = self.engine.detect(&view).map_err(|e| js_error(&e))?;
        let quality = self
            .engine
            .assess_quality(&view)
            .map_err(|e| js_error(&e))?;
        let diagonal = u32_to_f32(width).hypot(u32_to_f32(height));
        self.smoother = CornerSmoother::new(
            CornerSmoother::DEFAULT_ALPHA,
            diagonal * SMOOTHER_RESET_FRACTION,
        )
        .with_state(self.smoother.current());
        let corners = candidates
            .first()
            .map(|best| self.smoother.update(best.corners));
        if corners.is_none() {
            self.smoother.reset();
        }
        let observation = FrameObservation {
            timestamp_ms: f64_to_u64(timestamp_ms),
            frame_width: width,
            frame_height: height,
            candidate: candidates.first(),
            quality: &quality,
        };
        let decision = self
            .capture
            .observe_preview(&observation, &view)
            .map_err(|e| js_error(&e))?;
        // An interior text block is not a crop when the preview accepted a partial page.
        let full_frame = self.capture.preview_report().region == Some(CaptureRegion::FullFrame);
        let corners = if full_frame { None } else { corners };
        to_js(&FrameAnalysis {
            candidates,
            corners,
            quality,
            decision,
        })
    }

    /// Keeps the last preview as the reference after a manual photo.
    #[wasm_bindgen(js_name = markCaptured)]
    pub fn mark_captured(&mut self, timestamp_ms: f64) {
        self.capture.mark_captured(f64_to_u64(timestamp_ms));
        self.smoother.reset();
    }

    /// Clears auto-capture and smoothing state for a new session or a retake.
    #[wasm_bindgen(js_name = resetCapture)]
    pub fn reset_capture(&mut self) {
        self.capture.reset();
        self.smoother.reset();
    }

    /// Decodes a JPEG, PNG or WebP photo, applying EXIF orientation.
    ///
    /// # Errors
    ///
    /// Throws for unsupported, corrupt, or oversized images.
    pub fn decode(&self, bytes: &[u8]) -> Result<RasterImage, JsError> {
        self.engine
            .decode(bytes)
            .map(RasterImage::from)
            .map_err(|e| js_error(&e))
    }

    /// Warps the region inside `corners` to a flat page.
    ///
    /// # Errors
    ///
    /// Throws for invalid corners or options.
    pub fn rectify(
        &self,
        image: &RasterImage,
        corners: JsValue,
        options: JsValue,
    ) -> Result<RasterImage, JsError> {
        let corners: Quadrilateral = serde_wasm_bindgen::from_value(corners)
            .map_err(|e| JsError::new(&format!("invalid corners: {e}")))?;
        let options: RectifyOptions = from_js(options)?;
        self.engine
            .rectify(&image.view(), &corners, &options)
            .map(RasterImage::from)
            .map_err(|e| js_error(&e))
    }

    /// Applies an enhancement preset.
    ///
    /// # Errors
    ///
    /// Throws for invalid options.
    pub fn enhance(&self, image: &RasterImage, options: JsValue) -> Result<RasterImage, JsError> {
        let options: EnhancementOptions = from_js(options)?;
        self.engine
            .enhance(&image.view(), &options)
            .map(RasterImage::from)
            .map_err(|e| js_error(&e))
    }

    /// Samples a selected crop for the separate UVDoc inference worker.
    ///
    /// # Errors
    ///
    /// Throws for invalid corners or image geometry.
    #[wasm_bindgen(js_name = uvdocInput)]
    pub fn uvdoc_input(&self, image: &RasterImage, corners: JsValue) -> Result<Vec<f32>, JsError> {
        let corners: Quadrilateral = serde_wasm_bindgen::from_value(corners)
            .map_err(|e| JsError::new(&format!("invalid corners: {e}")))?;
        self.engine
            .config()
            .limits
            .check(&image.view())
            .map_err(|e| js_error(&e))?;
        scanner_engine::geometry::uvdoc_input(image.view(), &corners).map_err(|e| js_error(&e))
    }

    /// Applies the saved grid, rotation and filters to a page.
    ///
    /// # Errors
    ///
    /// Throws when the crop or grid is invalid or the output exceeds memory limits.
    #[wasm_bindgen(js_name = scanUvdoc)]
    pub fn scan_uvdoc(
        &self,
        image: &RasterImage,
        options: JsValue,
        grid: &[f32],
    ) -> Result<ScanOutput, JsError> {
        let page = self
            .engine
            .scan_uvdoc(&image.view(), &from_js(options)?, grid)
            .map_err(|e| js_error(&e))?;
        ScanOutput::from_page(page)
    }

    /// Runs the full pipeline on a decoded photo.
    ///
    /// `options.dewarp` (`"off"`, `"auto"` or `"on"`) turns on curved book
    /// page correction. Returns the processed page and its metadata, which
    /// includes `dewarp: { applied, curvature }`.
    ///
    /// # Errors
    ///
    /// Throws `document not found` when no corners are given and none are detected.
    pub fn scan(&self, image: &RasterImage, options: JsValue) -> Result<ScanOutput, JsError> {
        let options: ScanOptions = from_js(options)?;
        let page = self
            .engine
            .scan(&image.view(), &options)
            .map_err(|e| js_error(&e))?;
        ScanOutput::from_page(page)
    }

    /// Encodes an image; `format` is `{ type: "jpeg", quality }`, `{ type: "png" }` or `{ type: "webpLossless" }`.
    ///
    /// # Errors
    ///
    /// Throws if encoding fails.
    pub fn encode(&self, image: &RasterImage, format: JsValue) -> Result<Vec<u8>, JsError> {
        let format: EncodeFormat = from_js(format)?;
        scanner_engine::codecs::encode(&image.view(), format).map_err(|e| js_error(&e))
    }

    /// Shrinks an image so its longer side is at most `max_side`, keeping the aspect ratio.
    ///
    /// # Errors
    ///
    /// Throws if the conversion fails.
    pub fn thumbnail(&self, image: &RasterImage, max_side: u32) -> Result<RasterImage, JsError> {
        scanner_engine::codecs::thumbnail(&image.view(), max_side)
            .map(RasterImage::from)
            .map_err(|e| js_error(&e))
    }

    /// Builds a PDF from encoded page images (JPEG pages are embedded without re-encoding).
    ///
    /// # Errors
    ///
    /// Throws if `pages` is empty or a page cannot be read.
    #[wasm_bindgen(js_name = generatePdf)]
    pub fn generate_pdf(
        &self,
        pages: Vec<Uint8Array>,
        options: JsValue,
    ) -> Result<Vec<u8>, JsError> {
        let options: PdfOptions = from_js(options)?;
        let buffers: Vec<Vec<u8>> = pages.into_iter().map(|page| page.to_vec()).collect();
        let pages: Vec<PdfPage<'_>> = buffers.iter().map(|b| PdfPage::Encoded(b)).collect();
        self.engine
            .export_pdf(&pages, &options)
            .map_err(|e| js_error(&e))
    }

    /// Builds a PDF with an invisible OCR text layer. `ocr` has one
    /// `OcrResult` (in pixels of the page image) or `null` per page; pages
    /// without a result stay image-only.
    ///
    /// # Errors
    ///
    /// Throws if `pages` is empty, `ocr` has a different length, or a page cannot be read.
    #[wasm_bindgen(js_name = generateSearchablePdf)]
    pub fn generate_searchable_pdf(
        &self,
        pages: Vec<Uint8Array>,
        ocr: JsValue,
        options: JsValue,
    ) -> Result<Vec<u8>, JsError> {
        let options: PdfOptions = from_js(options)?;
        let ocr: Vec<Option<OcrResult>> = from_js(ocr)?;
        if !ocr.is_empty() && ocr.len() != pages.len() {
            return Err(JsError::new("ocr must have one entry per page"));
        }
        let buffers: Vec<Vec<u8>> = pages.into_iter().map(|page| page.to_vec()).collect();
        let pages: Vec<SearchablePage<'_>> = buffers
            .iter()
            .enumerate()
            .map(|(index, bytes)| SearchablePage {
                image: PdfPage::Encoded(bytes),
                ocr: ocr.get(index).and_then(Option::as_ref),
            })
            .collect();
        self.engine
            .export_searchable_pdf(&pages, &options)
            .map_err(|e| js_error(&e))
    }

    /// Merges PDF files into one, in order.
    ///
    /// # Errors
    ///
    /// Throws if a file is not a valid, unencrypted PDF.
    #[wasm_bindgen(js_name = mergePdfs)]
    pub fn merge_pdfs(&self, pdfs: Vec<Uint8Array>) -> Result<Vec<u8>, JsError> {
        let buffers: Vec<Vec<u8>> = pdfs.into_iter().map(|pdf| pdf.to_vec()).collect();
        let inputs: Vec<&[u8]> = buffers.iter().map(Vec::as_slice).collect();
        self.engine.merge_pdfs(&inputs).map_err(|e| js_error(&e))
    }

    /// Splits a PDF; `ranges` is an array of `{ first, last }` page numbers
    /// counted from 1. Returns one PDF per range.
    ///
    /// # Errors
    ///
    /// Throws if the PDF is not valid or a range is out of bounds.
    #[wasm_bindgen(js_name = splitPdf)]
    pub fn split_pdf(&self, pdf: &[u8], ranges: JsValue) -> Result<Vec<Uint8Array>, JsError> {
        let ranges: Vec<PageRange> = from_js(ranges)?;
        let parts = self
            .engine
            .split_pdf(pdf, &ranges)
            .map_err(|e| js_error(&e))?;
        Ok(parts
            .iter()
            .map(|part| Uint8Array::from(part.as_slice()))
            .collect())
    }

    /// Encrypts a PDF with AES-256; `password` is `{ user, owner? }`.
    ///
    /// # Errors
    ///
    /// Throws if the PDF is not valid or the user password is empty.
    #[wasm_bindgen(js_name = protectPdf)]
    pub fn protect_pdf(&self, pdf: &[u8], password: JsValue) -> Result<Vec<u8>, JsError> {
        let password: PdfPassword = from_js(password)?;
        self.engine
            .protect_pdf(pdf, &password)
            .map_err(|e| js_error(&e))
    }

    /// Classifies a document from the OCR results of its pages, in order.
    /// `firstPage` is `{ width, height }` of the first page in pixels, or
    /// null. Returns `{ documentType, confidence, signals }`.
    ///
    /// # Errors
    ///
    /// Throws if `ocr` is not an array of OCR results.
    #[wasm_bindgen(js_name = classifyDocument)]
    pub fn classify_document(&self, ocr: JsValue, first_page: JsValue) -> Result<JsValue, JsError> {
        let ocr: Vec<OcrResult> = from_js(ocr)?;
        let first_page: Option<PageSize> = from_js(first_page)?;
        to_js(&self.engine.classify(&ocr, first_page))
    }

    /// Reads receipt fields from the OCR results of a receipt's pages, in
    /// order. Amounts are decimal strings (`"12.50"`), dates `yyyy-mm-dd`.
    ///
    /// # Errors
    ///
    /// Throws if `ocr` is not an array of OCR results.
    #[wasm_bindgen(js_name = extractReceipt)]
    pub fn extract_receipt(&self, ocr: JsValue) -> Result<JsValue, JsError> {
        let ocr: Vec<OcrResult> = from_js(ocr)?;
        to_js(&self.engine.extract_receipt(&ocr))
    }
}

/// A processed page and its metadata, returned by [`Scanner::scan`].
#[wasm_bindgen]
#[derive(Debug)]
pub struct ScanOutput {
    metadata: JsValue,
    image: RasterImage,
}

#[wasm_bindgen]
impl ScanOutput {
    /// Corners, rotation, curved page correction, enhancement, size and engine version of the page.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn metadata(&self) -> JsValue {
        self.metadata.clone()
    }

    /// Moves the processed page image out of this result.
    #[wasm_bindgen(js_name = takeImage)]
    #[must_use]
    pub fn take_image(self) -> RasterImage {
        self.image
    }
}

impl ScanOutput {
    fn from_page(page: scanner_engine::ScannedPage) -> Result<Self, JsError> {
        let summary = ScanSummary {
            corners: page.corners,
            rotation: page.rotation,
            dewarp: page.dewarp,
            enhancement: page.enhancement,
            width: page.image.width(),
            height: page.image.height(),
            engine_version: page.engine_version,
        };
        Ok(Self {
            metadata: to_js(&summary)?,
            image: RasterImage::from(page.image),
        })
    }
}
