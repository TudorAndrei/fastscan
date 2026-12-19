//! Capture-quality metrics and automatic capture.
//!
//! [`assess`] measures sharpness, glare and exposure of a frame.
//! [`AutoCapture`] turns a stream of detections and quality readings into
//! a decision to capture once the document is steady.
//! [`AutoCapture::observe_preview`] adds motion, a small page classifier and
//! a guard against duplicate captures.

mod capture;
mod metrics;
#[rustfmt::skip]
mod page_model;
mod preview;
mod print;

pub use capture::{AutoCapture, CaptureDecision, CaptureThresholds, FrameObservation};
pub use metrics::{QualityIssue, QualityOptions, ScanQuality, assess};
pub use preview::{CaptureRegion, PreviewReport, PreviewThresholds};
