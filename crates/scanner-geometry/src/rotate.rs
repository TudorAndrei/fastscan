use scanner_core::{ImageBuffer, ImageView, ScannerError};

/// A rotation by a multiple of 90 degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum Rotation {
    /// No rotation.
    #[default]
    None,
    /// 90 degrees clockwise.
    Clockwise90,
    /// 180 degrees.
    Half,
    /// 90 degrees counter-clockwise.
    CounterClockwise90,
}

impl Rotation {
    /// Returns the rotation for `degrees` clockwise, or `None` if it is not a multiple of 90.
    #[must_use]
    pub const fn from_degrees(degrees: i32) -> Option<Self> {
        match degrees.rem_euclid(360) {
            0 => Some(Self::None),
            90 => Some(Self::Clockwise90),
            180 => Some(Self::Half),
            270 => Some(Self::CounterClockwise90),
            _ => None,
        }
    }

    /// Returns the clockwise angle in degrees.
    #[must_use]
    pub const fn degrees(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Clockwise90 => 90,
            Self::Half => 180,
            Self::CounterClockwise90 => 270,
        }
    }
}

/// Rotates `image` by `rotation` without resampling.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidImage`] only if the output buffer cannot be allocated.
pub fn rotate(image: ImageView<'_>, rotation: Rotation) -> Result<ImageBuffer, ScannerError> {
    let (w, h) = (image.width(), image.height());
    let (out_w, out_h) = match rotation {
        Rotation::None | Rotation::Half => (w, h),
        Rotation::Clockwise90 | Rotation::CounterClockwise90 => (h, w),
    };
    let channels = image.format().channels();
    let mut out = ImageBuffer::filled(out_w, out_h, image.format(), 0)?;
    for (oy, row) in (0_u32..).zip(out.rows_mut()) {
        for (ox, px) in (0_u32..).zip(row.chunks_exact_mut(channels)) {
            let (sx, sy) = match rotation {
                Rotation::None => (ox, oy),
                Rotation::Clockwise90 => (oy, h.saturating_sub(1).saturating_sub(ox)),
                Rotation::Half => (
                    w.saturating_sub(1).saturating_sub(ox),
                    h.saturating_sub(1).saturating_sub(oy),
                ),
                Rotation::CounterClockwise90 => (w.saturating_sub(1).saturating_sub(oy), ox),
            };
            if let Some(src) = image.pixel(sx, sy) {
                px.copy_from_slice(src);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::PixelFormat;

    fn sample() -> ImageBuffer {
        // 1 2 3
        // 4 5 6
        ImageBuffer::try_new(3, 2, PixelFormat::Gray8, vec![1, 2, 3, 4, 5, 6]).unwrap()
    }

    #[test]
    fn clockwise() {
        let out = rotate(sample().view(), Rotation::Clockwise90).unwrap();
        assert_eq!((out.width(), out.height()), (2, 3));
        assert_eq!(out.data(), &[4, 1, 5, 2, 6, 3]);
    }

    #[test]
    fn counter_clockwise() {
        let out = rotate(sample().view(), Rotation::CounterClockwise90).unwrap();
        assert_eq!(out.data(), &[3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn four_turns_are_identity() {
        let mut img = sample();
        for _ in 0..4 {
            img = rotate(img.view(), Rotation::Clockwise90).unwrap();
        }
        assert_eq!(img, sample());
    }

    #[test]
    fn degrees_round_trip() {
        for r in [
            Rotation::None,
            Rotation::Clockwise90,
            Rotation::Half,
            Rotation::CounterClockwise90,
        ] {
            assert_eq!(Rotation::from_degrees(i32::from(r.degrees())), Some(r));
        }
        assert_eq!(
            Rotation::from_degrees(-90),
            Some(Rotation::CounterClockwise90)
        );
        assert_eq!(Rotation::from_degrees(45), None);
    }
}
