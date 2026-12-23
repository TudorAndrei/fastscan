use scanner_core::{
    DocumentCandidate, ENGINE_VERSION, ImageBuffer, ImageView, Limits, Quadrilateral, ScannerError,
};
use scanner_enhance::EnhancementOptions;
use scanner_extract::{Classification, PageSize, ReceiptData};
use scanner_geometry::{Dewarp, DewarpReport, RectifyOptions, Rotation};
use scanner_ocr::OcrResult;
use scanner_pdf::{PageRange, PdfOptions, PdfPage, PdfPassword, SearchablePage};
use scanner_quality::{CaptureThresholds, QualityOptions, ScanQuality};
use scanner_vision::DetectionOptions;

/// Engine-wide configuration.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct ScannerConfig {
    /// Input size limits.
    pub limits: Limits,
    /// Document detection tuning.
    pub detection: DetectionOptions,
    /// Quality thresholds.
    pub quality: QualityOptions,
    /// Automatic-capture thresholds.
    pub capture: CaptureThresholds,
}

/// Options for [`ScannerEngine::scan`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct ScanOptions {
    /// Document corners; `None` runs detection and uses the best candidate.
    pub corners: Option<Quadrilateral>,
    /// Perspective-correction options.
    pub rectify: RectifyOptions,
    /// Curved book page correction; off by default.
    pub dewarp: Dewarp,
    /// Rotation applied after rectification.
    pub rotation: Rotation,
    /// Enhancement applied last.
    pub enhancement: EnhancementOptions,
}

/// A processed page plus the parameters needed to reprocess it from the original.
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedPage {
    /// Corners used for rectification, in original-image pixels.
    pub corners: Quadrilateral,
    /// Rotation applied.
    pub rotation: Rotation,
    /// Whether the curved page correction ran, and the measured curvature.
    pub dewarp: DewarpReport,
    /// Enhancement applied.
    pub enhancement: EnhancementOptions,
    /// The processed page image.
    pub image: ImageBuffer,
    /// Engine version that produced `image`.
    pub engine_version: &'static str,
}

/// High-level entry point to the scanning pipeline.
///
/// Every method validates its input against the configured [`Limits`] and
/// returns typed errors; none of them panic on bad input.
#[derive(Debug, Clone, Default)]
pub struct ScannerEngine {
    config: ScannerConfig,
}

impl ScannerEngine {
    /// Creates an engine.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ResourceLimitExceeded`] if a limit or
    /// analysis size is zero.
    pub const fn new(config: ScannerConfig) -> Result<Self, ScannerError> {
        if config.limits.max_dimension == 0
            || config.limits.max_pixels == 0
            || config.detection.analysis_size == 0
            || config.quality.analysis_size == 0
        {
            return Err(ScannerError::ResourceLimitExceeded);
        }
        Ok(Self { config })
    }

    /// Returns the configuration.
    #[must_use]
    pub const fn config(&self) -> &ScannerConfig {
        &self.config
    }

    /// Finds document candidates in `image`, best first.
    ///
    /// Corners are found on a downscaled frame. Use this for live preview
    /// frames and [`ScannerEngine::detect_photo`] for still photos.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ImageTooLarge`] if `image` exceeds the limits.
    pub fn detect(&self, image: &ImageView<'_>) -> Result<Vec<DocumentCandidate>, ScannerError> {
        self.config.limits.check(image)?;
        scanner_vision::detect(image, &self.config.detection)
    }

