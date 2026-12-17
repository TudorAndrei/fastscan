//! End-to-end pipeline tests on synthetic photos.

use image::{Rgb, RgbImage};
use imageproc::drawing::{draw_filled_rect_mut, draw_polygon_mut};
use imageproc::point::Point as IPoint;
use imageproc::rect::Rect;
use scanner_core::{ImageBuffer, ImageDefect, PixelFormat, Point, ScannerError};
use scanner_engine::enhance::{EnhanceMode, EnhancementOptions};
use scanner_engine::geometry::{PageAspect, RectifyOptions, Rotation};
use scanner_engine::pdf::{PdfOptions, PdfPage};
use scanner_engine::{ScanOptions, ScannerConfig, ScannerEngine};

const CORNERS: [(i32, i32); 4] = [(260, 140), (1340, 220), (1300, 1660), (200, 1580)];

/// A white page with a dark bar, photographed in perspective on a dark desk.
fn photo() -> Result<ImageBuffer, ImageDefect> {
    let mut img = RgbImage::from_pixel(1600, 1800, Rgb([50, 45, 40]));
    let poly: Vec<IPoint<i32>> = CORNERS.iter().map(|&(x, y)| IPoint::new(x, y)).collect();
    draw_polygon_mut(&mut img, &poly, Rgb([235, 232, 225]));
    draw_filled_rect_mut(
        &mut img,
        Rect::at(500, 700).of_size(500, 60),
        Rgb([20, 20, 20]),
    );
    ImageBuffer::try_new(1600, 1800, PixelFormat::Rgb8, img.into_raw())
}

#[test]
fn scan_detects_and_flattens_page() {
    let engine = ScannerEngine::new(ScannerConfig::default()).unwrap();
    let photo = photo().unwrap();
    let page = engine.scan(&photo.view(), &ScanOptions::default()).unwrap();

    for (got, (x, y)) in page.corners.corners().iter().zip(CORNERS) {
        let want = Point::new(
            f32::from(i16::try_from(x).unwrap()),
            f32::from(i16::try_from(y).unwrap()),
        );
        assert!(got.distance(want) < 12.0, "corner {got:?} vs {want:?}");
    }
    let (w, h) = (page.image.width(), page.image.height());
    assert!(
        (1050..1200).contains(&w) && (1400..1500).contains(&h),
        "{w}x{h}"
    );
    // The page centre is paper, so the enhanced output is near white there.
    let centre = page.image.view().pixel(w / 2, h / 5).unwrap().to_vec();
    assert!(centre.iter().all(|&v| v > 230), "{centre:?}");
}

#[test]
fn scan_with_manual_corners_rotation_and_aspect() {
    let engine = ScannerEngine::default();
    let photo = photo().unwrap();
    let quad = engine.detect(&photo.view()).unwrap()[0].corners;
    let options = ScanOptions {
        corners: Some(quad),
        rectify: RectifyOptions {
            aspect: PageAspect::A4,
            ..RectifyOptions::default()
        },
        rotation: Rotation::Clockwise90,
        enhancement: EnhancementOptions::new(EnhanceMode::BlackAndWhite),
    };
    let page = engine.scan(&photo.view(), &options).unwrap();
    assert_eq!(page.image.format(), PixelFormat::Gray8);
    // A4 portrait page turned clockwise is landscape with a 297:210 ratio.
    let ratio = f64::from(page.image.width()) / f64::from(page.image.height());
    assert!((ratio - 297.0 / 210.0).abs() < 0.01, "ratio {ratio}");
}

#[test]
fn blank_photo_reports_document_not_found() {
    let engine = ScannerEngine::default();
    let blank = ImageBuffer::filled(800, 600, PixelFormat::Rgb8, 90).unwrap();
    assert_eq!(
        engine.scan(&blank.view(), &ScanOptions::default()),
        Err(ScannerError::DocumentNotFound)
    );
}

#[test]
fn oversized_input_is_rejected() {
    let mut config = ScannerConfig::default();
    config.limits.max_dimension = 1000;
    let engine = ScannerEngine::new(config).unwrap();
    let err = engine
        .scan(&photo().unwrap().view(), &ScanOptions::default())
        .unwrap_err();
    assert_eq!(
        err,
        ScannerError::ImageTooLarge {
            width: 1600,
            height: 1800
        }
    );
}

#[test]
fn scanned_pages_export_to_pdf() {
    let engine = ScannerEngine::default();
    let photo = photo().unwrap();
    let page = engine.scan(&photo.view(), &ScanOptions::default()).unwrap();
    let pdf = engine
        .export_pdf(
            &[
                PdfPage::Image(page.image.view()),
                PdfPage::Image(page.image.view()),
            ],
            &PdfOptions::default(),
        )
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn invalid_config_is_rejected() {
    let mut config = ScannerConfig::default();
    config.detection.analysis_size = 0;
    assert_eq!(
        ScannerEngine::new(config).unwrap_err(),
        ScannerError::ResourceLimitExceeded
    );
}
