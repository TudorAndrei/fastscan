//! Visual regression: scans synthetic photos and compares the pages with
//! golden images in `fixtures/golden/`.
//!
//! Each scene from `scanner_testkit::synth::scenes` is scanned in two
//! enhancement modes, and each curved book page from
//! `scanner_testkit::curved::curved_scenes` with curved page correction on
//! in auto mode. A page passes when its luma is close enough to the
//! golden image by SSIM and PSNR (specification section 16.3); exact bytes
//! are not required, because float results may differ a little between
//! platforms.
//!
//! After an intended change to the pipeline output, bless new goldens with
//! `mise run bless-goldens` and review the PNG diff before committing.
//! A failed comparison writes the actual page next to the test binary's
//! temporary files and prints its path.
// Clippy exempts `#[test]` functions, not the helpers that check output for them.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers fail the test on bad output"
)]

use std::path::{Path, PathBuf};

use image::{GrayImage, ImageReader};
use scanner_engine::core::{ImageBuffer, PixelFormat, Point, Quadrilateral};
use scanner_engine::enhance::{EnhanceMode, EnhancementOptions};
use scanner_engine::geometry::Dewarp;
use scanner_engine::{ScanOptions, ScannerEngine};
use scanner_testkit::curved::curved_scenes;
use scanner_testkit::metrics::{normalized_corner_error, psnr, ssim};
use scanner_testkit::synth::{Scene, scenes};

/// Set to `1` to write the current output as the new golden images.
const BLESS_VAR: &str = "FASTSCAN_BLESS";

/// Largest accepted detection error, as a fraction of the frame diagonal.
const MAX_CORNER_ERROR: f32 = 0.015;

/// Smallest accepted similarity to the golden page.
#[derive(Debug, Clone, Copy)]
struct Tolerance {
    ssim: f64,
    psnr_db: f64,
}

/// The modes under test, with their tolerances. A binary page flips whole
/// pixels where a continuous one shifts levels, so its PSNR bound is lower.
const MODES: [(EnhanceMode, &str, Tolerance); 2] = [
    (
        EnhanceMode::Auto,
        "auto",
        Tolerance {
            ssim: 0.98,
            psnr_db: 32.0,
        },
    ),
    (
        EnhanceMode::BlackAndWhite,
        "bw",
        Tolerance {
            ssim: 0.95,
            psnr_db: 22.0,
        },
    ),
];

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/golden")
}

fn blessing() -> bool {
    std::env::var(BLESS_VAR).is_ok_and(|v| v == "1")
}

/// Scans `scene` with its true corners, so the page size does not depend on detection.
fn scan(
    engine: &ScannerEngine,
    scene: &Scene,
    photo: &ImageBuffer,
    mode: EnhanceMode,
) -> ImageBuffer {
    scan_with_corners(engine, photo, scene.quadrilateral(), mode)
}

fn scan_with_corners(
    engine: &ScannerEngine,
    photo: &ImageBuffer,
    corners: Quadrilateral,
    mode: EnhanceMode,
) -> ImageBuffer {
    let options = ScanOptions {
        corners: Some(corners),
        enhancement: EnhancementOptions::new(mode),
        ..ScanOptions::default()
    };
    engine.scan(&photo.view(), &options).unwrap().image
}

/// Stores a page as 8-bit grayscale PNG; the comparison uses luma only, and
/// gray ONGs are a third of the size of RGB ones.
fn save_luma(page: &ImageBuffer, path: &Path) {
    let gray = page.view().to_gray();
    GrayImage::from_raw(gray.width(), gray.height(), gray.into_data())
        .unwrap()
        .save(path)
        .unwrap();
}

fn load_luma(path: &Path) -> Option<ImageBuffer> {
    let image = ImageReader::open(path).ok()?.decode().ok()?.into_luma8();
    let (width, height) = image.dimensions();
    Some(ImageBuffer::try_new(width, height, PixelFormat::Gray8, image.into_raw()).unwrap())
}

