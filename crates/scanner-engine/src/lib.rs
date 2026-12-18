//! The document scanning pipeline.
//!
//! [`ScannerEngine`] ties the scanner crates together: detection, quality
//! checks, perspective correction, enhancement, PDF export, and document
//! classification and receipt extraction from OCR results. It has no
//! platform dependencies; `scanner-wasm` and `scanner-cli` wrap it.
//!
//! # Examples
//!
//! ```
//! use scanner_core::{ImageBuffer, PixelFormat, Quadrilateral};
//! use scanner_engine::{ScanOptions, ScannerConfig, ScannerEngine};
//!
//! # fn main() -> Result<(), scanner_core::ScannerError> {
//! let engine = ScannerEngine::new(ScannerConfig::default())?;
//! let photo = ImageBuffer::filled(400, 300, PixelFormat::Rgb8, 200)?;
//! let options = ScanOptions {
//!     corners: Some(Quadrilateral::full_frame(400.0, 300.0)),
//!     ..ScanOptions::default()
//! };
//! let page = engine.scan(&photo.view(), &options)?;
//! assert_eq!(page.image.width(), 400);
//! # Ok(())
//! # }
//! ```

mod engine;

pub use engine::{ScanOptions, ScannedPage, ScannerConfig, ScannerEngine};

pub use scanner_codecs as codecs;
pub use scanner_core as core;
pub use scanner_enhance as enhance;
pub use scanner_extract as extract;
pub use scanner_geometry as geometry;
pub use scanner_ocr as ocr;
pub use scanner_pdf as pdf;
pub use scanner_quality as quality;
pub use scanner_vision as vision;
