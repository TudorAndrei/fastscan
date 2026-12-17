use thiserror::Error;

/// Error returned by every fallible scanner operation.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScannerError {
    /// The image buffer does not match its declared dimensions or format.
    #[error("invalid image: {0}")]
    InvalidImage(ImageDefect),
    /// The pixel or file format is not supported by this operation.
    #[error("unsupported format")]
    UnsupportedFormat,
    /// The image exceeds the configured dimension or pixel limits.
    #[error("image too large: {width}x{height}")]
    ImageTooLarge {
        /// Image width in pixels.
        width: u32,
        /// Image height in pixels.
        height: u32,
    },
    /// The corners or transform parameters do not describe a valid shape.
    #[error("invalid geometry")]
    InvalidGeometry,
    /// No document boundary was found in the image.
    #[error("document not found")]
    DocumentNotFound,
    /// The perspective transform could not be computed.
    #[error("transformation failed")]
    TransformationFailed,
    /// An OCR model is required but has not been loaded.
    #[error("model not loaded")]
    ModelNotLoaded,
    /// Text recognition failed.
    #[error("ocr failed")]
    OcrFailed,
    /// Image decoding or encoding failed.
    #[error("encoding failed")]
    EncodingFailed,
    /// The PDF document could not be generated.
    #[error("pdf generation failed")]
    PdfGenerationFailed,
    /// An input PDF is malformed, encrypted, or has no pages.
    #[error("invalid pdf")]
    InvalidPdf,
    /// The options contradict each other or are out of range.
    #[error("invalid options: {0}")]
    InvalidOptions(&'static str),
    /// An operation needed more memory or time than its budget allows.
    #[error("resource limit exceeded")]
    ResourceLimitExceeded,
    /// The caller cancelled the operation.
    #[error("cancelled")]
    Cancelled,
}

/// Reason an image buffer failed validation.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImageDefect {
    /// Width or height is zero.
    #[error("zero width or height")]
    ZeroDimension,
    /// The row stride is shorter than one row of pixels.
    #[error("stride shorter than a row")]
    StrideTooSmall,
    /// The data buffer is shorter than `stride * height`.
    #[error("buffer shorter than the declared size")]
    BufferTooSmall,
    /// The declared size does not fit in memory addresses.
    #[error("declared size overflows")]
    SizeOverflow,
}

impl From<ImageDefect> for ScannerError {
    fn from(defect: ImageDefect) -> Self {
        Self::InvalidImage(defect)
    }
}
