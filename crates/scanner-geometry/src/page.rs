use scanner_core::Quadrilateral;
use scanner_core::num::f32_to_u32;

/// Target aspect ratio of a rectified page.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum PageAspect {
    /// Keep the proportions measured from the detected corners.
    #[default]
    Auto,
    /// ISO A4, 210 x 297 mm.
    A4,
    /// ISO A3, 297 x 420 mm.
    A3,
    /// US Letter, 8.5 x 11 in.
    UsLetter,
    /// US Legal, 8.5 x 14 in.
    UsLegal,
    /// ISO/IEC 7810 ID-1 card, 85.60 x 53.98 mm.
    BusinessCard,
    /// Any other size; only the ratio of the two values matters.
    Custom {
        /// Page width in any unit.
        width: f32,
        /// Page height in the same unit.
        height: f32,
    },
}

impl PageAspect {
    /// Returns the page size in millimetres, or `None` for [`PageAspect::Auto`].
    #[must_use]
    pub const fn size_mm(self) -> Option<(f32, f32)> {
        match self {
            Self::Auto => None,
            Self::A4 => Some((210.0, 297.0)),
            Self::A3 => Some((297.0, 420.0)),
            Self::UsLetter => Some((215.9, 279.4)),
            Self::UsLegal => Some((215.9, 355.6)),
            Self::BusinessCard => Some((85.60, 53.98)),
            Self::Custom { width, height } => Some((width, height)),
        }
    }
}

/// Estimates the output size in pixels for rectifying `corners`.
///
/// The width is the longer of the top and bottom edges, the height the
/// longer of the left and right edges, so no detail is lost. With a fixed
/// aspect, the long measured side is kept and the short side is derived
/// from the ratio, in the orientation the corners suggest.
#[must_use]
pub fn estimate_output_size(corners: &Quadrilateral, aspect: PageAspect) -> (u32, u32) {
    let (width, height) = measured_size(corners);
    fit_aspect(width, height, aspect)
}

/// Width (longer of top and bottom edge) and height (longer of left and
/// right edge) of `corners`, in pixels.
pub fn measured_size(corners: &Quadrilateral) -> (f32, f32) {
    let q = corners;
    let width = q
        .top_left
        .distance(q.top_right)
        .max(q.bottom_left.distance(q.bottom_right));
    let height = q
        .top_left
        .distance(q.bottom_left)
        .max(q.top_right.distance(q.bottom_right));
    (width, height)
}

/// Rounds a measured page size to whole pixels, applying `aspect`: a fixed
/// aspect keeps the long measured side and derives the short side.
pub fn fit_aspect(width: f32, height: f32, aspect: PageAspect) -> (u32, u32) {
    let (width, height) = match aspect.size_mm() {
        Some((aw, ah)) if aw > 0.0 && ah > 0.0 && aw.is_finite() && ah.is_finite() => {
            let (short, long) = (aw.min(ah), aw.max(ah));
            let measured_long = width.max(height);
            let derived_short = measured_long * short / long;
            if width >= height {
                (measured_long, derived_short)
            } else {
                (derived_short, measured_long)
            }
        }
        _ => (width, height),
    };
    (f32_to_u32(width).max(1), f32_to_u32(height).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_uses_longest_edges() {
        let mut q = Quadrilateral::full_frame(100.0, 200.0);
        q.bottom_right.x = 120.0;
        assert_eq!(estimate_output_size(&q, PageAspect::Auto), (120, 201));
    }

    #[test]
    fn a4_keeps_long_side_and_orientation() {
        let portrait = Quadrilateral::full_frame(200.0, 297.0);
        assert_eq!(estimate_output_size(&portrait, PageAspect::A4), (210, 297));
        let landscape = Quadrilateral::full_frame(297.0, 200.0);
        assert_eq!(estimate_output_size(&landscape, PageAspect::A4), (297, 210));
    }
}
