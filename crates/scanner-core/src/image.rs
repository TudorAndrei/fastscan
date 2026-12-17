use crate::error::ImageDefect;
use crate::num::u32_to_usize;

/// Memory layout of one pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
pub enum PixelFormat {
    /// One 8-bit luminance channel.
    Gray8,
    /// Three 8-bit channels: red, green, blue.
    Rgb8,
    /// Four 8-bit channels: red, green, blue, alpha.
    Rgba8,
}

impl PixelFormat {
    /// Returns the number of bytes per pixel.
    #[must_use]
    pub const fn channels(self) -> usize {
        match self {
            Self::Gray8 => 1,
            Self::Rgb8 => 3,
            Self::Rgba8 => 4,
        }
    }
}

/// Checks the layout and returns the number of bytes in one pixel row.
fn validate_layout(
    width: u32,
    height: u32,
    stride: usize,
    format: PixelFormat,
    len: usize,
) -> Result<usize, ImageDefect> {
    if width == 0 || height == 0 {
        return Err(ImageDefect::ZeroDimension);
    }
    let row_bytes = u32_to_usize(width)
        .checked_mul(format.channels())
        .ok_or(ImageDefect::SizeOverflow)?;
    if stride < row_bytes {
        return Err(ImageDefect::StrideTooSmall);
    }
    let required = stride
        .checked_mul(u32_to_usize(height).saturating_sub(1))
        .and_then(|n| n.checked_add(row_bytes))
        .ok_or(ImageDefect::SizeOverflow)?;
    if len < required {
        return Err(ImageDefect::BufferTooSmall);
    }
    Ok(row_bytes)
}

/// Returns the BT.601 luma of an RGB triple.
#[must_use]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the weighted sum is at most 255 * 256 + 128, which fits in u32"
)]
pub fn luma(r: u8, g: u8, b: u8) -> u8 {
    let sum = 77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b) + 128;
    u8::try_from(sum >> 8).unwrap_or(u8::MAX)
}

/// A borrowed, validated image with an arbitrary row stride.
///
/// Use a view to read pixel data from a caller-owned buffer, such as a
/// camera frame in WASM memory, without a copy.
#[derive(Debug, Clone, Copy)]
pub struct ImageView<'a> {
    width: u32,
    height: u32,
    stride: usize,
    row_bytes: usize,
    format: PixelFormat,
    data: &'a [u8],
}

impl<'a> ImageView<'a> {
    /// Creates a view over tightly packed rows.
    ///
    /// # Errors
    ///
    /// Returns [`ImageDefect`] if the dimensions are zero or `data` is too short.
    pub fn try_new(
        width: u32,
        height: u32,
        format: PixelFormat,
        data: &'a [u8],
    ) -> Result<Self, ImageDefect> {
        let stride = u32_to_usize(width)
            .checked_mul(format.channels())
            .ok_or(ImageDefect::SizeOverflow)?;
        Self::with_stride(width, height, stride, format, data)
    }

    /// Creates a view whose rows start `stride` bytes apart.
    ///
    /// # Errors
    ///
    /// Returns [`ImageDefect`] if the dimensions are zero, the stride is
    /// shorter than a row, or `data` is too short.
    pub fn with_stride(
        width: u32,
        height: u32,
        stride: usize,
        format: PixelFormat,
        data: &'a [u8],
    ) -> Result<Self, ImageDefect> {
        let row_bytes = validate_layout(width, height, stride, format, data.len())?;
        Ok(Self {
            width,
            height,
            stride,
            row_bytes,
            format,
            data,
        })
    }

    /// Returns the width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Returns the height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns the distance in bytes between the starts of two rows.
    #[must_use]
    pub const fn stride(&self) -> usize {
        self.stride
    }

    /// Returns the pixel format.
    #[must_use]
    pub const fn format(&self) -> PixelFormat {
        self.format
    }

    /// Returns the pixel rows from top to bottom, each without stride padding.
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &'a [u8]> + use<'a> {
        let row_bytes = self.row_bytes;
        let data: &'a [u8] = self.data;
        // Validation guarantees `height` chunks of at least `row_bytes` each.
        data.chunks(self.stride)
            .take(u32_to_usize(self.height))
            .map(move |row| row.get(..row_bytes).unwrap_or(row))
    }

