//! Runs the engine on fixtures and measures its output.

use std::path::Path;
use std::time::Instant;

use image::GrayImage;
use image::imageops::{FilterType, resize};
use scanner_core::num::{f64_to_u64, u32_to_f32};
use scanner_core::{ImageBuffer, ImageView, PixelFormat, Quadrilateral, ScannerError};
use scanner_engine::enhance::{EnhanceMode, EnhancementOptions};
use scanner_engine::geometry::Dewarp;
use scanner_engine::quality::{AutoCapture, CaptureDecision, CaptureRegion, FrameObservation};
use scanner_engine::{ScanOptions, ScannerEngine};
use scanner_ocr::{CancellationToken, OcrEngine, OcrOptions};
use scanner_testkit::metrics::ssim;
use serde::Serialize;

use crate::fixture::{Clip, FixtureSet, Sample};
use crate::region::{aligned, corner_error, document_iou, iou, quad_from_pairs};
use crate::text::{cer, rows, wer};

/// Images are compared at most this many pixels, the size used by the
/// `DocUNet` benchmark (598,400 pixels); larger references are scaled down.
pub const SSIM_AREA: u32 = 598_400;

/// A captured page whose document-frame IoU is below this is a false capture.
pub const FALSE_CAPTURE_IOU: f64 = 0.9;

/// Heap measurement for the peak memory metric.
pub trait HeapProbe {
    /// Starts a measurement and returns the bytes allocated now.
    fn start(&self) -> usize;
    /// Highest number of bytes allocated since [`HeapProbe::start`].
    fn peak(&self) -> usize;
}

/// The measures of one sample. A measure is `None` when the sample has no
/// expected output for it, or when its step failed (see `error`).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleResult {
    /// Sample name.
    pub id: String,
    /// Dataset name.
    pub dataset: String,
    /// Document type.
    pub category: String,
    /// Whether detection found a page.
    pub detected: bool,
    /// IoU of the found and the true region in photo pixels.
    pub iou: Option<f64>,
    /// IoU in the page's own frame (SmartDoc measure).
    pub document_iou: Option<f64>,
    /// Largest corner distance over the photo diagonal.
    pub corner_error: Option<f64>,
    /// SSIM of the flattened page (no enhancement, curved correction off)
    /// against the reference, with the found corners.
    pub ssim: Option<f64>,
    /// As `ssim`, with curved page correction in auto mode.
    pub ssim_dewarp: Option<f64>,
    /// Whether auto mode applied the curved page correction.
    pub dewarp_applied: Option<bool>,
    /// As `ssim`, with the true corners: the rectification alone.
    pub ssim_true_corners: Option<f64>,
    /// Character error rate of OCR on the scanned page.
    pub cer: Option<f64>,
    /// Word error rate of OCR on the scanned page.
    pub wer: Option<f64>,
    /// Character error rate of OCR on the photo as taken.
    pub cer_photo: Option<f64>,
    /// Word error rate of OCR on the photo as taken.
    pub wer_photo: Option<f64>,
    /// Time of `detect_photo` and `scan` (auto enhancement), in milliseconds.
    pub latency_ms: Option<f64>,
    /// Peak heap of the same steps, in bytes.
    pub peak_bytes: Option<u64>,
    /// The first error, if a step failed.
    pub error: Option<String>,
}

/// The automatic capture measure of one clip.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipResult {
    /// Clip name.
    pub id: String,
    /// Frames analysed.
    pub frames: usize,
    /// Automatic captures.
    pub captures: usize,
    /// Captures whose page region was wrong (IoU below [`FALSE_CAPTURE_IOU`]).
    pub false_captures: usize,
    /// The first error, if a frame failed.
    pub error: Option<String>,
}

