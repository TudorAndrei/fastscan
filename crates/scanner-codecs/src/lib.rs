//! Image decoding and encoding with resource limits.
//!
//! [`decode`] reads JPEG, PNG and WebP, rejects oversized images before it
//! allocates pixel memory (decompression-bomb protection), and applies the
//! EXIF orientation that phone cameras write. [`encode`] writes JPEG, PNG
//! or lossless WebP.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader};
use scanner_core::num::{f32_to_u32, u32_to_f32};
use scanner_core::{ImageBuffer, ImageView, Limits, PixelFormat, ScannerError};

/// Output file format for [`encode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum EncodeFormat {
    /// Baseline JPEG; `quality` is 1 to 100.
    Jpeg {
        /// Compression quality, 1 to 100.
        quality: u8,
    },
    /// Lossless PNG.
    Png,
    /// Lossless WebP.
    WebpLossless,
}

impl EncodeFormat {
    /// Default JPEG quality for processed pages.
    pub const DEFAULT_JPEG_QUALITY: u8 = 85;

    /// Returns the MIME type of the format.
    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg { .. } => "image/jpeg",
            Self::Png => "image/png",
            Self::WebpLossless => "image/webp",
        }
    }
}

impl Default for EncodeFormat {
    fn default() -> Self {
        Self::Jpeg {
            quality: Self::DEFAULT_JPEG_QUALITY,
        }
    }
}

/// Container format of encoded image bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[non_exhaustive]
pub enum ContainerFormat {
    /// JPEG / JFIF.
    Jpeg,
    /// PNG.
    Png,
    /// WebP.
    Webp,
}

/// Header information read by [`probe`] without decoding pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageInfo {
    /// Container format.
    pub container: ContainerFormat,
    /// Width in pixels, before EXIF orientation.
    pub width: u32,
    /// Height in pixels, before EXIF orientation.
    pub height: u32,
    /// Pixel format the decoder will produce.
    pub format: PixelFormat,
}

/// Reads the format and dimensions of encoded image bytes.
///
/// # Errors
///
/// Returns [`ScannerError::UnsupportedFormat`] if the bytes are not JPEG,
/// PNG or WebP, or [`ScannerError::EncodingFailed`] if the header is corrupt.
pub fn probe(bytes: &[u8]) -> Result<ImageInfo, ScannerError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ScannerError::UnsupportedFormat)?;
    let container = match reader.format() {
        Some(image::ImageFormat::Jpeg) => ContainerFormat::Jpeg,
        Some(image::ImageFormat::Png) => ContainerFormat::Png,
        Some(image::ImageFormat::WebP) => ContainerFormat::Webp,
        _ => return Err(ScannerError::UnsupportedFormat),
    };
    let decoder = reader.into_decoder().map_err(|e| map_decode_error(&e))?;
    let (width, height) = decoder.dimensions();
    let color = decoder.color_type();
    let format = if color.has_alpha() {
        PixelFormat::Rgba8
    } else if color.has_color() {
        PixelFormat::Rgb8
    } else {
        PixelFormat::Gray8
    };
    Ok(ImageInfo {
        container,
        width,
        height,
        format,
    })
}

/// Decodes an encoded image, honouring `limits` and EXIF orientation.
///
/// Dimensions are read from the header and checked before any pixel
/// memory is allocated. Images with 16-bit or float samples are converted
/// to 8 bits.
///
/// # Errors
///
/// - [`ScannerError::UnsupportedFormat`] if the bytes are not JPEG, PNG or WebP.
/// - [`ScannerError::ImageTooLarge`] if the dimensions exceed `limits`.
/// - [`ScannerError::EncodingFailed`] if the data is corrupt.
pub fn decode(bytes: &[u8], limits: &Limits) -> Result<ImageBuffer, ScannerError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ScannerError::UnsupportedFormat)?;
    if reader.format().is_none() {
        return Err(ScannerError::UnsupportedFormat);
    }
    // Only the allocation cap goes to the decoder. The dimension check below
    // reads the header first, so it reports `ImageTooLarge` with the size.
    let mut decoder_limits = image::Limits::default();
    decoder_limits.max_alloc = Some(limits.max_pixels.saturating_mul(8));
    reader.limits(decoder_limits);

    let mut decoder = reader.into_decoder().map_err(|e| map_decode_error(&e))?;
    let (width, height) = decoder.dimensions();
    limits.check_dimensions(width, height)?;
    let orientation = decoder.orientation().map_err(|e| map_decode_error(&e))?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| map_decode_error(&e))?;
    image.apply_orientation(orientation);
    from_dynamic(image)
}

const fn map_decode_error(err: &image::ImageError) -> ScannerError {
    match err {
        image::ImageError::Limits(_) => ScannerError::ResourceLimitExceeded,
        image::ImageError::Unsupported(_) => ScannerError::UnsupportedFormat,
        _ => ScannerError::EncodingFailed,
    }
}

fn from_dynamic(image: DynamicImage) -> Result<ImageBuffer, ScannerError> {
    let (w, h) = (image.width(), image.height());
    let (format, data) = match image {
        DynamicImage::ImageLuma8(i) => (PixelFormat::Gray8, i.into_raw()),
        DynamicImage::ImageRgb8(i) => (PixelFormat::Rgb8, i.into_raw()),
        DynamicImage::ImageRgba8(i) => (PixelFormat::Rgba8, i.into_raw()),
        other if other.color().has_alpha() => (PixelFormat::Rgba8, other.into_rgba8().into_raw()),
        other if other.color().has_color() => (PixelFormat::Rgb8, other.into_rgb8().into_raw()),
        other => (PixelFormat::Gray8, other.into_luma8().into_raw()),
    };
    Ok(ImageBuffer::try_new(w, h, format, data)?)
}

