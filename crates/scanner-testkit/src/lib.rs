//! Test support for the scanner engine.
//!
//! - [`synth`] renders deterministic synthetic photos of a printed page:
//!   text-like strokes under a perspective transform, with shadows, glare
//!   and sensor noise. Real photos are not in the repository yet
//!   (specification section 16.2), so the regression tests use these.
//! - [`curved`] renders a curved book page (a bent sheet) through a
//!   pinhole camera, for the curved page correction.
//! - [`metrics`] compares images (PSNR, SSIM) and corners (normalized
//!   corner error), the measures of specification section 16.3.
//! - [`ocr`] builds synthetic OCR results of receipts and other documents,
//!   laid out the way a text detector returns them.
//!
//! The regression tests themselves are in `tests/`: golden images
//! (`visual`), repeated-scan memory (`memory`).

pub mod curved;
pub mod metrics;
pub mod ocr;
pub mod synth;