/// Why a step failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StepError {
    /// A file cannot be read.
    #[error("reading {path}: {source}")]
    Read {
        /// File path.
        path: String,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The engine failed.
    #[error(transparent)]
    Engine(#[from] ScannerError),
    /// An image has a size that cannot be compared.
    #[error("image size")]
    Size,
}

fn read(path: &Path) -> Result<Vec<u8>, StepError> {
    std::fs::read(path).map_err(|source| StepError::Read {
        path: path.display().to_string(),
        source,
    })
}

fn decode(engine: &ScannerEngine, path: &Path) -> Result<ImageBuffer, StepError> {
    Ok(engine.decode(&read(path)?)?)
}

/// `image` as a gray image of `width` x `height`.
fn gray_resized(image: &ImageView<'_>, width: u32, height: u32) -> Result<ImageBuffer, StepError> {
    let gray = image.to_gray();
    let source = GrayImage::from_raw(gray.width(), gray.height(), gray.into_data())
        .ok_or(StepError::Size)?;
    let scaled = if source.width() == width && source.height() == height {
        source
    } else {
        resize(&source, width, height, FilterType::Triangle)
    };
    ImageBuffer::try_new(width, height, PixelFormat::Gray8, scaled.into_raw())
        .map_err(|_| StepError::Size)
}

/// Size at which a page is compared with `reference`: the reference size,
/// scaled down to at most [`SSIM_AREA`] pixels.
fn comparison_size(reference: &ImageView<'_>) -> (u32, u32) {
    let (w, h) = (reference.width(), reference.height());
    let area = f64::from(w) * f64::from(h);
    let limit = f64::from(SSIM_AREA);
    if area <= limit {
        return (w, h);
    }
    let scale = (limit / area).sqrt();
    let side = |v: u32| {
        u32::try_from(f64_to_u64((f64::from(v) * scale).round()))
            .unwrap_or(1)
            .max(1)
    };
    (side(w), side(h))
}

/// SSIM of the luma of `page` against `reference`, both resized to the
/// reference size scaled down to at most [`SSIM_AREA`] pixels.
///
/// # Errors
///
/// [`StepError::Size`] if an image cannot be resized or compared.
pub fn compare(page: &ImageView<'_>, reference: &ImageView<'_>) -> Result<f64, StepError> {
    let (w, h) = comparison_size(reference);
    let a = gray_resized(page, w, h)?;
    let b = gray_resized(reference, w, h)?;
    ssim(&a.view(), &b.view()).ok_or(StepError::Size)
}

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn options(corners: Quadrilateral, mode: EnhanceMode, dewarp: Dewarp) -> ScanOptions {
    ScanOptions {
        corners: Some(corners),
        dewarp,
        enhancement: EnhancementOptions::new(mode),
        ..ScanOptions::default()
    }
}

/// Runs the engine (and OCR, when given) on one sample and measures the output.
///
/// The steps follow the app: `detect_photo`, then `scan` with the best
/// candidate in auto enhancement mode; that is the timed part. Without a
/// candidate the whole photo is the page. The other scans, for SSIM, are
/// not timed. For SSIM the found corners are renamed to match the true
/// corners first, so a page that lies rotated in the photo is compared
/// upright (rotation is a separate user step).
#[must_use]
pub fn evaluate_sample(
    engine: &ScannerEngine,
    set: &FixtureSet,
    sample: &Sample,
    ocr: Option<&mut dyn OcrEngine>,
    probe: Option<&dyn HeapProbe>,
) -> SampleResult {
    let mut result = SampleResult {
        id: sample.id.clone(),
        dataset: sample.dataset.clone(),
        category: sample.category.clone(),
        ..SampleResult::default()
    };
    if let Err(error) = measure(engine, set, sample, ocr, probe, &mut result) {
        result.error = Some(error.to_string());
    }
    result
}

fn measure(
    engine: &ScannerEngine,
    set: &FixtureSet,
    sample: &Sample,
    ocr: Option<&mut dyn OcrEngine>,
    probe: Option<&dyn HeapProbe>,
    result: &mut SampleResult,
) -> Result<(), StepError> {
    let photo = decode(engine, &set.path(&sample.photo))?;
    let view = photo.view();
    let (width, height) = (photo.width(), photo.height());
    let truth = sample.truth();

    let base = probe.map(HeapProbe::start);
    let start = Instant::now();
    let found = engine.detect_photo(&view)?.first().map(|c| c.corners);
    let corners =
        found.unwrap_or_else(|| Quadrilateral::full_frame(u32_to_f32(width), u32_to_f32(height)));
    let page = engine.scan(&view, &options(corners, EnhanceMode::Auto, Dewarp::Off))?;
    result.latency_ms = Some(milliseconds(start));
    if let (Some(probe), Some(base)) = (probe, base) {
        let peak = probe.peak().saturating_sub(base);
        result.peak_bytes = u64::try_from(peak).ok();
    }
    result.detected = found.is_some();

    if let Some(truth) = truth {
        let (page_w, page_h) = sample.page_size();
        let found = found.unwrap_or(corners);
        result.iou = Some(iou(&found, &truth));
        result.document_iou = document_iou(&found, &truth, page_w, page_h);
        result.corner_error = Some(corner_error(&found, &truth, width, height));
    }

    if let Some(reference) = &sample.reference {
        let reference = decode(engine, &set.path(reference))?;
        let upright = truth.map_or(corners, |truth| aligned(&corners, &truth));
        let flat = engine.scan(&view, &options(upright, EnhanceMode::Original, Dewarp::Off))?;
        result.ssim = Some(compare(&flat.image.view(), &reference.view())?);
        let curved = engine.scan(
            &view,
            &options(upright, EnhanceMode::Original, Dewarp::Auto),
        )?;
        result.ssim_dewarp = Some(compare(&curved.image.view(), &reference.view())?);
        result.dewarp_applied = Some(curved.dewarp.applied);
        if let Some(truth) = truth {
            let exact = engine.scan(&view, &options(truth, EnhanceMode::Original, Dewarp::Off))?;
            result.ssim_true_corners = Some(compare(&exact.image.view(), &reference.view())?);
        }
    }

    if let (Some(text), Some(ocr)) = (&sample.text, ocr) {
        let bytes = read(&set.path(text))?;
        let expected = String::from_utf8_lossy(&bytes);
        let token = CancellationToken::new();
        let options = OcrOptions::default();
        let on_page = ocr.recognize(&page.image.view(), &options, &token)?;
        let found = rows(&on_page);
        result.cer = cer(&found, &expected);
        result.wer = wer(&found, &expected);
        let on_photo = ocr.recognize(&view, &options, &token)?;
        let found = rows(&on_photo);
        result.cer_photo = cer(&found, &expected);
        result.wer_photo = wer(&found, &expected);
    }
    Ok(())
}

/// Plays a clip through the automatic capture, as the camera screen does
/// with preview frames, and checks the page region of every capture.
#[must_use]
pub fn evaluate_clip(engine: &ScannerEngine, set: &FixtureSet, clip: &Clip) -> ClipResult {
    let mut result = ClipResult {
        id: clip.id.clone(),
        ..ClipResult::default()
    };
    if let Err(error) = play(engine, set, clip, &mut result) {
        result.error = Some(error.to_string());
    }
    result
}

fn play(
    engine: &ScannerEngine,
    set: &FixtureSet,
    clip: &Clip,
    result: &mut ClipResult,
) -> Result<(), StepError> {
    let mut capture = AutoCapture::new(engine.config().capture);
    let [page_w, page_h] = clip.page_size.unwrap_or([2100.0, 2970.0]);
    let mut timestamp_ms = 0_u64;
    for frame in &clip.frames {
        let image = decode(engine, &set.path(&frame.photo))?;
        let view = image.view();
        let candidates = engine.detect(&view)?;
        let quality = engine.assess_quality(&view)?;
        let observation = FrameObservation {
            timestamp_ms,
            frame_width: image.width(),
            frame_height: image.height(),
            candidate: candidates.first(),
            quality: &quality,
        };
        let decision = capture.observe_preview(&observation, &view)?;
        result.frames = result.frames.saturating_add(1);
        if decision == CaptureDecision::Capture {
            result.captures = result.captures.saturating_add(1);
            let truth = quad_from_pairs(frame.corners);
            let crop = match capture.preview_report().region {
                Some(CaptureRegion::FullFrame) => Some(Quadrilateral::full_frame(
                    u32_to_f32(image.width()),
                    u32_to_f32(image.height()),
                )),
                Some(CaptureRegion::Outline) => candidates.first().map(|c| c.corners),
                None => None,
            };
            let wrong = crop.is_none_or(|corners| {
                document_iou(&corners, &truth, page_w, page_h)
                    .is_none_or(|score| score < FALSE_CAPTURE_IOU)
            });
            if wrong {
                result.false_captures = result.false_captures.saturating_add(1);
            }
        }
        timestamp_ms = timestamp_ms.saturating_add(clip.frame_interval_ms);
    }
    Ok(())
}
