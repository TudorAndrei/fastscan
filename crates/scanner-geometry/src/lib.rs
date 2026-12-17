//! Perspective correction for scanned documents.
//!
//! [`Homography`] maps points between a detected document quadrilateral and
//! a rectangular output plane. [`rectify`] uses inverse mapping with
//! bilinear or bicubic interpolation to produce a flat page image.

mod homography;
mod page;
mod rectify;
mod rotate;
mod sampler;

pub use homography::Homography;
pub use page::{PageAspect, estimate_output_size};
pub use rectify::{Interpolation, RectifyOptions, rectify};
pub use rotate::{Rotation, rotate};
