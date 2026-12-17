//! Feeds arbitrary bytes to the image decoder.
//!
//! The decoder must return an image or an error, never panic, and never
//! allocate past its limits. A decoded image must match the dimensions
//! that `probe` reads from the header (swapped by EXIF orientation).
#![no_main]

use libfuzzer_sys::fuzz_target;
use scanner_codecs::{decode, probe};
use scanner_core::Limits;

/// Small limits, so huge headers fail fast instead of exhausting memory.
const LIMITS: Limits = Limits {
    max_dimension: 4096,
    max_pixels: 4_000_000,
};

fuzz_target!(|data: &[u8]| {
    let info = probe(data);
    let Ok(image) = decode(data, &LIMITS) else {
        return;
    };
    let (w, h) = (image.width(), image.height());
    assert!(w <= LIMITS.max_dimension && h <= LIMITS.max_dimension);
    assert!(u64::from(w) * u64::from(h) <= LIMITS.max_pixels);
    let expected =
        usize::try_from(w).unwrap() * usize::try_from(h).unwrap() * image.format().channels();
    assert_eq!(image.data().len(), expected);
    if let Ok(info) = info {
        assert!(
            (info.width, info.height) == (w, h) || (info.height, info.width) == (w, h),
            "probe {}x{} but decoded {w}x{h}",
            info.width,
            info.height
        );
    }
});
