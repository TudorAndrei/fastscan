use scanner_core::num::{f32_to_u32, u32_to_f32, u32_to_usize, usize_to_f32};
use scanner_core::simd::{narrow, scale_divide, widen};
use scanner_core::{ImageBuffer, ImageView};

/// Number of background cells along the longer side.
const GRID_CELLS: u32 = 32;

/// Box-blur passes over the background grid.
const SMOOTH_PASSES: usize = 2;

/// 3x3 passes of the grid closing. Two passes fill dark marks up to four
/// cells wide and keep the edges of larger dark areas, such as shadows.
const CLOSE_PASSES: usize = 2;

/// Largest ratio by which the 3x3 maximum or the smoothing may raise a cell
/// above the closing.
///
/// Along a gentle light gradient both raise a cell by a few percent, which
/// is kept. At a hard shadow edge they raise the shadow side by much more,
/// and the value is limited there.
const MAX_EDGE_LIFT: f32 = 1.1;

/// Smallest ratio of a background channel to the brightest channel of the
/// same cell. It limits how much a large colored area can be turned white,
/// and still lets tinted light, such as warm room light, be corrected.
const MIN_CHANNEL_RATIO: f32 = 0.5;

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
        bg.close();
        let closed = bg.cells.clone();
        for _ in 0..SMOOTH_PASSES {
            bg.smooth();
        }
        // Smoothing must not carry lit paper far into a hard shadow.
        for (smooth, own) in bg.cells.iter_mut().zip(closed) {
            *smooth = smooth.min(own * MAX_EDGE_LIFT);
        }
        bg.limit_chroma();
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

    /// Morphological closing: [`CLOSE_PASSES`] 3x3 maximum filters, then as
    /// many 3x3 minimum filters.
    ///
    /// The maximum makes small dark marks read as paper. The minimum moves
    /// the edges of large dark areas back to where they were. A maximum
    /// alone pushes bright paper into the side of a shadow, which then
    /// shows as a dark band (a halo) along the shadow edge.
    ///
    /// Each cell takes the larger of the closing and a single 3x3 maximum,
    /// except where the maximum is more than [`MAX_EDGE_LIFT`] times the
    /// closing. There the cell is beside a large dark area and takes the closing.
    fn close(&mut self) {
        let max = |values: &mut dyn Iterator<Item = f32>| values.fold(0.0, f32::max);
        let min = |values: &mut dyn Iterator<Item = f32>| values.fold(f32::INFINITY, f32::min);
        let dilated = self.neighbourhood(max);
        self.cells.clone_from(&dilated);
        for _ in 1..CLOSE_PASSES {
            self.cells = self.neighbourhood(max);
        }
        for _ in 0..CLOSE_PASSES {
            self.cells = self.neighbourhood(min);
        }
        for (closed, lifted) in self.cells.iter_mut().zip(dilated) {
            if lifted <= *closed * MAX_EDGE_LIFT {
                *closed = closed.max(lifted);
            }
        }
    }

    /// Raises each channel to at least [`MIN_CHANNEL_RATIO`] of the brightest
    /// channel of its cell, so dividing does not erase strong colors.
    fn limit_chroma(&mut self) {
        if self.channels < 2 {
            return;
        }
        for cell in self.cells.chunks_exact_mut(self.channels) {
            let floor = cell.iter().copied().fold(0.0, f32::max) * MIN_CHANNEL_RATIO;
            for v in cell {
                *v = v.max(floor);
            }
        }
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

    /// Grid cells around pixel centre `p` along one axis and the weight of the second.
    fn position(&self, p: f32, cells: usize) -> (usize, usize, f32) {
        let g = (p / self.cell - 0.5).max(0.0);
        let last = cells.saturating_sub(1);
        let c0 = u32_to_usize(f32_to_u32(g.floor())).min(last);
        (c0, c0.saturating_add(1).min(last), g.fract())
    }

    /// Writes the background row at pixel row centre `y`, one value per cell and channel.
    fn grid_row(&self, y: f32, out: &mut [f32]) {
        let (r0, r1, fy) = self.position(y, self.rows);
        let (top, bottom) = (self.row(r0), self.row(r1));
        for ((o, t), b) in out.iter_mut().zip(top).zip(bottom) {
            *o = lerp(*t, *b, fy);
        }
    }

    fn row(&self, row: usize) -> &[f32] {
        let len = self.cols.saturating_mul(self.channels);
        let start = row.saturating_mul(len);
        self.cells
            .get(start..start.saturating_add(len))
            .unwrap_or_default()
    }
}

