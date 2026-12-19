//! Evaluation of the scanner engine on real photos (specification
//! sections 16.2 and 16.3).
//!
//! - [`fixture`] reads a fixture manifest: photos with their expected
//!   output (true corners, a flat reference page, the text).
//! - [`region`] measures detection: IoU, the SmartDoc document-frame IoU
//!   and the normalized corner error.
//! - [`text`] measures OCR: character and word error rates.
//! - [`run`] runs the engine on each sample and clip.
//! - [`report`] summarizes the results per dataset.
//! - [`datasets`] downloads full public datasets and turns them into
//!   fixture manifests.
//!
//! The `fastscan-eval` binary runs it; `mise run eval` runs it on the
//! committed fixtures in `fixtures/real/`.

pub mod datasets;
pub mod fixture;
pub mod region;
pub mod report;
pub mod run;
pub mod text;
