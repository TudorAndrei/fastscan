//! Capture-quality metrics and automatic capture.
//!
//! [`assess`] measures sharpness, glare and exposure of a frame.
//! [`AutoCapture`] turns a stream of detections and quality readings into
//! a decision to capture once the document is steady.

mod capture;
mod metrics;

pub use capture::{AutoCapture, CaptureDecision, CaptureThresholds, FrameObservation};
pub use metrics::{QualityIssue, QualityOptions, ScanQuality, assess};
