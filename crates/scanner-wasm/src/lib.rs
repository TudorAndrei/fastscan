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
use scanner_engine::extract::{Classification, PageSize, ReceiptData};
use scanner_engine::geometry::{DewarpReport, Rotation};
use scanner_engine::ocr::OcrResult;
use scanner_engine::pdf::{PdfOptions, PdfPage, SearchablePage};
use scanner_engine::quality::{
    AutoCapture, CaptureDecision, CaptureRegion, FrameObservation, ScanQuality,
};
use scanner_engine::vision::CornerSmoother;
use scanner_engine::{ScanOptions, ScannerConfig, ScannerEngine};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tsify::{Ts, Tsify};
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

fn from_js<T: Tsify<JsType: Clone> + DeserializeOwned>(value: &Ts<T>) -> Result<T, JsError> {
    value
        .to_rust()
        .map_err(|e| JsError::new(&format!("invalid options: {e}")))
}

fn options<T: Tsify<JsType: Clone> + DeserializeOwned + Default>(
    value: Option<Ts<T>>,
) -> Result<T, JsError> {
    value.map_or_else(|| Ok(T::default()), |value| from_js(&value))
}

fn list_from_js<T: Tsify<JsType: Clone> + DeserializeOwned>(
    values: Vec<Ts<T>>,
) -> Result<Vec<T>, JsError> {
    values.into_iter().map(|value| from_js(&value)).collect()
}

fn list_to_js<T: Tsify + Serialize>(values: &[T]) -> Result<Vec<Ts<T>>, JsError> {
    values.iter().map(|value| Ok(value.into_ts()?)).collect()
}

fn rgba_view(width: u32, height: u32, rgba: &[u8]) -> Result<ImageView<'_>, JsError> {
    ImageView::try_new(width, height, PixelFormat::Rgba8, rgba).map_err(|e| js_error(&e.into()))
}

/// Result of [`Scanner::analyze_frame`].
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct FrameAnalysis {
    candidates: Vec<DocumentCandidate>,
    /// Best candidate's corners after temporal smoothing.
    corners: Option<Quadrilateral>,
    quality: ScanQuality,
    decision: CaptureDecision,
}

/// Result of [`Scanner::scan`].
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct ScanSummary {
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
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "undefined")] config: JsValue,
    ) -> Result<Self, JsError> {
        let config: ScannerConfig = if config.is_undefined() {
            ScannerConfig::default()
        } else {
            serde_wasm_bindgen::from_value(config)
                .map_err(|e| JsError::new(&format!("invalid options: {e}")))?
        };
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

    /// Finds document candidates in a decoded photo, best first, with
    /// corners refined at full resolution and given in photo pixels.
    ///
    /// # Errors
    ///
    /// Throws if the photo exceeds the configured limits.
    #[wasm_bindgen(js_name = detectPhoto)]
    pub fn detect_photo(&self, image: &RasterImage) -> Result<Vec<Ts<DocumentCandidate>>, JsError> {
        let found = self
            .engine
            .detect_photo(&image.view())
            .map_err(|e| js_error(&e))?;
        list_to_js(&found)
    }

    /// Returns left and right book pages, or null when no binding is visible.
    ///
    /// # Errors
    ///
    /// Returns an error if image analysis or result serialization fails.
    #[wasm_bindgen(js_name = detectBook)]
    pub fn detect_book(
        &self,
        image: &RasterImage,
    ) -> Result<Option<Vec<Ts<Quadrilateral>>>, JsError> {
        let pages = scanner_engine::vision::detect_book(&image.view()).map_err(|e| js_error(&e))?;
        pages.map(|pages| list_to_js(&pages)).transpose()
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
    ) -> Result<Ts<FrameAnalysis>, JsError> {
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
        Ok(FrameAnalysis {
            candidates,
            corners,
            quality,
            decision,
        }
        .into_ts()?)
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

    /// Samples a selected crop for the separate UVDoc inference worker.
    ///
    /// # Errors
    ///
    /// Throws for invalid corners or image geometry.
    #[wasm_bindgen(js_name = uvdocInput)]
    pub fn uvdoc_input(
        &self,
        image: &RasterImage,
        corners: &Ts<Quadrilateral>,
    ) -> Result<Vec<f32>, JsError> {
        let corners = from_js(corners)?;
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
        options: Option<Ts<ScanOptions>>,
        grid: &[f32],
    ) -> Result<ScanOutput, JsError> {
        let page = self
            .engine
            .scan_uvdoc(&image.view(), &self::options(options)?, grid)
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
    pub fn scan(
        &self,
        image: &RasterImage,
        options: Option<Ts<ScanOptions>>,
    ) -> Result<ScanOutput, JsError> {
        let options = self::options(options)?;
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
    pub fn encode(
        &self,
        image: &RasterImage,
        format: Option<Ts<EncodeFormat>>,
    ) -> Result<Vec<u8>, JsError> {
        let format = options(format)?;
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
        options: Option<Ts<PdfOptions>>,
    ) -> Result<Vec<u8>, JsError> {
        let options = self::options(options)?;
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
        #[wasm_bindgen(unchecked_param_type = "(OcrResult | null)[]")] ocr: Vec<JsValue>,
        options: Option<Ts<PdfOptions>>,
    ) -> Result<Vec<u8>, JsError> {
        let options = self::options(options)?;
        let ocr = ocr
            .into_iter()
            .map(|page| {
                (!page.is_null())
                    .then(|| from_js(&Ts::new_unchecked(page)))
                    .transpose()
            })
            .collect::<Result<Vec<Option<OcrResult>>, _>>()?;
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

    /// Classifies a document from the OCR results of its pages, in order.
    /// `firstPage` is `{ width, height }` of the first page in pixels, or
    /// null. Returns `{ documentType, confidence, signals }`.
    ///
    /// # Errors
    ///
    /// Throws if `ocr` is not an array of OCR results.
    #[wasm_bindgen(js_name = classifyDocument)]
    pub fn classify_document(
        &self,
        ocr: Vec<Ts<OcrResult>>,
        first_page: Option<Ts<PageSize>>,
    ) -> Result<Ts<Classification>, JsError> {
        let ocr = list_from_js(ocr)?;
        let first_page = first_page.map(|size| from_js(&size)).transpose()?;
        Ok(self.engine.classify(&ocr, first_page).into_ts()?)
    }

    /// Reads receipt fields from the OCR results of a receipt's pages, in
    /// order. Amounts are decimal strings (`"12.50"`), dates `yyyy-mm-dd`.
    ///
    /// # Errors
    ///
    /// Throws if `ocr` is not an array of OCR results.
    #[wasm_bindgen(js_name = extractReceipt)]
    pub fn extract_receipt(&self, ocr: Vec<Ts<OcrResult>>) -> Result<Ts<ReceiptData>, JsError> {
        let ocr = list_from_js(ocr)?;
        Ok(self.engine.extract_receipt(&ocr).into_ts()?)
    }
}

/// A processed page and its metadata, returned by [`Scanner::scan`].
#[wasm_bindgen]
#[derive(Debug)]
pub struct ScanOutput {
    metadata: Ts<ScanSummary>,
    image: RasterImage,
}

#[wasm_bindgen]
impl ScanOutput {
    /// Corners, rotation, curved page correction, enhancement, size and engine version of the page.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn metadata(&self) -> Ts<ScanSummary> {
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
            metadata: summary.into_ts()?,
            image: RasterImage::from(page.image),
        })
    }
}
