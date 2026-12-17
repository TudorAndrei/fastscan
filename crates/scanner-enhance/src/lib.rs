//! Image enhancement for scanned pages.
//!
//! Every filter reads an [`ImageView`](scanner_core::ImageView) and returns
//! a new buffer, so the original photo is never changed. [`enhance`] runs
//! the preset pipelines; the single filters are public for custom pipelines.

mod clahe;
mod illumination;
mod options;
mod pipeline;
mod sharpen;
mod threshold;
mod tone;

pub use clahe::{ClaheParams, clahe};
pub use illumination::normalize_illumination;
pub use options::{EnhanceMode, EnhancementOptions};
pub use pipeline::enhance;
pub use sharpen::{denoise_median, unsharp_mask};
pub use threshold::{SauvolaParams, sauvola};
pub use tone::{adjust_brightness_contrast, auto_contrast, white_balance};
