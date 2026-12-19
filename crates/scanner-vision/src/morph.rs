//! Binary morphology with square structuring elements.
//!
//! A square of side `2 r + 1` is the `LInf` ball of `imageproc::morphology`;
//! these versions are separable: a row pass, then a column pass.

use image::GrayImage;
use scanner_core::num::u32_to_usize;

/// Combines each pixel with its neighbours up to `radius` steps away along
/// its row, or along its column when `columns` is set, with `op`. Rows are
/// `width` pixels long; neighbours outside the image are skipped.
fn combine(
    data: &[u8],
    width: usize,
    radius: u8,
    op: impl Fn(u8, u8) -> u8 + Copy,
    columns: bool,
) -> Vec<u8> {
    let mut out = data.to_vec();
    if columns {
        for k in 1..=usize::from(radius) {
            let shift = k.saturating_mul(width);
            if shift >= data.len() {
                break;
            }
            let (head, tail) = (
                data.get(..data.len().saturating_sub(shift))
                    .unwrap_or_default(),
                data.get(shift..).unwrap_or_default(),
            );
            // Row y takes row y + k, and row y + k takes row y.
            for (o, &v) in out.iter_mut().zip(tail) {
                *o = op(*o, v);
            }
            for (o, &v) in out
                .get_mut(shift..)
                .unwrap_or_default()
                .iter_mut()
                .zip(head)
            {
                *o = op(*o, v);
            }
        }
    } else {
        for (src, dst) in data.chunks_exact(width).zip(out.chunks_exact_mut(width)) {
            for k in 1..=usize::from(radius).min(width.saturating_sub(1)) {
                let (head, tail) = (
                    src.get(..width.saturating_sub(k)).unwrap_or_default(),
                    src.get(k..).unwrap_or_default(),
                );
                for (o, &v) in dst.iter_mut().zip(tail) {
                    *o = op(*o, v);
                }
                for (o, &v) in dst.get_mut(k..).unwrap_or_default().iter_mut().zip(head) {
                    *o = op(*o, v);
                }
            }
        }
    }
    out
}

/// Square (`LInf`) morphology with `op`: `max` dilates, `min` erodes.
fn square(image: &GrayImage, radius: u8, op: impl Fn(u8, u8) -> u8 + Copy) -> GrayImage {
    let width = u32_to_usize(image.width());
    if width == 0 {
        return image.clone();
    }
    let binary: Vec<u8> = image
        .as_raw()
        .iter()
        .map(|&v| if v == 0 { 0 } else { u8::MAX })
        .collect();
    let rows = combine(&binary, width, radius, op, false);
    let both = combine(&rows, width, radius, op, true);
    GrayImage::from_raw(image.width(), image.height(), both)
        .unwrap_or_else(|| GrayImage::new(image.width(), image.height()))
}

/// Binary dilation: foreground (non-zero) grows by `radius` pixels.
pub fn dilate(image: &GrayImage, radius: u8) -> GrayImage {
    square(image, radius, u8::max)
}

/// Binary erosion: background grows by `radius` pixels. The outside of the
/// image does not count as background.
pub fn erode(image: &GrayImage, radius: u8) -> GrayImage {
    square(image, radius, u8::min)
}

/// Binary closing: fills gaps up to `2 radius` pixels wide.
pub fn close(image: &GrayImage, radius: u8) -> GrayImage {
    erode(&dilate(image, radius), radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use imageproc::distance_transform::Norm;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn matches_imageproc(
            pixels in proptest::collection::vec(0_u8..4, 24 * 17),
            radius in 0_u8..5,
        ) {
            let image = GrayImage::from_raw(24, 17, pixels.iter().map(|&p| if p == 0 { 255 } else { 0 }).collect()).unwrap();
            prop_assert_eq!(dilate(&image, radius), imageproc::morphology::dilate(&image, Norm::LInf, radius));
            prop_assert_eq!(erode(&image, radius), imageproc::morphology::erode(&image, Norm::LInf, radius));
            prop_assert_eq!(close(&image, radius), imageproc::morphology::close(&image, Norm::LInf, radius));
        }
    }
}