    /// Finds document candidates in a still photo, best first, and refines
    /// their corners against the full-resolution image.
    ///
    /// See [`scanner_vision::detect_photo`].
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ImageTooLarge`] if `image` exceeds the limits.
    pub fn detect_photo(
        &self,
        image: &ImageView<'_>,
    ) -> Result<Vec<DocumentCandidate>, ScannerError> {
        self.config.limits.check(image)?;
        scanner_vision::detect_photo(image, &self.config.detection)
    }

    /// Measures blur, glare and exposure of `image`.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ImageTooLarge`] if `image` exceeds the limits.
    pub fn assess_quality(&self, image: &ImageView<'_>) -> Result<ScanQuality, ScannerError> {
        self.config.limits.check(image)?;
        scanner_quality::assess(image, &self.config.quality)
    }

    /// Warps the region inside `corners` to a flat page.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::InvalidGeometry`] for bad corners and
    /// [`ScannerError::ImageTooLarge`] if input or output exceed the limits.
    pub fn rectify(
        &self,
        image: &ImageView<'_>,
        corners: &Quadrilateral,
        options: &RectifyOptions,
    ) -> Result<ImageBuffer, ScannerError> {
        scanner_geometry::rectify(*image, corners, options, &self.config.limits)
    }

    /// Warps the page inside `corners` to a flat image and corrects a
    /// curved book page as `dewarp` asks.
    ///
    /// See [`scanner_geometry::rectify_page`].
    ///
    /// # Errors
    ///
    /// The errors of [`ScannerEngine::rectify`].
    pub fn rectify_page(
        &self,
        image: &ImageView<'_>,
        corners: &Quadrilateral,
        options: &RectifyOptions,
        dewarp: Dewarp,
    ) -> Result<(ImageBuffer, DewarpReport), ScannerError> {
        scanner_geometry::rectify_page(*image, corners, options, dewarp, &self.config.limits)
    }

    /// Applies an enhancement preset to `image`.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ImageTooLarge`] if `image` exceeds the limits.
    pub fn enhance(
        &self,
        image: &ImageView<'_>,
        options: &EnhancementOptions,
    ) -> Result<ImageBuffer, ScannerError> {
        self.config.limits.check(image)?;
        scanner_enhance::enhance(image, options)
    }

    /// Runs the full pipeline on one photo: detect and refine the corners
    /// (when no corners are given), rectify (correcting a curved page when
    /// `options.dewarp` asks), rotate and enhance.
    ///
    /// # Errors
    ///
    /// - [`ScannerError::DocumentNotFound`] if no corners were given and none were detected.
    /// - Any error from the single stages.
    pub fn scan(
        &self,
        image: &ImageView<'_>,
        options: &ScanOptions,
    ) -> Result<ScannedPage, ScannerError> {
        self.config.limits.check(image)?;
        let corners = match options.corners {
            Some(corners) => corners,
            None => self
                .detect_photo(image)?
                .first()
                .map(|c| c.corners)
                .ok_or(ScannerError::DocumentNotFound)?,
        };
        let (flat, dewarp) =
            self.rectify_page(image, &corners, &options.rectify, options.dewarp)?;
        Self::finish_page(options, corners, flat, dewarp)
    }

    /// Applies a UVDoc grid to the selected crop before rotation and enhancement.
    /// The caller can reuse a saved grid without access to the model.
    ///
    /// # Errors
    ///
    /// Rejects missing corners, invalid grids and images outside the engine limits.
    pub fn scan_uvdoc(
        &self,
        image: &ImageView<'_>,
        options: &ScanOptions,
        grid: &[f32],
    ) -> Result<ScannedPage, ScannerError> {
        self.config.limits.check(image)?;
        let corners = options.corners.ok_or(ScannerError::DocumentNotFound)?;
        let flat = scanner_geometry::rectify_uvdoc(
            *image,
            &corners,
            &options.rectify,
            grid,
            &self.config.limits,
        )?;
        // UVDoc provides coordinates, without the cylinder model's bend estimate.
        Self::finish_page(
            options,
            corners,
            flat,
            DewarpReport {
                applied: true,
                curvature: 0.0,
            },
        )
    }

    fn finish_page(
        options: &ScanOptions,
        corners: Quadrilateral,
        flat: ImageBuffer,
        dewarp: DewarpReport,
    ) -> Result<ScannedPage, ScannerError> {
        let turned = match options.rotation {
            Rotation::None => flat,
            rotation => scanner_geometry::rotate(flat.view(), rotation)?,
        };
        let image = scanner_enhance::enhance(&turned.view(), &options.enhancement)?;
        Ok(ScannedPage {
            corners,
            rotation: options.rotation,
            dewarp,
            enhancement: options.enhancement,
            image,
            engine_version: ENGINE_VERSION,
        })
    }

    /// Decodes an encoded photo (JPEG, PNG or WebP) within the configured limits.
    ///
    /// # Errors
    ///
    /// See [`scanner_codecs::decode`].
    pub fn decode(&self, bytes: &[u8]) -> Result<ImageBuffer, ScannerError> {
        scanner_codecs::decode(bytes, &self.config.limits)
    }

    /// Writes a PDF with one page per entry in `pages`.
    ///
    /// # Errors
    ///
    /// See [`scanner_pdf::write_pdf`].
    pub fn export_pdf(
        &self,
        pages: &[PdfPage<'_>],
        options: &PdfOptions,
    ) -> Result<Vec<u8>, ScannerError> {
        scanner_pdf::write_pdf(pages, options)
    }

    /// Writes a PDF with an invisible OCR text layer on the pages that have
    /// an OCR result; the other pages stay image-only.
    ///
    /// # Errors
    ///
    /// See [`scanner_pdf::write_searchable_pdf`].
    pub fn export_searchable_pdf(
        &self,
        pages: &[SearchablePage<'_>],
        options: &PdfOptions,
    ) -> Result<Vec<u8>, ScannerError> {
        scanner_pdf::write_searchable_pdf(pages, options)
    }

    /// Merges PDFs into one, in order.
    ///
    /// # Errors
    ///
    /// See [`scanner_pdf::merge_pdfs`].
    pub fn merge_pdfs(&self, inputs: &[&[u8]]) -> Result<Vec<u8>, ScannerError> {
        scanner_pdf::merge_pdfs(inputs)
    }

    /// Splits a PDF into one document per page range.
    ///
    /// # Errors
    ///
    /// See [`scanner_pdf::split_pdf`].
    pub fn split_pdf(
        &self,
        pdf: &[u8],
        ranges: &[PageRange],
    ) -> Result<Vec<Vec<u8>>, ScannerError> {
        scanner_pdf::split_pdf(pdf, ranges)
    }

    /// Classifies a document from the OCR results of its pages.
    ///
    /// `first_page` is the size of the first page in pixels, if known.
    /// See [`scanner_extract::classify`].
    #[must_use]
    pub fn classify(&self, pages: &[OcrResult], first_page: Option<PageSize>) -> Classification {
        scanner_extract::classify(pages, first_page)
    }

    /// Reads receipt fields from the OCR results of a receipt's pages, in order.
    ///
    /// See [`scanner_extract::extract_receipt_pages`].
    #[must_use]
    pub fn extract_receipt(&self, pages: &[OcrResult]) -> ReceiptData {
        scanner_extract::extract_receipt_pages(pages)
    }

    /// Encrypts an existing PDF with AES-256.
    ///
    /// # Errors
    ///
    /// See [`scanner_pdf::protect_pdf`].
    pub fn protect_pdf(&self, pdf: &[u8], password: &PdfPassword) -> Result<Vec<u8>, ScannerError> {
        scanner_pdf::protect_pdf(pdf, password)
    }
}
