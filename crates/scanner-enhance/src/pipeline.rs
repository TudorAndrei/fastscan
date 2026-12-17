use scanner_core::{ImageBuffer, ImageView, ScannerError};

use crate::clahe::clahe;
use crate::illumination::normalize_illumination;
use crate::options::{EnhanceMode, EnhancementOptions};
use crate::sharpen::unsharp_mask;
use crate::threshold::{SauvolaParams, sauvola};
use crate::tone::{adjust_brightness_contrast, auto_contrast};

/// Gray level at or below which a lighting-corrected pixel is always ink.
const INK_LEVEL: u8 = 110;

/// Gaussian radius of the sharpening blur, in pixels.
const SHARPEN_SIGMA: f32 = 1.0;

/// Runs the enhancement preset in `options` and returns a new image.
///
/// - `Original` copies the image.
/// - `Auto` flattens lighting, stretches contrast, and sharpens.
/// - `Grayscale` does the same in grayscale.
/// - `BlackAndWhite` flattens lighting in grayscale and applies Sauvola.
///
/// When `options.clahe` is set, CLAHE raises local contrast after the
/// preset's tone steps (before Sauvola for black and white). Manual
/// brightness and contrast are applied after the preset, then sharpening
/// (not for black and white).
///
/// # Errors
///
/// Returns [`ScannerError`] if an intermediate image cannot be built.
pub fn enhance(
    image: &ImageView<'_>,
    options: &EnhancementOptions,
) -> Result<ImageBuffer, ScannerError> {
    let toned = match options.mode {
        EnhanceMode::Original => image.to_buffer(),
        EnhanceMode::Auto => auto_contrast(&normalize_illumination(image).view()),
        EnhanceMode::Grayscale => {
            auto_contrast(&normalize_illumination(&image.to_gray().view()).view())
        }
        EnhanceMode::BlackAndWhite => normalize_illumination(&image.to_gray().view()),
    };
    let toned = match &options.clahe {
        Some(params) => clahe(&toned.view(), params),
        None => toned,
    };
    let mut out = if options.mode == EnhanceMode::BlackAndWhite {
        let params = SauvolaParams {
            ink_level: INK_LEVEL,
            ..SauvolaParams::for_size(toned.width(), toned.height())
        };
        sauvola(&toned.view(), &params)?
    } else {
        toned
    };
    if options.brightness != 0.0 || options.contrast != 0.0 {
        out = adjust_brightness_contrast(&out.view(), options.brightness, options.contrast);
    }
    if options.sharpen > 0.0 && options.mode != EnhanceMode::BlackAndWhite {
        out = unsharp_mask(&out.view(), options.sharpen.min(2.0), SHARPEN_SIGMA)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::PixelFormat;

    fn page() -> ImageBuffer {
        let mut img = ImageBuffer::filled(120, 80, PixelFormat::Rgb8, 170).unwrap();
        for row in img.rows_mut().skip(30).take(3) {
            row.fill(50);
        }
        img
    }

    #[test]
    fn original_is_unchanged() {
        let img = page();
        let out = enhance(&img.view(), &EnhancementOptions::new(EnhanceMode::Original)).unwrap();
        assert_eq!(out, img);
    }

    #[test]
    fn modes_produce_expected_formats() {
        let img = page();
        for (mode, format) in [
            (EnhanceMode::Auto, PixelFormat::Rgb8),
            (EnhanceMode::Grayscale, PixelFormat::Gray8),
            (EnhanceMode::BlackAndWhite, PixelFormat::Gray8),
        ] {
            let out = enhance(&img.view(), &EnhancementOptions::new(mode)).unwrap();
            assert_eq!(out.format(), format, "{mode:?}");
            assert_eq!((out.width(), out.height()), (120, 80));
        }
    }

    #[test]
    fn black_and_white_is_binary() {
        let img = page();
        let out = enhance(
            &img.view(),
            &EnhancementOptions::new(EnhanceMode::BlackAndWhite),
        )
        .unwrap();
        assert!(out.data().iter().all(|&v| v == 0 || v == 255));
        assert_eq!(out.view().pixel(60, 31), Some(&[0][..]));
        assert_eq!(out.view().pixel(60, 5), Some(&[255][..]));
    }

    #[test]
    fn black_and_white_keeps_thick_areas_solid() {
        // A heading bar 16 px tall, much taller than the Sauvola stroke scale.
        let mut img = ImageBuffer::filled(200, 200, PixelFormat::Rgb8, 200).unwrap();
        for row in img.rows_mut().skip(60).take(16) {
            row[60..540].fill(30);
        }
        let out = enhance(
            &img.view(),
            &EnhancementOptions::new(EnhanceMode::BlackAndWhite),
        )
        .unwrap();
        for y in 61..75 {
            assert_eq!(out.view().pixel(100, y), Some(&[0][..]), "row {y}");
        }
        assert_eq!(out.view().pixel(100, 30), Some(&[255][..]));
    }

    #[test]
    fn clahe_option_raises_local_contrast() {
        // Faint stripes on a smooth gray page: CLAHE makes them stand out more.
        let mut img = ImageBuffer::filled(128, 128, PixelFormat::Gray8, 140).unwrap();
        for row in img.rows_mut() {
            for (x, v) in row.iter_mut().enumerate() {
                *v = if (x / 2) % 2 == 0 { 140 } else { 142 };
            }
        }
        let plain = EnhancementOptions::new(EnhanceMode::Original);
        let local = EnhancementOptions {
            clahe: Some(crate::ClaheParams::default()),
            ..plain
        };
        let spread =
            |img: &ImageBuffer| img.data().iter().max().unwrap() - img.data().iter().min().unwrap();
        let before = spread(&enhance(&img.view(), &plain).unwrap());
        let after = spread(&enhance(&img.view(), &local).unwrap());
        assert!(after > before, "spread {before} -> {after}");
    }

    #[test]
    fn auto_whitens_paper() {
        let img = page();
        let out = enhance(&img.view(), &EnhancementOptions::default()).unwrap();
        assert!(out.view().pixel(60, 5).unwrap()[0] >= 250);
    }
}
