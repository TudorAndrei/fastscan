use scanner_core::num::{f32_to_u8, f32_to_u32, u32_to_f32, u32_to_usize, usize_to_f32};
use scanner_core::{ImageBuffer, ImageView, luma};

/// Number of gray levels in an 8-bit histogram.
const LEVELS: usize = 256;

/// Parameters for [`clahe`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct ClaheParams {
    /// Number of tiles along each side of the image, clamped to `1..=64`.
    ///
    /// More tiles make the contrast change more local.
    pub tile_grid: u32,
    /// Histogram clip limit, as a multiple of the mean bin height.
    ///
    /// Values below 1 are treated as 1, which leaves the image almost
    /// unchanged. Higher values give more contrast and more noise; 2 to 4
    /// suits documents.
    pub clip_limit: f32,
}

impl ClaheParams {
    /// Default number of tiles along each side.
    pub const DEFAULT_TILE_GRID: u32 = 8;
    /// Default clip limit.
    pub const DEFAULT_CLIP_LIMIT: f32 = 2.0;
    /// Largest accepted tile grid.
    pub const MAX_TILE_GRID: u32 = 64;
}

impl Default for ClaheParams {
    fn default() -> Self {
        Self {
            tile_grid: Self::DEFAULT_TILE_GRID,
            clip_limit: Self::DEFAULT_CLIP_LIMIT,
        }
    }
}

type Lut = [u8; LEVELS];

fn identity_lut() -> Lut {
    let mut lut = [0_u8; LEVELS];
    for (slot, level) in lut.iter_mut().zip(0_u8..=255) {
        *slot = level;
    }
    lut
}

/// Builds the clipped-equalization curve of one tile.
///
/// A tile with a single gray level has no contrast to stretch and keeps
/// the identity curve, so flat paper does not change.
fn tile_lut(hist: &[u32; LEVELS], clip_limit: f32) -> Lut {
    let total: u32 = hist.iter().fold(0_u32, |acc, c| acc.saturating_add(*c));
    let occupied = hist.iter().filter(|c| **c > 0).count();
    if total == 0 || occupied <= 1 {
        return identity_lut();
    }
    let total_f = u32_to_f32(total);
    let limit = (clip_limit.max(1.0) * total_f / usize_to_f32(LEVELS)).max(1.0);
    let mut excess = 0.0_f32;
    let mut clipped = [0.0_f32; LEVELS];
    for (slot, count) in clipped.iter_mut().zip(hist) {
        let count = u32_to_f32(*count);
        excess += (count - limit).max(0.0);
        *slot = count.min(limit);
    }
    let spread = excess / usize_to_f32(LEVELS);
    let mut lut = [0_u8; LEVELS];
    let mut cdf = 0.0_f32;
    for (slot, count) in lut.iter_mut().zip(clipped) {
        cdf += count + spread;
        *slot = f32_to_u8(cdf * 255.0 / total_f);
    }
    lut
}

/// Grid position of a pixel between the two nearest tile centres.
#[derive(Debug, Clone, Copy)]
struct Cell {
    low: usize,
    high: usize,
    weight: f32,
}

/// Returns, for each pixel index along an axis, its neighbouring tile centres.
fn cells(length: u32, tile: u32, tiles: u32) -> Vec<Cell> {
    let last = u32_to_f32(tiles.saturating_sub(1));
    let tile = u32_to_f32(tile.max(1));
    (0..length)
        .map(|i| {
            let pos = ((u32_to_f32(i) + 0.5) / tile - 0.5).clamp(0.0, last);
            let low = f32_to_u32(pos.floor());
            Cell {
                low: u32_to_usize(low),
                high: u32_to_usize(low.saturating_add(1).min(tiles.saturating_sub(1))),
                weight: pos - pos.floor(),
            }
        })
        .collect()
}

fn pixel_luma(px: &[u8]) -> u8 {
    match *px {
        [v] => v,
        [r, g, b] | [r, g, b, _] => luma(r, g, b),
        _ => 0,
    }
}