    /// Returns the channel bytes of the pixel at `(x, y)`, or `None` outside the image.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<&'a [u8]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let channels = self.format.channels();
        let start = u32_to_usize(y)
            .checked_mul(self.stride)?
            .checked_add(u32_to_usize(x).checked_mul(channels)?)?;
        self.data.get(start..start.checked_add(channels)?)
    }

    /// Copies the view into an owned, tightly packed buffer.
    #[must_use]
    pub fn to_buffer(&self) -> ImageBuffer {
        let mut data = Vec::with_capacity(self.row_bytes.saturating_mul(u32_to_usize(self.height)));
        for row in self.rows() {
            data.extend_from_slice(row);
        }
        ImageBuffer {
            width: self.width,
            height: self.height,
            format: self.format,
            data,
        }
    }

    /// Converts the view to an 8-bit grayscale buffer using BT.601 luma weights.
    #[must_use]
    pub fn to_gray(&self) -> ImageBuffer {
        self.convert(PixelFormat::Gray8)
    }

    /// Converts the view to an 8-bit RGB buffer, dropping any alpha channel.
    #[must_use]
    pub fn to_rgb(&self) -> ImageBuffer {
        self.convert(PixelFormat::Rgb8)
    }

    /// Converts the view to `target`; alpha is dropped or set opaque.
    #[must_use]
    pub fn convert(&self, target: PixelFormat) -> ImageBuffer {
        if target == self.format {
            return self.to_buffer();
        }
        let pixels = u32_to_usize(self.width).saturating_mul(u32_to_usize(self.height));
        let mut data = Vec::with_capacity(pixels.saturating_mul(target.channels()));
        for row in self.rows() {
            for px in row.chunks_exact(self.format.channels()) {
                let (r, g, b) = match *px {
                    [v] => (v, v, v),
                    [r, g, b] | [r, g, b, _] => (r, g, b),
                    _ => (0, 0, 0),
                };
                match target {
                    PixelFormat::Gray8 => data.push(luma(r, g, b)),
                    PixelFormat::Rgb8 => data.extend_from_slice(&[r, g, b]),
                    PixelFormat::Rgba8 => data.extend_from_slice(&[r, g, b, u8::MAX]),
                }
            }
        }
        ImageBuffer {
            width: self.width,
            height: self.height,
            format: target,
            data,
        }
    }
}

/// An owned, validated image with tightly packed rows.
#[derive(Clone, PartialEq, Eq)]
pub struct ImageBuffer {
    width: u32,
    height: u32,
    format: PixelFormat,
    data: Vec<u8>,
}

impl std::fmt::Debug for ImageBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageBuffer")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("format", &self.format)
            .field("bytes", &self.data.len())
            .finish()
    }
}

impl ImageBuffer {
    /// Wraps tightly packed pixel data.
    ///
    /// Extra bytes after the last row are discarded.
    ///
    /// # Errors
    ///
    /// Returns [`ImageDefect`] if the dimensions are zero or `data` is too short.
    pub fn try_new(
        width: u32,
        height: u32,
        format: PixelFormat,
        mut data: Vec<u8>,
    ) -> Result<Self, ImageDefect> {
        let stride = u32_to_usize(width)
            .checked_mul(format.channels())
            .ok_or(ImageDefect::SizeOverflow)?;
        let row_bytes = validate_layout(width, height, stride, format, data.len())?;
        data.truncate(row_bytes.saturating_mul(u32_to_usize(height)));
        Ok(Self {
            width,
            height,
            format,
            data,
        })
    }

    /// Creates an image with every byte set to `value`.
    ///
    /// # Errors
    ///
    /// Returns [`ImageDefect`] if the dimensions are zero or the size overflows.
    pub fn filled(
        width: u32,
        height: u32,
        format: PixelFormat,
        value: u8,
    ) -> Result<Self, ImageDefect> {
        if width == 0 || height == 0 {
            return Err(ImageDefect::ZeroDimension);
        }
        let len = u32_to_usize(width)
            .checked_mul(u32_to_usize(height))
            .and_then(|n| n.checked_mul(format.channels()))
            .ok_or(ImageDefect::SizeOverflow)?;
        Self::try_new(width, height, format, vec![value; len])
    }

