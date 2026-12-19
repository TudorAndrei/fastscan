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

impl Region {
    /// The smallest region that holds every point.
    fn around(points: impl IntoIterator<Item = [f32; 2]>) -> Self {
        let (mut left, mut top, mut right, mut bottom) = (
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        );
        for [x, y] in points {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        Self {
            x: left,
            y: top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        }
    }
}

/// A text line in source pixels as a parallelogram: the top-left corner
/// `origin`, the top edge `along` (left to right) and the left edge `down`
/// (top to bottom). A tilted line is sampled along its own axes, so the
/// crop holds only the line, upright.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Top-left corner.
    pub origin: [f32; 2],
    /// Top edge, from the top-left to the top-right corner.
    pub along: [f32; 2],
    /// Left edge, from the top-left to the bottom-left corner.
    pub down: [f32; 2],
}

impl Frame {
    /// The frame of an axis-aligned region.
    pub const fn axis_aligned(region: Region) -> Self {
        Self {
            origin: [region.x, region.y],
            along: [region.width, 0.0],
            down: [0.0, region.height],
        }
    }

    /// Length of the top edge.
    pub fn width(&self) -> f32 {
        self.along[0].hypot(self.along[1])
    }

    /// Length of the left edge.
    pub fn height(&self) -> f32 {
        self.down[0].hypot(self.down[1])
    }

    /// The point at fraction `u` along and `v` down the frame.
    pub const fn point(&self, u: f32, v: f32) -> [f32; 2] {
        let [x, y] = self.origin;
        [
            self.along[0].mul_add(u, self.down[0].mul_add(v, x)),
            self.along[1].mul_add(u, self.down[1].mul_add(v, y)),
        ]
    }

    /// Axis-aligned bounds of the part of the frame from fraction `start` to
    /// `end` along it.
    pub fn bounds(&self, start: f32, end: f32) -> Region {
        Region::around([
            self.point(start, 0.0),
            self.point(end, 0.0),
            self.point(start, 1.0),
            self.point(end, 1.0),
        ])
    }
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

    /// The whole image as a frame.
    pub const fn full(&self) -> Frame {
        Frame::axis_aligned(Region {
            x: 0.0,
            y: 0.0,
            width: u32_to_f32(self.width),
            height: u32_to_f32(self.height),
        })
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

/// Resamples `frame` of `src` to `width × target.height` pixels and writes
/// normalised BGR values into the left part of `target`.
pub fn resample(
    src: &Rgb<'_>,
    frame: &Frame,
    width: usize,
    target: &mut Target<'_>,
    norm: &Normalize,
) {
    let height = target.height;
    let plane = height.saturating_mul(target.stride);
    let step_u = 1.0 / usize_to_f32(width.max(1));
    let step_v = 1.0 / usize_to_f32(height.max(1));
    for dy in 0..height {
        let fraction_down = (usize_to_f32(dy) + 0.5) * step_v;
        let row = dy.saturating_mul(target.stride);
        for dx in 0..width.min(target.stride) {
            let fraction_along = (usize_to_f32(dx) + 0.5) * step_u;
            let [sx, sy] = frame.point(fraction_along, fraction_down);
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
        resample(&src, &src.full(), 2, &mut target, &IDENTITY);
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
        resample(&src, &src.full(), 1, &mut target, &IDENTITY);
        assert_close(&planes, &[100.0; 3]);
    }

    #[test]
    fn samples_a_tilted_frame_along_its_axes() {
        // 4 × 4 gray ramp: value = 10 * x + 50 * y.
        let data: Vec<u8> = (0..16_u8)
            .flat_map(|i| [10 * (i % 4) + 50 * (i / 4); 3])
            .collect();
        let image = ImageBuffer::try_new(4, 4, PixelFormat::Rgb8, data).unwrap();
        let src = Rgb::new(&image).unwrap();
        // The frame runs down the image: `along` is +y, `down` is -x.
        let frame = Frame {
            origin: [3.5, 0.0],
            along: [0.0, 4.0],
            down: [-2.0, 0.0],
        };
        let mut planes = vec![0.0; 3 * 4];
        let mut target = Target {
            planes: &mut planes,
            height: 1,
            stride: 4,
        };
        resample(&src, &frame, 4, &mut target, &IDENTITY);
        // Samples at the centres of the pixels x = 2, y = 0..4.
        let blue = planes.get(..4).unwrap();
        assert_close(blue, &[20.0, 70.0, 120.0, 170.0]);
        assert_eq!(
            frame.bounds(0.0, 0.5),
            Region {
                x: 1.5,
                y: 0.0,
                width: 2.0,
                height: 2.0
            }
        );
    }

    #[test]
    fn rejects_non_rgb_buffers() {
        let image = ImageBuffer::try_new(1, 1, PixelFormat::Gray8, vec![0]).unwrap();
        assert!(Rgb::new(&image).is_none());
    }
}
