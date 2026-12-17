//! Perspective correction for scanned documents.
//!
//! [`Homography`] maps points between a detected document quadrilateral and
//! a rectangular output plane. [`rectify`] uses inverse mapping with
//! bilinear or bicubic interpolation to produce a flat page image.
//! [`rectify_page`] also corrects a curved book page (see [`Dewarp`]).

pub mod dewarp;
mod homography;
mod page;
mod rectify;
mod rotate;
mod sampler;

pub use dewarp::{AUTO_CURVATURE, Dewarp, DewarpReport, rectify_page};
pub use homography::Homography;
pub use page::{PageAspect, estimate_output_size};
pub use rectify::{Interpolation, RectifyOptions, rectify};
pub use rotate::{Rotation, rotate};