    /// Returns a borrowed view of this image.
    #[must_use]
    pub const fn view(&self) -> ImageView<'_> {
        ImageView {
            width: self.width,
            height: self.height,
            stride: self.row_bytes(),
            row_bytes: self.row_bytes(),
            format: self.format,
            data: self.data.as_slice(),
        }
    }

    /// Returns the width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Returns the height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns the pixel format.
    #[must_use]
    pub const fn format(&self) -> PixelFormat {
        self.format
    }

    /// Returns the number of bytes in one row.
    #[must_use]
    pub const fn row_bytes(&self) -> usize {
        u32_to_usize(self.width).saturating_mul(self.format.channels())
    }

    /// Returns the packed pixel bytes.
    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Returns the packed pixel bytes for in-place editing.
    #[must_use]
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// Returns mutable pixel rows from top to bottom.
    pub fn rows_mut(&mut self) -> std::slice::ChunksExactMut<'_, u8> {
        let row_bytes = self.row_bytes();
        self.data.chunks_exact_mut(row_bytes)
    }

    /// Runs `op(scratch, y, row)` on every row, with `scratch` made by `init`.
    ///
    /// With the `parallel` feature the rows run on the rayon thread pool and
    /// each worker thread makes its own scratch value; otherwise they run in
    /// order on the calling thread. `op` must not depend on the row order.
    pub fn for_each_row_mut<S, I, F>(&mut self, init: I, op: F)
    where
        I: Fn() -> S + Sync + Send,
        F: Fn(&mut S, usize, &mut [u8]) + Sync + Send,
    {
        let row_bytes = self.row_bytes().max(1);
        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSliceMut};
            self.data
                .par_chunks_exact_mut(row_bytes)
                .enumerate()
                .for_each_init(init, |scratch, (y, row)| op(scratch, y, row));
        }
        #[cfg(not(feature = "parallel"))]
        {
            let mut scratch = init();
            for (y, row) in self.data.chunks_exact_mut(row_bytes).enumerate() {
                op(&mut scratch, y, row);
            }
        }
    }

    /// Consumes the image and returns its packed pixel bytes.
    #[must_use]
    pub fn into_data(self) -> Vec<u8> {
        self.data
    }
}

impl<'a> From<&'a ImageBuffer> for ImageView<'a> {
    fn from(image: &'a ImageBuffer) -> Self {
        image.view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_short_buffer() {
        let err = ImageView::try_new(4, 4, PixelFormat::Rgb8, &[0; 47]).unwrap_err();
        assert_eq!(err, ImageDefect::BufferTooSmall);
    }

    #[test]
    fn rejects_small_stride() {
        let err = ImageView::with_stride(4, 2, 11, PixelFormat::Rgb8, &[0; 64]).unwrap_err();
        assert_eq!(err, ImageDefect::StrideTooSmall);
    }

    #[test]
    fn rejects_zero_dimension() {
        let err = ImageBuffer::try_new(0, 3, PixelFormat::Gray8, vec![]).unwrap_err();
        assert_eq!(err, ImageDefect::ZeroDimension);
    }

    #[test]
    fn strided_rows_skip_padding() {
        let data = [1, 2, 0xEE, 3, 4, 0xEE];
        let view = ImageView::with_stride(2, 2, 3, PixelFormat::Gray8, &data).unwrap();
        let rows: Vec<&[u8]> = view.rows().collect();
        assert_eq!(rows, vec![&[1, 2][..], &[3, 4][..]]);
        assert_eq!(view.to_buffer().data(), &[1, 2, 3, 4]);
    }

    #[test]
    fn last_row_needs_no_padding() {
        let data = [1, 2, 0xEE, 3, 4];
        assert!(ImageView::with_stride(2, 2, 3, PixelFormat::Gray8, &data).is_ok());
    }

    #[test]
    fn gray_conversion_keeps_neutral_tones() {
        let rgb =
            ImageBuffer::try_new(2, 1, PixelFormat::Rgb8, vec![0, 0, 0, 200, 200, 200]).unwrap();
        assert_eq!(rgb.view().to_gray().data(), &[0, 200]);
    }

    #[test]
    fn pixel_outside_is_none() {
        let img = ImageBuffer::filled(2, 2, PixelFormat::Rgba8, 7).unwrap();
        assert_eq!(img.view().pixel(1, 1), Some(&[7, 7, 7, 7][..]));
        assert_eq!(img.view().pixel(2, 0), None);
    }

    proptest::proptest! {
        #[test]
        fn luma_is_bounded_by_channels(r: u8, g: u8, b: u8) {
            let y = luma(r, g, b);
            let lo = r.min(g).min(b);
            let hi = r.max(g).max(b);
            proptest::prop_assert!(y >= lo.saturating_sub(1) && y <= hi.saturating_add(1));
        }
    }
}