fn to_dynamic(image: &ImageView<'_>) -> Result<DynamicImage, ScannerError> {
    let (w, h) = (image.width(), image.height());
    let data = image.to_buffer().into_data();
    match image.format() {
        PixelFormat::Gray8 => image::GrayImage::from_raw(w, h, data).map(DynamicImage::ImageLuma8),
        PixelFormat::Rgb8 => image::RgbImage::from_raw(w, h, data).map(DynamicImage::ImageRgb8),
        PixelFormat::Rgba8 => image::RgbaImage::from_raw(w, h, data).map(DynamicImage::ImageRgba8),
    }
    .ok_or(ScannerError::EncodingFailed)
}

/// Encodes `image` in `format`.
///
/// JPEG has no alpha channel, so RGBA input is flattened to RGB first.
///
/// # Errors
///
/// Returns [`ScannerError::EncodingFailed`] if the encoder fails.
pub fn encode(image: &ImageView<'_>, format: EncodeFormat) -> Result<Vec<u8>, ScannerError> {
    let mut out = Vec::new();
    let (w, h) = (image.width(), image.height());
    let packed;
    let (data, color) = match (format, image.format()) {
        (EncodeFormat::Jpeg { .. }, PixelFormat::Rgba8) => {
            packed = image.to_rgb();
            (packed.data(), ExtendedColorType::Rgb8)
        }
        (_, fmt) => {
            packed = image.to_buffer();
            let color = match fmt {
                PixelFormat::Gray8 => ExtendedColorType::L8,
                PixelFormat::Rgb8 => ExtendedColorType::Rgb8,
                PixelFormat::Rgba8 => ExtendedColorType::Rgba8,
            };
            (packed.data(), color)
        }
    };
    let result = match format {
        EncodeFormat::Jpeg { quality } => {
            JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100))
                .write_image(data, w, h, color)
        }
        EncodeFormat::Png => PngEncoder::new(&mut out).write_image(data, w, h, color),
        EncodeFormat::WebpLossless => {
            WebPEncoder::new_lossless(&mut out).write_image(data, w, h, color)
        }
    };
    result.map_err(|_| ScannerError::EncodingFailed)?;
    Ok(out)
}

/// Shrinks `image` so its longer side is at most `max_side`, keeping its aspect ratio.
///
/// Images already small enough are copied unchanged.
///
/// # Errors
///
/// Returns [`ScannerError::EncodingFailed`] if the conversion fails.
pub fn thumbnail(image: &ImageView<'_>, max_side: u32) -> Result<ImageBuffer, ScannerError> {
    let longest = image.width().max(image.height());
    if longest <= max_side || max_side == 0 {
        return Ok(image.to_buffer());
    }
    let scale = u32_to_f32(max_side) / u32_to_f32(longest);
    let w = f32_to_u32(u32_to_f32(image.width()) * scale).max(1);
    let h = f32_to_u32(u32_to_f32(image.height()) * scale).max(1);
    from_dynamic(to_dynamic(image)?.resize_exact(w, h, FilterType::Triangle))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ImageBuffer {
        let mut img = ImageBuffer::filled(40, 30, PixelFormat::Rgb8, 200).unwrap();
        img.data_mut()[..30].fill(10);
        img
    }

    #[test]
    fn png_round_trip_is_lossless() {
        let img = sample();
        let bytes = encode(&img.view(), EncodeFormat::Png).unwrap();
        assert_eq!(decode(&bytes, &Limits::new()).unwrap(), img);
    }

    #[test]
    fn webp_round_trip_is_lossless() {
        let img = sample();
        let bytes = encode(&img.view(), EncodeFormat::WebpLossless).unwrap();
        assert_eq!(decode(&bytes, &Limits::new()).unwrap(), img);
    }

    #[test]
    fn jpeg_flattens_alpha() {
        let img = ImageBuffer::filled(16, 16, PixelFormat::Rgba8, 128).unwrap();
        let bytes = encode(&img.view(), EncodeFormat::default()).unwrap();
        let back = decode(&bytes, &Limits::new()).unwrap();
        assert_eq!((back.format(), back.width()), (PixelFormat::Rgb8, 16));
    }

    #[test]
    fn rejects_oversized_header() {
        let img = sample();
        let bytes = encode(&img.view(), EncodeFormat::Png).unwrap();
        let tight = Limits {
            max_dimension: 20,
            ..Limits::new()
        };
        assert_eq!(
            decode(&bytes, &tight),
            Err(ScannerError::ImageTooLarge {
                width: 40,
                height: 30
            })
        );
    }

    #[test]
    fn probe_reads_header() {
        let bytes = encode(&sample().view(), EncodeFormat::default()).unwrap();
        let info = probe(&bytes).unwrap();
        assert_eq!(
            info,
            ImageInfo {
                container: ContainerFormat::Jpeg,
                width: 40,
                height: 30,
                format: PixelFormat::Rgb8
            }
        );
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(
            decode(b"not an image", &Limits::new()),
            Err(ScannerError::UnsupportedFormat)
        );
    }

    #[test]
    fn rejects_truncated_png() {
        let bytes = encode(&sample().view(), EncodeFormat::Png).unwrap();
        assert!(decode(&bytes[..bytes.len() / 2], &Limits::new()).is_err());
    }

    #[test]
    fn thumbnail_keeps_aspect() {
        let img = ImageBuffer::filled(400, 200, PixelFormat::Gray8, 9).unwrap();
        let t = thumbnail(&img.view(), 100).unwrap();
        assert_eq!((t.width(), t.height()), (100, 50));
    }
}
