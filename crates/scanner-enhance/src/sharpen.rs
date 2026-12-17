use image::{GrayImage, RgbImage, RgbaImage};
use imageproc::filter::{gaussian_blur_f32, median_filter};
use scanner_core::num::f32_to_u8;
use scanner_core::{ImageBuffer, ImageView, PixelFormat, ScannerError};

/// Runs `op` on `image` as the matching `image` crate type.
fn with_image<F>(image: &ImageView<'_>, op: F) -> Result<ImageBuffer, ScannerError>
where
    F: Fn(Planar) -> Planar,
{
    let (w, h, format) = (image.width(), image.height(), image.format());
    let data = image.to_buffer().into_data();
    let planar = match format {
        PixelFormat::Gray8 => GrayImage::from_raw(w, h, data).map(Planar::Gray),
        PixelFormat::Rgb8 => RgbImage::from_raw(w, h, data).map(Planar::Rgb),
        PixelFormat::Rgba8 => RgbaImage::from_raw(w, h, data).map(Planar::Rgba),
    }
    .ok_or(ScannerError::TransformationFailed)?;
    let raw = match op(planar) {
        Planar::Gray(i) => i.into_raw(),
        Planar::Rgb(i) => i.into_raw(),
        Planar::Rgba(i) => i.into_raw(),
    };
    Ok(ImageBuffer::try_new(w, h, format, raw)?)
}

enum Planar {
    Gray(GrayImage),
    Rgb(RgbImage),
    Rgba(RgbaImage),
}

/// Sharpens `image` with an unsharp mask: `v + amount * (v - blur(v))`.
///
/// `sigma` is the Gaussian blur radius in pixels; 1.0 suits text.
///
/// # Errors
///
/// Returns [`ScannerError::TransformationFailed`] if the image cannot be converted.
pub fn unsharp_mask(
    image: &ImageView<'_>,
    amount: f32,
    sigma: f32,
) -> Result<ImageBuffer, ScannerError> {
    let sigma = sigma.max(0.1);
    let blurred = with_image(image, |p| match p {
        Planar::Gray(i) => Planar::Gray(gaussian_blur_f32(&i, sigma)),
        Planar::Rgb(i) => Planar::Rgb(gaussian_blur_f32(&i, sigma)),
        Planar::Rgba(i) => Planar::Rgba(gaussian_blur_f32(&i, sigma)),
    })?;
    let mut out = image.to_buffer();
    for (v, b) in out.data_mut().iter_mut().zip(blurred.data()) {
        let (v0, b0) = (f32::from(*v), f32::from(*b));
        *v = f32_to_u8(amount.mul_add(v0 - b0, v0));
    }
    Ok(out)
}

/// Removes speckle noise with a median filter of the given `radius`.
///
/// # Errors
///
/// Returns [`ScannerError::TransformationFailed`] if the image cannot be converted.
pub fn denoise_median(image: &ImageView<'_>, radius: u32) -> Result<ImageBuffer, ScannerError> {
    with_image(image, |p| match p {
        Planar::Gray(i) => Planar::Gray(median_filter(&i, radius, radius)),
        Planar::Rgb(i) => Planar::Rgb(median_filter(&i, radius, radius)),
        Planar::Rgba(i) => Planar::Rgba(median_filter(&i, radius, radius)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharpening_increases_edge_contrast() {
        let data: Vec<u8> = (0..32).map(|x| if x < 16 { 80 } else { 170 }).collect();
        let img = ImageBuffer::try_new(32, 1, PixelFormat::Gray8, data).unwrap();
        let out = unsharp_mask(&img.view(), 1.0, 1.0).unwrap();
        assert!(
            out.data()[15] < 80 && out.data()[16] > 170,
            "{:?}",
            out.data()
        );
        assert_eq!(out.data()[0], 80);
    }

    #[test]
    fn median_removes_salt_noise() {
        let mut img = ImageBuffer::filled(9, 9, PixelFormat::Gray8, 100).unwrap();
        img.data_mut()[40] = 255;
        let out = denoise_median(&img.view(), 1).unwrap();
        assert!(out.data().iter().all(|&v| v == 100));
    }
}
