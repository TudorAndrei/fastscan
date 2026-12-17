use crate::error::ScannerError;
use crate::image::ImageView;

/// Resource limits that guard against oversized or hostile input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct Limits {
    /// Largest accepted width or height, in pixels.
    pub max_dimension: u32,
    /// Largest accepted pixel count (width times height).
    pub max_pixels: u64,
}

impl Limits {
    /// Default largest side; covers 48 MP sensors (8000 x 6000).
    pub const DEFAULT_MAX_DIMENSION: u32 = 16_384;
    /// Default largest pixel count: 64 megapixels.
    pub const DEFAULT_MAX_PIXELS: u64 = 64_000_000;

    /// Returns the default limits.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            max_dimension: Self::DEFAULT_MAX_DIMENSION,
            max_pixels: Self::DEFAULT_MAX_PIXELS,
        }
    }

    /// Checks that a `width` by `height` image is within these limits.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ImageTooLarge`] if either side or the pixel
    /// count exceeds the limit.
    pub fn check_dimensions(&self, width: u32, height: u32) -> Result<(), ScannerError> {
        let pixels = u64::from(width).saturating_mul(u64::from(height));
        if width > self.max_dimension || height > self.max_dimension || pixels > self.max_pixels {
            return Err(ScannerError::ImageTooLarge { width, height });
        }
        Ok(())
    }

    /// Checks that `image` is within these limits.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::ImageTooLarge`] if the image is too large.
    pub fn check(&self, image: &ImageView<'_>) -> Result<(), ScannerError> {
        self.check_dimensions(image.width(), image.height())
    }

    /// Returns the largest byte count an image within these limits can need.
    #[must_use]
    pub fn max_image_bytes(&self) -> usize {
        usize::try_from(self.max_pixels)
            .unwrap_or(usize::MAX)
            .saturating_mul(4)
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_48_megapixel_photo() {
        assert!(Limits::new().check_dimensions(8000, 6000).is_ok());
    }

    #[test]
    fn rejects_decompression_bomb_dimensions() {
        let err = Limits::new().check_dimensions(60_000, 60_000).unwrap_err();
        assert_eq!(
            err,
            ScannerError::ImageTooLarge {
                width: 60_000,
                height: 60_000
            }
        );
    }
}