#[expect(
    clippy::suboptimal_flops,
    reason = "WASM has no fused multiply-add; mul_add becomes a slow libm call"
)]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Per-row buffers of [`normalize_illumination`].
struct Scratch {
    grid: Vec<f32>,
    background: Vec<f32>,
    values: Vec<f32>,
}

/// Removes shadows and uneven lighting, and turns the paper white.
///
/// The paper brightness is estimated on a coarse grid (the brightest value
/// per cell, then a closing that fills dark marks up to four cells wide,
/// then smoothed) and each pixel is divided by it. Text and drawings thinner
/// than a grid cell keep their contrast. The closing keeps the edge of a
/// hard shadow in place, which limits dark bands along it. Each background
/// channel stays at least half of the brightest one, so a large colored area
/// keeps its hue. Large dark areas, such as full-page photos, are still
/// lightened as a side effect.
#[must_use]
pub fn normalize_illumination(image: &ImageView<'_>) -> ImageBuffer {
    let channels = image.format().channels();
    let color_channels = channels.min(3);
    let bg = Background::estimate(image, color_channels);
    // Column cells and weights are the same for every row.
    let columns: Vec<_> = (0..u32_to_usize(image.width()))
        .map(|x| bg.position(usize_to_f32(x) + 0.5, bg.cols))
        .collect();
    let row_len = columns.len().saturating_mul(channels);
    let scratch = || Scratch {
        grid: vec![0.0; bg.cols.saturating_mul(color_channels)],
        // Alpha keeps 255, so `v * 255 / 255` leaves it exactly as it was.
        background: vec![255.0; row_len],
        values: vec![0.0; row_len],
    };
    let mut out = image.to_buffer();
    out.for_each_row_mut(scratch, |s, y, row| {
        let Scratch {
            grid,
            background,
            values,
        } = s;
        bg.grid_row(usize_to_f32(y) + 0.5, grid);
        for (px, &(c0, c1, fx)) in background.chunks_exact_mut(channels).zip(&columns) {
            let left = grid
                .get(c0.saturating_mul(color_channels)..)
                .unwrap_or_default();
            let right = grid
                .get(c1.saturating_mul(color_channels)..)
                .unwrap_or_default();
            for ((b, l), r) in px.iter_mut().take(color_channels).zip(left).zip(right) {
                *b = lerp(*l, *r, fx).max(1.0);
            }
        }
        // `v * 255 / background`, rounded once.
        widen(row, values);
        scale_divide(values, background, 255.0);
        narrow(values, row);
    });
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
    fn hard_shadow_edge_has_no_dark_band() {
        // Lit paper on the left, a hard shadow on the right; cells are 8 px.
        let mut img = ImageBuffer::filled(256, 128, PixelFormat::Gray8, 220).unwrap();
        for row in img.rows_mut() {
            row[128..].fill(110);
        }
        for row in img.rows_mut().skip(60).take(2) {
            row[..128].fill(40);
            row[128..].fill(20);
        }
        let out = normalize_illumination(&img.view());
        let v = out.view();
        // The edge is at x 128. The old 3x3 maximum left 172 at x 136 and
        // 243 at x 152.
        for (x, least) in [(136, 220), (152, 250), (200, 250)] {
            let paper = v.pixel(x, 20).unwrap()[0];
            assert!(paper >= least, "shadow paper at x {x}: {paper}");
        }
        assert!(v.pixel(200, 60).unwrap()[0] < 80, "ink in the shadow");
        assert!(v.pixel(60, 60).unwrap()[0] < 80, "ink in the light");
    }

    #[test]
    fn large_colored_area_keeps_its_hue() {
        let mut img = ImageBuffer::filled(192, 192, PixelFormat::Rgb8, 235).unwrap();
        for row in img.rows_mut().skip(32).take(128) {
            for px in row[32 * 3..160 * 3].as_chunks_mut::<3>().0 {
                px.copy_from_slice(&[200, 40, 40]);
            }
        }
        let out = normalize_illumination(&img.view());
        let px = out.view().pixel(96, 96).unwrap().to_vec();
        assert!(px[0] > 240 && px[1] < 140 && px[2] < 140, "{px:?}");
        assert!(out.view().pixel(8, 8).unwrap().iter().all(|&c| c > 240));
    }

    #[test]
    fn wide_dark_mark_stays_dark() {
        // A bar four cells (32 px) tall, wider than one 3x3 maximum can fill.
        let mut img = ImageBuffer::filled(256, 256, PixelFormat::Gray8, 200).unwrap();
        for row in img.rows_mut().skip(96).take(32) {
            row[32..224].fill(30);
        }
        let out = normalize_illumination(&img.view());
        for y in [100, 112, 124] {
            let ink = out.view().pixel(128, y).unwrap()[0];
            assert!(ink < 60, "row {y}: {ink}");
        }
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
