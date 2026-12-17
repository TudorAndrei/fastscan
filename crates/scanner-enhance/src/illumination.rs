use scanner_core::num::{f32_to_u8, f32_to_u32, u32_to_f32, u32_to_usize, usize_to_f32};
use scanner_core::{ImageBuffer, ImageView};

/// Number of background cells along the longer side.
const GRID_CELLS: u32 = 32;

/// Box-blur passes over the background grid.
const SMOOTH_PASSES: usize = 2;

/// Brightest-paper estimate on a coarse grid, one value per cell and channel.
struct Background {
    cells: Vec<f32>,
    cols: usize,
    rows: usize,
    channels: usize,
    cell: f32,
}

impl Background {
    /// Takes the maximum of each cell, which removes text strokes thinner than a cell.
    fn estimate(image: &ImageView<'_>, color_channels: usize) -> Self {
        let cell = image
            .width()
            .max(image.height())
            .div_ceil(GRID_CELLS)
            .max(1);
        let cols = u32_to_usize(image.width().div_ceil(cell));
        let rows = u32_to_usize(image.height().div_ceil(cell));
        let cell_px = u32_to_usize(cell);
        let mut cells = vec![0.0_f32; cols.saturating_mul(rows).saturating_mul(color_channels)];
        let channels = image.format().channels();
        for (y, row) in image.rows().enumerate() {
            let cy = y.checked_div(cell_px).unwrap_or(0);
            let row_start = cy.saturating_mul(cols);
            for (x, px) in row.chunks_exact(channels).enumerate() {
                let cx = x.checked_div(cell_px).unwrap_or(0);
                let base = row_start.saturating_add(cx).saturating_mul(color_channels);
                let end = base.saturating_add(color_channels);
                if let Some(slot) = cells.get_mut(base..end) {
                    for (s, v) in slot.iter_mut().zip(px) {
                        *s = s.max(f32::from(*v));
                    }
                }
            }
        }
        let mut bg = Self {
            cells,
            cols,
            rows,
            channels: color_channels,
            cell: u32_to_f32(cell),
        };
        bg.dilate();
        for _ in 0..SMOOTH_PASSES {
            bg.smooth();
        }
        bg
    }

    fn at(&self, col: usize, row: usize, channel: usize) -> f32 {
        let col = col.min(self.cols.saturating_sub(1));
        let row = row.min(self.rows.saturating_sub(1));
        let idx = row
            .saturating_mul(self.cols)
            .saturating_add(col)
            .saturating_mul(self.channels)
            .saturating_add(channel);
        self.cells.get(idx).copied().unwrap_or(255.0)
    }

    /// 3x3 maximum filter, so dark marks up to three cells wide read as paper.
    fn dilate(&mut self) {
        self.cells = self.neighbourhood(|values| values.fold(0.0, f32::max));
    }

    /// Applies `reduce` to each cell's 3x3 neighbourhood, with edge clamping.
    fn neighbourhood(&self, reduce: impl Fn(&mut dyn Iterator<Item = f32>) -> f32) -> Vec<f32> {
        let mut next = Vec::with_capacity(self.cells.len());
        for row in 0..self.rows {
            for col in 0..self.cols {
                for ch in 0..self.channels {
                    let rows = [row.saturating_sub(1), row, row.saturating_add(1)];
                    let cols = [col.saturating_sub(1), col, col.saturating_add(1)];
                    let mut values = rows
                        .into_iter()
                        .flat_map(|r| cols.into_iter().map(move |c| (c, r)))
                        .map(|(c, r)| self.at(c, r, ch));
                    next.push(reduce(&mut values));
                }
            }
        }
        next
    }

    /// 3x3 box blur with edge clamping.
    fn smooth(&mut self) {
        self.cells = self.neighbourhood(|values| values.sum::<f32>() / 9.0);
    }

    /// Bilinear background value at pixel centre `(x, y)`.
    fn sample(&self, x: f32, y: f32, channel: usize) -> f32 {
        let gx = (x / self.cell - 0.5).max(0.0);
        let gy = (y / self.cell - 0.5).max(0.0);
        let (fx, fy) = (gx.fract(), gy.fract());
        let c0 = u32_to_usize(f32_to_u32(gx.floor()));
        let r0 = u32_to_usize(f32_to_u32(gy.floor()));
        let (c1, r1) = (c0.saturating_add(1), r0.saturating_add(1));
        let lerp = |a: f32, b: f32, t: f32| (b - a).mul_add(t, a);
        let top = lerp(self.at(c0, r0, channel), self.at(c1, r0, channel), fx);
        let bottom = lerp(self.at(c0, r1, channel), self.at(c1, r1, channel), fx);
        lerp(top, bottom, fy)
    }
}

/// Removes shadows and uneven lighting, and turns the paper white.
///
/// The paper brightness is estimated on a coarse grid (the brightest value
/// per cell, then a 3x3 maximum, then smoothed) and each pixel is divided by it. Text and
/// drawings thinner than a grid cell keep their contrast. Large dark areas,
/// such as full-page photos, are lightened as a side effect.
#[must_use]
pub fn normalize_illumination(image: &ImageView<'_>) -> ImageBuffer {
    let channels = image.format().channels();
    let color_channels = channels.min(3);
    let bg = Background::estimate(image, color_channels);
    let mut out = image.to_buffer();
    for (y, row) in out.rows_mut().enumerate() {
        let cy = usize_to_f32(y) + 0.5;
        for (x, px) in row.chunks_exact_mut(channels).enumerate() {
            let cx = usize_to_f32(x) + 0.5;
            for (ch, v) in px.iter_mut().take(color_channels).enumerate() {
                let background = bg.sample(cx, cy, ch).max(1.0);
                *v = f32_to_u8(f32::from(*v) * 255.0 / background);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::PixelFormat;

    #[test]
    fn flattens_a_shadow_gradient() {
        let (w, h) = (192_u32, 96_u32);
        let mut data = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                data.push(120 + u8::try_from(x / 2).unwrap());
            }
        }
        let img = ImageBuffer::try_new(w, h, PixelFormat::Gray8, data).unwrap();
        let out = normalize_illumination(&img.view());
        let (min, max) = out
            .data()
            .iter()
            .fold((255, 0), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        assert!(
            min >= 235,
            "paper should be near white, min {min} max {max}"
        );
    }

    #[test]
    fn keeps_text_dark() {
        let mut img = ImageBuffer::filled(96, 96, PixelFormat::Rgb8, 180).unwrap();
        for row in img.rows_mut().skip(40).take(3) {
            row.fill(40);
        }
        let out = normalize_illumination(&img.view());
        assert!(out.view().pixel(10, 41).unwrap()[0] < 80);
        assert!(out.view().pixel(10, 10).unwrap()[0] > 240);
    }
}