/// Compares `page` with its golden image, or replaces the golden when blessing.
fn check_golden(name: &str, page: &ImageBuffer, tolerance: Tolerance) {
    let path = golden_dir().join(format!("{name}.png"));
    if blessing() {
        std::fs::create_dir_all(golden_dir()).unwrap();
        save_luma(page, &path);
        return;
    }
    let golden = load_luma(&path).unwrap_or_else(|| {
        panic!(
            "missing golden {}; run `mise run bless-goldens`",
            path.display()
        )
    });
    let actual = page.view().to_gray();
    let (s, p) = (
        ssim(&actual.view(), &golden.view()),
        psnr(&actual.view(), &golden.view()),
    );
    let passed =
        matches!((s, p), (Some(s), Some(p)) if s >= tolerance.ssim && p >= tolerance.psnr_db);
    if !passed {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.actual.png"));
        save_luma(page, &out);
        panic!(
            "{name}: SSIM {s:?}, PSNR {p:?} dB, size {}x{} vs golden {}x{}; need SSIM >= {} and \
             PSNR >= {} dB. Actual page: {}",
            actual.width(),
            actual.height(),
            golden.width(),
            golden.height(),
            tolerance.ssim,
            tolerance.psnr_db,
            out.display()
        );
    }
}

#[test]
fn scanned_pages_match_their_golden_images() {
    let engine = ScannerEngine::default();
    for scene in scenes() {
        let photo = scene.render().unwrap();
        for (mode, suffix, tolerance) in MODES {
            let page = scan(&engine, &scene, &photo, mode);
            check_golden(&format!("{}-{suffix}", scene.name), &page, tolerance);
        }
    }
}

#[test]
fn corrected_curved_pages_match_their_golden_images() {
    let engine = ScannerEngine::default();
    let (mode, suffix, tolerance) = MODES[0];
    for scene in curved_scenes() {
        let photo = scene.render().unwrap();
        let options = ScanOptions {
            corners: Some(scene.quadrilateral().unwrap()),
            dewarp: Dewarp::On,
            enhancement: EnhancementOptions::new(mode),
            ..ScanOptions::default()
        };
        let page = engine.scan(&photo.view(), &options).unwrap();
        assert!(page.dewarp.applied, "{}", scene.name);
        check_golden(&format!("{}-{suffix}", scene.name), &page.image, tolerance);
    }
}

#[test]
fn detection_finds_each_scene_page() {
    let engine = ScannerEngine::default();
    for scene in scenes() {
        let photo = scene.render().unwrap();
        let found = engine.detect(&photo.view()).unwrap();
        let best = found
            .first()
            .unwrap_or_else(|| panic!("{}: no page found", scene.name));
        let error = normalized_corner_error(
            &best.corners,
            &scene.quadrilateral(),
            scene.width,
            scene.height,
        );
        assert!(
            error < MAX_CORNER_ERROR,
            "{}: corner error {error}",
            scene.name
        );
    }
}

/// The tolerance is tight enough to catch a small regression: corners off by
/// a few pixels, as from a detection or homography bug, fail it.
#[test]
fn a_slightly_misplaced_crop_fails_the_tolerance() {
    if blessing() {
        return;
    }
    let engine = ScannerEngine::default();
    let scene = scenes()[0];
    let photo = scene.render().unwrap();
    let golden = load_luma(&golden_dir().join(format!("{}-auto.png", scene.name))).unwrap();
    let shift = |p: Point| Point::new(p.x + 3.0, p.y + 2.0);
    let truth = scene.quadrilateral();
    let moved = Quadrilateral {
        top_left: shift(truth.top_left),
        top_right: shift(truth.top_right),
        bottom_right: shift(truth.bottom_right),
        bottom_left: shift(truth.bottom_left),
    };
    let page = scan_with_corners(&engine, &photo, moved, EnhanceMode::Auto)
        .view()
        .to_gray();
    let tolerance = MODES[0].2;
    let s = ssim(&page.view(), &golden.view()).unwrap();
    assert!(s < tolerance.ssim, "SSIM {s} still passes");
}
