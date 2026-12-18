//! Checked numeric conversions used by the pixel and geometry code.
//!
//! The workspace denies `as` casts. The few casts that image code needs
//! live here, each with its range argument, so the rest of the code stays
//! cast-free.

// The `usize` conversions below rely on this.
const _: () = assert!(usize::BITS >= 32, "usize must hold any u32");

/// Converts a `u32` to `usize` without loss on every supported target.
#[must_use]
#[expect(
    clippy::as_conversions,
    reason = "usize is at least 32 bits, checked above"
)]
pub const fn u32_to_usize(value: u32) -> usize {
    value as usize
}

/// Converts a `u32` to `f32`, exact for values up to 2^24.
///
/// Image dimensions stay far below 2^24, so pixel coordinates are exact.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "image dimensions are below 2^24, so the value is exact"
)]
pub const fn u32_to_f32(value: u32) -> f32 {
    value as f32
}

/// Converts a `usize` count to `f32`; large counts lose low bits.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "used for ratios and means, where relative precision is enough"
)]
pub const fn usize_to_f32(value: usize) -> f32 {
    value as f32
}

/// Converts a `usize` count to `f64`; counts above 2^53 lose low bits.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "used for statistics, where relative precision is enough"
)]
pub const fn usize_to_f64(value: usize) -> f64 {
    value as f64
}

/// Narrows an `f64` to `f32`, rounding to the nearest representable value.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "narrowing float conversion rounds and saturates to infinity"
)]
pub const fn f64_to_f32(value: f64) -> f32 {
    value as f32
}

/// Rounds an `f32` to the nearest `u8` (ties to even), clamping to `0..=255`. NaN gives 0.
///
/// Ties to even is one WASM instruction (`f32.nearest`); `f32::round` is a libm call there.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "float-to-int `as` saturates and maps NaN to 0"
)]
pub const fn f32_to_u8(value: f32) -> u8 {
    value.round_ties_even() as u8
}

/// Rounds an `f32` to the nearest `u32`, clamping to `0..=u32::MAX`. NaN gives 0.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "float-to-int `as` saturates and maps NaN to 0"
)]
pub const fn f32_to_u32(value: f32) -> u32 {
    value.round() as u32
}

/// Truncates an `f32` toward negative infinity and converts to `i64`, saturating.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "float-to-int `as` saturates and maps NaN to 0"
)]
pub const fn f32_floor_to_i64(value: f32) -> i64 {
    value.floor() as i64
}

/// Truncates an `f64` toward zero and converts to `u64`, clamping to `0..=u64::MAX`. NaN gives 0.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "float-to-int `as` saturates and maps NaN to 0"
)]
pub const fn f64_to_u64(value: f64) -> u64 {
    value as u64
}

/// Converts an `i32` coordinate to `f32`, exact for magnitudes up to 2^24.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "pixel coordinates are below 2^24, so the value is exact"
)]
pub const fn i32_to_f32(value: i32) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_to_u8_clamps_and_rounds() {
        assert_eq!(f32_to_u8(-4.0), 0);
        assert_eq!(f32_to_u8(127.5), 128);
        assert_eq!(f32_to_u8(300.0), 255);
        assert_eq!(f32_to_u8(f32::NAN), 0);
    }

    #[test]
    fn f32_to_u32_saturates() {
        assert_eq!(f32_to_u32(-1.0), 0);
        assert_eq!(f32_to_u32(f32::INFINITY), u32::MAX);
    }
}