/// Raises local contrast with contrast-limited adaptive histogram equalization.
///
/// The image is split into a grid of tiles. Each tile gets a histogram
/// equalization curve, computed on luminance with its histogram clipped
/// at `clip_limit` times the mean bin height, so that noise in flat areas
/// is not amplified. Each pixel blends the curves of its four nearest
/// tiles bilinearly, so tile borders do not show. The blended curve is
/// applied to every color channel, as in [`auto_contrast`](crate::auto_contrast);
/// alpha is kept.
///
/// The cost is one pass to build the histograms and one pass to apply
/// the curves, independent of the tile size.
#[must_use]
pub fn clahe(image: &ImageView<'_>, params: &ClaheParams) -> ImageBuffer {
    let (width, height) = (image.width(), image.height());
    let grid = params.tile_grid.clamp(1, ClaheParams::MAX_TILE_GRID);
    let tile_w = width.div_ceil(grid.min(width).max(1)).max(1);
    let tile_h = height.div_ceil(grid.min(height).max(1)).max(1);
    let cols = width.div_ceil(tile_w).max(1);
    let rows = height.div_ceil(tile_h).max(1);
    let cols_n = u32_to_usize(cols);
    let channels = image.format().channels();
    let color_channels = channels.min(3);
    let (tile_cols_px, tile_rows_px) = (u32_to_usize(tile_w), u32_to_usize(tile_h));

    let mut hists = vec![[0_u32; LEVELS]; cols_n.saturating_mul(u32_to_usize(rows))];
    for (y, row) in image.rows().enumerate() {
        let row_start = y
            .checked_div(tile_rows_px)
            .unwrap_or(0)
            .saturating_mul(cols_n);
        for (x, px) in row.chunks_exact(channels).enumerate() {
            let tile = row_start.saturating_add(x.checked_div(tile_cols_px).unwrap_or(0));
            if let Some(bin) = hists
                .get_mut(tile)
                .and_then(|h| h.get_mut(usize::from(pixel_luma(px))))
            {
                *bin = bin.saturating_add(1);
            }
        }
    }
    let luts: Vec<Lut> = hists
        .iter()
        .map(|h| tile_lut(h, params.clip_limit))
        .collect();
    let identity = identity_lut();
    let lut = |row: usize, col: usize| -> &Lut {
        luts.get(row.saturating_mul(cols_n).saturating_add(col))
            .unwrap_or(&identity)
    };

    let x_cells = cells(width, tile_w, cols);
    let y_cells = cells(height, tile_h, rows);
    let mut out = image.to_buffer();
    for (row, cy) in out.rows_mut().zip(&y_cells) {
        for (px, cx) in row.chunks_exact_mut(channels).zip(&x_cells) {
            let (tl, tr) = (lut(cy.low, cx.low), lut(cy.low, cx.high));
            let (bl, br) = (lut(cy.high, cx.low), lut(cy.high, cx.high));
            for v in px.iter_mut().take(color_channels) {
                let level = usize::from(*v);
                let at = |l: &Lut| f32::from(l.get(level).copied().unwrap_or(*v));
                let top = (at(tr) - at(tl)).mul_add(cx.weight, at(tl));
                let bottom = (at(br) - at(bl)).mul_add(cx.weight, at(bl));
                *v = f32_to_u8((bottom - top).mul_add(cy.weight, top));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use scanner_core::PixelFormat;

    /// Largest minus smallest value in a horizontal window of row `y`.
    fn window_range(img: &ImageBuffer, y: u32, x0: u32, len: u32) -> u8 {
        let values: Vec<u8> = (x0..x0.saturating_add(len))
            .map(|x| img.view().pixel(x, y).unwrap()[0])
            .collect();
        values
            .iter()
            .max()
            .unwrap()
            .abs_diff(*values.iter().min().unwrap())
    }

    /// Mean absolute difference between horizontal neighbours.
    fn local_contrast(img: &ImageBuffer) -> f64 {
        let mut sum = 0.0;
        let mut n = 0.0;
        for row in img.view().rows() {
            for pair in row.windows(2) {
                sum += f64::from(pair[0].abs_diff(pair[1]));
                n += 1.0;
            }
        }
        sum / n
    }

    /// Faint 2-level stripes, 4 px apart, on a gradient from 100 to 131.
    fn faint_stripes_on_gradient() -> ImageBuffer {
        let (w, h) = (256_u32, 64_u32);
        let mut data = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                let level = if (x / 2) % 2 == 0 { 100 } else { 102 };
                data.push(u8::try_from(x / 8).unwrap().saturating_add(level));
            }
        }
        ImageBuffer::try_new(w, h, PixelFormat::Gray8, data).unwrap()
    }

    #[test]
    fn raises_local_contrast_on_a_low_contrast_gradient() {
        let img = faint_stripes_on_gradient();
        let out = clahe(&img.view(), &ClaheParams::default());
        let (before, after) = (local_contrast(&img), local_contrast(&out));
        assert!(after >= 2.0 * before, "local contrast {before} -> {after}");
    }

    #[test]
    fn higher_clip_limit_gives_more_contrast() {
        let data: Vec<u8> = (0..64 * 64_u32)
            .map(|i| 120 + u8::try_from((i % 64) / 8).unwrap())
            .collect();
        let img = ImageBuffer::try_new(64, 64, PixelFormat::Gray8, data).unwrap();
        let range = |clip_limit| {
            let out = clahe(
                &img.view(),
                &ClaheParams {
                    tile_grid: 2,
                    clip_limit,
                },
            );
            window_range(&out, 32, 0, 64)
        };
        assert!(range(4.0) > range(1.5), "{} vs {}", range(4.0), range(1.5));
    }

    #[test]
    fn keeps_alpha() {
        let mut img = ImageBuffer::filled(16, 16, PixelFormat::Rgba8, 90).unwrap();
        for (i, px) in img.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px[0] = u8::try_from(i % 200).unwrap();
            px[3] = 77;
        }
        let out = clahe(&img.view(), &ClaheParams::default());
        assert!(out.data().as_chunks::<4>().0.iter().all(|px| px[3] == 77));
    }

    proptest! {
        #[test]
        fn uniform_image_is_unchanged(
            level in 0_u8..=255,
            tile_grid in 0_u32..80,
            clip_limit in 0.0_f32..10.0,
            w in 1_u32..40,
            h in 1_u32..40,
        ) {
            let img = ImageBuffer::filled(w, h, PixelFormat::Rgb8, level).unwrap();
            let out = clahe(&img.view(), &ClaheParams { tile_grid, clip_limit });
            prop_assert_eq!(out, img);
        }

        #[test]
        fn keeps_size_and_format(
            data in proptest::collection::vec(any::<u8>(), 1..600),
            tile_grid in 0_u32..80,
            clip_limit in 0.0_f32..10.0,
        ) {
            let w = u32::try_from(data.len()).unwrap();
            let img = ImageBuffer::try_new(w, 1, PixelFormat::Gray8, data).unwrap();
            let out = clahe(&img.view(), &ClaheParams { tile_grid, clip_limit });
            prop_assert_eq!((out.width(), out.height(), out.format()), (w, 1, PixelFormat::Gray8));
        }

        #[test]
        fn one_tile_keeps_gray_order(
            data in proptest::collection::vec(any::<u8>(), 2..400),
            clip_limit in 0.0_f32..10.0,
        ) {
            // With one tile there is one curve, and it never reverses two levels.
            let w = u32::try_from(data.len()).unwrap();
            let img = ImageBuffer::try_new(w, 1, PixelFormat::Gray8, data.clone()).unwrap();
            let out = clahe(&img.view(), &ClaheParams { tile_grid: 1, clip_limit });
            let mut pairs: Vec<(u8, u8)> = data.iter().copied().zip(out.data().iter().copied()).collect();
            pairs.sort_unstable();
            prop_assert!(pairs.windows(2).all(|p| p[0].1 <= p[1].1), "{:?}", pairs);
        }
    }
}
