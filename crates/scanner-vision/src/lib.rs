//! Document boundary detection with classical computer vision.
//!
//! [`detect`] downscales the frame, finds edges, extracts contours, and
//! keeps convex quadrilaterals as ranked [`DocumentCandidate`]s.
//! [`CornerSmoother`] stabilises corners across live video frames.
//!
//! [`DocumentCandidate`]: scanner_core::DocumentCandidate

mod detect;
mod downscale;
mod smooth;

pub use detect::{DetectionOptions, detect};
pub use downscale::{GrayFrame, downscale_gray};
pub use smooth::CornerSmoother;
