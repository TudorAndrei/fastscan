//! Document boundary detection with classical computer vision.
//!
//! [`detect`] downscales the frame to luminance and color planes, finds
//! edges and threshold regions, extracts contours, and ranks convex
//! quadrilaterals by edge support, color contrast across their sides and
//! shape as [`DocumentCandidate`]s.
//! [`detect_photo`] adds [`refine_corners`], which fits each side again on
//! the full-resolution still photo.
//! [`CornerSmoother`] stabilises corners across live video frames.
//! [`detect_book`] splits an open book spread into its left and right pages.
//!
//! [`DocumentCandidate`]: scanner_core::DocumentCandidate

mod book;
mod detect;
mod downscale;
mod edges;
mod line;
mod morph;
mod refine;
mod smooth;

pub use book::detect_book;
pub use detect::{DetectionOptions, detect};
pub use downscale::{GrayFrame, downscale_gray};
pub use refine::{detect_photo, refine_corners};
pub use smooth::CornerSmoother;
