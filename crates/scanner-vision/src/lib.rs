//! Document boundary detection with classical computer vision.
//!
//! [`detect`] downscales the frame, finds edges, extracts contours, and
//! keeps convex quadrilaterals as ranked [`DocumentCandidate`]s.
//! [`detect_photo`] adds [`refine_corners`], which fits each side again on
//! the full-resolution still photo.
//! [`CornerSmoother`] stabilises corners across live video frames.
//!
//! [`DocumentCandidate`]: scanner_core::DocumentCandidate

mod detect;
mod downscale;
mod line;
mod refine;
mod smooth;

pub use detect::{DetectionOptions, detect};
pub use downscale::{GrayFrame, downscale_gray};
pub use refine::{detect_photo, refine_corners};
pub use smooth::CornerSmoother;
