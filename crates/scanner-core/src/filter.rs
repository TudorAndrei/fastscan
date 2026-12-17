//! Separable image filters on interleaved 8-bit pixels.
//!
//! The inner loops are the row kernels in [`crate::simd`], so the SIMD128
//! build and the scalar build give the same bytes.

use crate::num::u32_to_usize;
use crate::simd::{add_scaled, narrow, widen};
use crate::{ImageBuffer, ImageView};

/// Normalized Gaussian weights with radius `ceil(2 * sigma)`.
///
/// `sigma` values below 0.1 are raised to 0.1.
#[must_use]
pub fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let sigma = sigma.max(0.1);
    let radius = (2.0 * sigma).ceil();
    let two_var = 2.0 * sigma * sigma;
    let mut kernel: Vec<f32> = std::iter::successors(Some(-radius), |x| Some(x + 1.0))
        .take_while(|x| *x <= radius)
        .map(|x| (-(x * x) / two_var).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    for k in &mut kernel {
        *k /= sum;
    }
    kernel
}

/// Correlates one row with `kernel` along x, with edge clamping.
///
/// `padded` is scratch space; `out` receives `row.len()` values.
fn horizontal(row: &[u8], channels: usize, kernel: &[f32], padded: &mut Vec<f32>, out: &mut [f32]) {
    let radius = kernel.len() / 2;
    let margin = radius.saturating_mul(channels);
    padded.resize(row.len().saturating_add(margin.saturating_mul(2)), 0.0);
    if let Some(middle) = padded.get_mut(margin..) {
        widen(row, middle);
    }
    // Repeat the edge pixels into the margins.
    let first = row.get(..channels).unwrap_or_default();
    let last = row
        .get(row.len().saturating_sub(channels)..)
        .unwrap_or_default();
    let (head, rest) = padded.split_at_mut_checked(margin).unwrap_or_default();
    let tail = rest.get_mut(row.len()..).unwrap_or_default();
    for (side, edge) in [(head, first), (tail, last)] {
        for (dst, src) in side.iter_mut().zip(edge.iter().cycle()) {
            *dst = f32::from(*src);
        }
    }
    out.fill(0.0);
    for (k, &weight) in kernel.iter().enumerate() {
        let start = k.saturating_mul(channels);
        if let Some(src) = padded.get(start..) {
            add_scaled(out, src, weight);
        }
    }
}

/// Blurs `image` with a Gaussian of standard deviation `sigma`.
///
/// The kernel radius is `ceil(2 * sigma)` and edges are clamped. The
/// horizontal pass keeps full `f32` precision; the result is rounded once.
#[must_use]
pub fn gaussian_blur(image: &ImageView<'_>, sigma: f32) -> ImageBuffer {
    let kernel = gaussian_kernel(sigma);
    let radius = kernel.len() / 2;
    let channels = image.format().channels();
    let row_len = u32_to_usize(image.width()).saturating_mul(channels);
    let rows: Vec<&[u8]> = image.rows().collect();
    let height = rows.len();
    let max_row = height.saturating_sub(1);

    // Ring of horizontally filtered rows; slot `y % len` holds source row `y`.
    let ring_len = kernel.len().min(height).max(1);
    let mut ring = vec![vec![0.0_f32; row_len]; ring_len];
    let mut ring_row = vec![usize::MAX; ring_len];
    let mut padded = Vec::with_capacity(
        row_len.saturating_add(radius.saturating_mul(channels).saturating_mul(2)),
    );
    let mut acc = vec![0.0_f32; row_len];

    let mut out = image.to_buffer();
    for (y, out_row) in out.rows_mut().enumerate() {
        acc.fill(0.0);
        for (k, &weight) in kernel.iter().enumerate() {
            let src_y = y.saturating_add(k).saturating_sub(radius).min(max_row);
            let slot = src_y.checked_rem(ring_len).unwrap_or(0);
            let (Some(cached), Some(filtered)) = (ring_row.get_mut(slot), ring.get_mut(slot))
            else {
                continue;
            };
            if *cached != src_y {
                if let Some(src) = rows.get(src_y) {
                    horizontal(src, channels, &kernel, &mut padded, filtered);
                }
                *cached = src_y;
            }
            add_scaled(&mut acc, filtered, weight);
        }
        narrow(&acc, out_row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PixelFormat;

    #[test]
    fn kernel_is_normalized_and_symmetric() {
        let k = gaussian_kernel(1.5);
        assert_eq!(k.len(), 7);
        assert!((k.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert_eq!(k.first(), k.last());
        assert_eq!(gaussian_kernel(1.0).len(), 5);
    }

    #[test]
    fn flat_image_is_unchanged() {
        let img = ImageBuffer::filled(17, 9, PixelFormat::Rgba8, 123).unwrap();
        assert_eq!(gaussian_blur(&img.view(), 1.5), img);
    }

    #[test]
    fn blur_spreads_a_point_symmetrically() {
        let mut img = ImageBuffer::filled(9, 9, PixelFormat::Gray8, 0).unwrap();
        img.data_mut()[40] = 255;
        let out = gaussian_blur(&img.view(), 1.0);
        let at = |x: u32, y: u32| out.view().pixel(x, y).unwrap()[0];
        assert!(at(4, 4) > at(3, 4) && at(3, 4) > at(2, 4));
        assert_eq!(at(3, 4), at(5, 4));
        assert_eq!(at(4, 3), at(4, 5));
        assert_eq!(at(0, 0), 0);
    }

    #[test]
    fn channels_are_filtered_independently() {
        let data: Vec<u8> = (0..8).flat_map(|x| [x * 30, 200, 7]).collect();
        let img = ImageBuffer::try_new(8, 1, PixelFormat::Rgb8, data).unwrap();
        let out = gaussian_blur(&img.view(), 1.0);
        assert!(
            out.data()
                .as_chunks::<3>()
                .0
                .iter()
                .all(|px| px[1] == 200 && px[2] == 7)
        );
    }

    #[test]
    fn tiny_images_clamp_at_every_edge() {
        let img = ImageBuffer::try_new(1, 2, PixelFormat::Gray8, vec![0, 255]).unwrap();
        let out = gaussian_blur(&img.view(), 2.0);
        assert!(out.data()[0] < out.data()[1]);
    }

    proptest::proptest! {
        #[test]
        fn output_stays_within_input_range(
            data in proptest::collection::vec(0_u8..=255, 48),
            sigma in 0.2_f32..3.0,
        ) {
            let lo = *data.iter().min().unwrap();
            let hi = *data.iter().max().unwrap();
            let img = ImageBuffer::try_new(4, 4, PixelFormat::Rgb8, data).unwrap();
            let out = gaussian_blur(&img.view(), sigma);
            proptest::prop_assert!(out.data().iter().all(|v| (lo..=hi).contains(v)));
        }
    }
}
