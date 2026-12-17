//! Image preprocessing: bilinear resampling into normalised CHW tensors.
//!
//! PaddleOCR models take BGR input (the OpenCV channel order), so the
//! samplers write channel 0 = blue, 1 = green, 2 = red.

use scanner_core::num::{f32_to_u32, u32_to_f32, u32_to_usize, usize_to_f32};
use scanner_core::{ImageBuffer, PixelFormat};

/// A rectangle in source pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width, at least one pixel.
    pub width: f32,
    /// Height, at least one pixel.
    pub height: f32,
}

/// Per-channel normalisation `(v / 255 - mean) / std`, in BGR order.
#[derive(Debug, Clone, Copy)]
pub struct Normalize {
    /// Mean per channel.
    pub mean: [f32; 3],
    /// Standard deviation per channel.
    pub std: [f32; 3],
}

/// A tightly packed RGB image.
#[derive(Debug)]
pub struct Rgb<'a> {
    width: u32,
    height: u32,
    data: &'a [u8],
}

impl<'a> Rgb<'a> {
    /// Wraps an RGB buffer. Returns `None` for any other pixel format.
    pub fn new(image: &'a ImageBuffer) -> Option<Self> {
        (image.format() == PixelFormat::Rgb8).then(|| Self {
            width: image.width(),
            height: image.height(),
            data: image.data(),
        })
    }

    /// Width in pixels.
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// The whole image as a region.
    pub const fn full(&self) -> Region {
        Region {
            x: 0.0,
            y: 0.0,
            width: u32_to_f32(self.width),
            height: u32_to_f32(self.height),
        }
    }

    /// Returns the RGB bytes at `(x, y)`; coordinates are clamped to the image.
    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let x = u32_to_usize(x.min(self.width.saturating_sub(1)));
        let y = u32_to_usize(y.min(self.height.saturating_sub(1)));
        let start = y
            .saturating_mul(u32_to_usize(self.width))
            .saturating_add(x)
            .saturating_mul(3);
        match self.data.get(start..start.saturating_add(3)) {
            Some(&[red, green, blue]) => [red, green, blue],
            _ => [0; 3],
        }
    }

    /// Bilinear sample at continuous source coordinates (pixel centres at `n + 0.5`).
    fn sample(&self, sx: f32, sy: f32) -> [f32; 3] {
        let max_x = u32_to_f32(self.width.saturating_sub(1));
        let max_y = u32_to_f32(self.height.saturating_sub(1));
        let fx = (sx - 0.5).clamp(0.0, max_x);
        let fy = (sy - 0.5).clamp(0.0, max_y);
        let x0 = f32_to_u32(fx.floor());
        let y0 = f32_to_u32(fy.floor());
        let tx = fx - u32_to_f32(x0);
        let ty = fy - u32_to_f32(y0);
        let p00 = self.pixel(x0, y0);
        let p10 = self.pixel(x0.saturating_add(1), y0);
        let p01 = self.pixel(x0, y0.saturating_add(1));
        let p11 = self.pixel(x0.saturating_add(1), y0.saturating_add(1));
        let mut out = [0.0; 3];
        for (c, value) in out.iter_mut().enumerate() {
            let at = |p: [u8; 3]| f32::from(p.get(c).copied().unwrap_or(0));
            let top = at(p00).mul_add(1.0 - tx, at(p10) * tx);
            let bottom = at(p01).mul_add(1.0 - tx, at(p11) * tx);
            *value = top.mul_add(1.0 - ty, bottom * ty);
        }
        out
    }
}

/// Destination of [`resample`]: one CHW image inside a larger NCHW buffer.
#[derive(Debug)]
pub struct Target<'a> {
    /// The CHW planes of one image: `3 * height * stride` values.
    pub planes: &'a mut [f32],
    /// Plane height in pixels.
    pub height: usize,
    /// Row length in values; at least the sampled width.
    pub stride: usize,
}

/// Resamples `region` of `src` to `width × target.height` pixels and writes
/// normalised BGR values into the left part of `target`.
pub fn resample(
    src: &Rgb<'_>,
    region: Region,
    width: usize,
    target: &mut Target<'_>,
    norm: &Normalize,
) {
    let height = target.height;
    let plane = height.saturating_mul(target.stride);
    let scale_x = region.width / usize_to_f32(width.max(1));
    let scale_y = region.height / usize_to_f32(height.max(1));
    for dy in 0..height {
        let sy = (usize_to_f32(dy) + 0.5).mul_add(scale_y, region.y);
        let row = dy.saturating_mul(target.stride);
        for dx in 0..width.min(target.stride) {
            let sx = (usize_to_f32(dx) + 0.5).mul_add(scale_x, region.x);
            let [r, g, b] = src.sample(sx, sy);
            let offset = row.saturating_add(dx);
            for (channel, value) in [b, g, r].into_iter().enumerate() {
                let index = plane.saturating_mul(channel).saturating_add(offset);
                if let (Some(slot), Some(mean), Some(std)) = (
                    target.planes.get_mut(index),
                    norm.mean.get(channel),
                    norm.std.get(channel),
                ) {
                    *slot = (value / 255.0 - mean) / std;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: Normalize = Normalize {
        mean: [0.0; 3],
        std: [1.0 / 255.0; 3],
    };

    fn assert_close(actual: &[f32], expected: &[f32]) {
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-3, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn writes_bgr_planes_and_leaves_padding() {
        // 2 × 1 image: red, blue.
        let image =
            ImageBuffer::try_new(2, 1, PixelFormat::Rgb8, vec![255, 0, 0, 0, 0, 255]).unwrap();
        let src = Rgb::new(&image).unwrap();
        let mut planes = vec![-1.0; 3 * 3];
        let mut target = Target {
            planes: &mut planes,
            height: 1,
            stride: 3,
        };
        resample(&src, src.full(), 2, &mut target, &IDENTITY);
        // Blue plane, green plane, red plane; the third column is padding.
        assert_close(
            &planes,
            &[0.0, 255.0, -1.0, 0.0, 0.0, -1.0, 255.0, 0.0, -1.0],
        );
    }

    #[test]
    fn downscaling_averages_neighbours() {
        let image =
            ImageBuffer::try_new(2, 1, PixelFormat::Rgb8, vec![0, 0, 0, 200, 200, 200]).unwrap();
        let src = Rgb::new(&image).unwrap();
        let mut planes = vec![0.0; 3];
        let mut target = Target {
            planes: &mut planes,
            height: 1,
            stride: 1,
        };
        resample(&src, src.full(), 1, &mut target, &IDENTITY);
        assert_close(&planes, &[100.0; 3]);
    }

    #[test]
    fn rejects_non_rgb_buffers() {
        let image = ImageBuffer::try_new(1, 1, PixelFormat::Gray8, vec![0]).unwrap();
        assert!(Rgb::new(&image).is_none());
    }
}
