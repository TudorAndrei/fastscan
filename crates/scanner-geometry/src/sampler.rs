use scanner_core::ImageView;
use scanner_core::num::{f32_floor_to_i64, f32_to_u8};

/// Reads pixels with edge clamping and interpolation.
pub struct Sampler<'a> {
    rows: Vec<&'a [u8]>,
    channels: usize,
    max_x: i64,
    max_y: i64,
}

/// Catmull-Rom cubic weights for a fractional offset `t` in `0..1`.
fn cubic_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        (2.0f32.mul_add(t2, -t3) - t) * 0.5,
        1.5f32.mul_add(t3, (-2.5f32).mul_add(t2, 1.0)),
        (-1.5f32).mul_add(t3, 2.0f32.mul_add(t2, 0.5 * t)),
        (t3 - t2) * 0.5,
    ]
}

impl<'a> Sampler<'a> {
    pub fn new(image: &ImageView<'a>) -> Self {
        Self {
            rows: image.rows().collect(),
            channels: image.format().channels(),
            max_x: i64::from(image.width()).saturating_sub(1),
            max_y: i64::from(image.height()).saturating_sub(1),
        }
    }

    pub const fn channels(&self) -> usize {
        self.channels
    }

    /// Returns row `y`, clamped to the nearest edge row.
    fn row(&self, y: i64) -> &'a [u8] {
        let yi = usize::try_from(y.clamp(0, self.max_y)).unwrap_or(0);
        self.rows.get(yi).copied().unwrap_or_default()
    }

    /// Returns the pixel at column `x` of `row`, clamped to the nearest edge pixel.
    fn tap(&self, row: &'a [u8], x: i64) -> &'a [u8] {
        let xi = usize::try_from(x.clamp(0, self.max_x)).unwrap_or(0);
        let start = xi.saturating_mul(self.channels);
        row.get(start..start.saturating_add(self.channels))
            .unwrap_or_default()
    }

    /// Writes the weighted sum of a `taps` grid starting at `(x0, y0)` into `out`.
    #[expect(
        clippy::suboptimal_flops,
        reason = "WASM has no fused multiply-add; mul_add becomes a slow libm call"
    )]
    fn blend<const N: usize>(&self, x0: i64, y0: i64, wx: [f32; N], wy: [f32; N], out: &mut [u8]) {
        let mut acc = [0.0f32; 4];
        for (dy, wy) in (0_i64..).zip(wy) {
            let row = self.row(y0.saturating_add(dy));
            for (dx, wx) in (0_i64..).zip(wx) {
                let weight = wx * wy;
                for (a, v) in acc.iter_mut().zip(self.tap(row, x0.saturating_add(dx))) {
                    *a += weight * f32::from(*v);
                }
            }
        }
        for (o, a) in out.iter_mut().zip(acc) {
            *o = f32_to_u8(a);
        }
    }

    /// Samples at continuous position `(x, y)`, with pixel centres at `i + 0.5`.
    pub fn bilinear(&self, x: f32, y: f32, out: &mut [u8]) {
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        self.blend(
            f32_floor_to_i64(x),
            f32_floor_to_i64(y),
            [1.0 - fx, fx],
            [1.0 - fy, fy],
            out,
        );
    }

    /// Samples with a Catmull-Rom bicubic kernel at `(x, y)`.
    pub fn bicubic(&self, x: f32, y: f32, out: &mut [u8]) {
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let x0 = f32_floor_to_i64(x).saturating_sub(1);
        let y0 = f32_floor_to_i64(y).saturating_sub(1);
        self.blend(x0, y0, cubic_weights(fx), cubic_weights(fy), out);
    }
}

impl std::fmt::Debug for Sampler<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sampler")
            .field("rows", &self.rows.len())
            .field("channels", &self.channels)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::PixelFormat;

    #[test]
    fn cubic_weights_sum_to_one() {
        for t in [0.0, 0.25, 0.5, 0.9] {
            let sum: f32 = cubic_weights(t).iter().sum();
            assert!((sum - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn bilinear_hits_pixel_centres_exactly() {
        let data = [10, 20, 30, 40];
        let view = ImageView::try_new(2, 2, PixelFormat::Gray8, &data).unwrap();
        let s = Sampler::new(&view);
        let mut out = [0];
        s.bilinear(1.5, 0.5, &mut out);
        assert_eq!(out, [20]);
        s.bilinear(1.0, 1.0, &mut out);
        assert_eq!(out, [25]);
    }
}
