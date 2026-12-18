//! Shared types for the document scanner engine.
//!
//! This crate holds the image buffer types, geometry primitives, the error
//! type, and the resource limits that every other scanner crate uses. It has
//! no platform-specific dependencies.

mod error;
pub mod filter;
mod geometry;
mod image;
mod limits;
pub mod num;
pub mod simd;

pub use error::{ImageDefect, ScannerError};
pub use geometry::{BoundingBox, DocumentCandidate, Point, Quadrilateral};
pub use image::{ImageBuffer, ImageView, PixelFormat, luma};
pub use limits::Limits;

/// Version of the processing engine, stored with each page for reprocessing.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
