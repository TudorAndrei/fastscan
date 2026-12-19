//! Regression tests on the real photos in `fixtures/real/` (specification
//! section 16.2), with limits set from the measured baseline in
//! `fixtures/real/RESULTS.md`.
//!
//! The tests run in the unoptimized test profile, so they measure only
//! what is cheap there: detection on every SmartDoc frame, and the
//! rectified page against its reference on six of them. `mise run eval`
//! measures everything, optimized.
//!
//! The OCR test needs the models and is ignored by default:
//!
//! ```sh
//! cargo run -p scanner-cli -- models download --dir /tmp/fastscan-models
//! FASTSCAN_MODELS_DIR=/tmp/fastscan-models \
//!   cargo nextest run -p scanner-eval --run-ignored only --release
//! ```
// Clippy exempts `#[test]` functions, not the helpers that check output for them.
#![expect(clippy::unwrap_used, reason = "a failed unwrap fails the test")]

use std::path::{Path, PathBuf};

use scanner_engine::core::ImageBuffer;
use scanner_engine::core::num::u32_to_f32;
use scanner_engine::enhance::{EnhanceMode, EnhancementOptions};
use scanner_engine::{ScanOptions, ScannerEngine};
use scanner_eval::fixture::{FixtureSet, Sample};
use scanner_eval::region::{aligned, document_iou};
use scanner_eval::report::Report;
use scanner_eval::run::{compare, evaluate_sample};
use scanner_ocr_paddle::PaddleOcrEngine;
use scanner_ocr_paddle::manifest::{ModelManifest, ModelRole};

/// Samples whose page was found with a document-frame IoU of at least 0.95
/// in the baseline. Each must stay at 0.9 or more.
const FOUND_IN_BASELINE: [&str; 22] = [
    "smartdoc-bg01-datasheet001",
    "smartdoc-bg02-datasheet001",
    "smartdoc-bg03-datasheet001",
    "smartdoc-bg04-datasheet001",
    "smartdoc-bg01-letter001",
    "smartdoc-bg02-letter001",
    "smartdoc-bg03-letter001",
    "smartdoc-bg04-letter001",
    "smartdoc-bg01-magazine001",
    "smartdoc-bg02-magazine001",
    "smartdoc-bg03-magazine001",
    "smartdoc-bg01-paper001",
    "smartdoc-bg02-paper001",
    "smartdoc-bg03-paper001",
    "smartdoc-bg04-paper001",
    "smartdoc-bg01-patent001",
    "smartdoc-bg02-patent001",
    "smartdoc-bg03-patent001",
    "smartdoc-bg04-patent001",
    "smartdoc-bg01-tax001",
    "smartdoc-bg03-tax001",
    "smartdoc-bg04-tax001",
];

/// The two-scale detector scores 0.926 on the 30 SmartDoc frames.
const MIN_MEAN_DOCUMENT_IOU: f64 = 0.91;

/// Baseline: a candidate on 30 of 30 frames.
const MIN_DETECTED: usize = 28;

/// Baseline mean SSIM on the six background01 frames: 0.614 with the found
/// corners, 0.631 with the true corners.
const MIN_SSIM_FOUND: f64 = 0.59;
/// See [`MIN_SSIM_FOUND`].
const MIN_SSIM_TRUE: f64 = 0.61;

fn fixtures() -> FixtureSet {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/real/fixtures.json");
    FixtureSet::load(&path).unwrap()
}

fn decode(engine: &ScannerEngine, set: &FixtureSet, path: &Path) -> ImageBuffer {
    engine
        .decode(&std::fs::read(set.path(path)).unwrap())
        .unwrap()
}

fn smartdoc(set: &FixtureSet) -> Vec<&Sample> {
    set.samples
        .iter()
        .filter(|s| s.dataset == "smartdoc15-ch1")
        .collect()
}

#[test]
fn fixture_files_exist() {
    let set = fixtures();
    assert_eq!(smartdoc(&set).len(), 30);
    assert_eq!(set.samples.len(), 40);
    for sample in &set.samples {
        let files = [
            Some(&sample.photo),
            sample.reference.as_ref(),
            sample.text.as_ref(),
        ];
        for file in files.into_iter().flatten() {
            assert!(
                set.path(file).is_file(),
                "{}: {}",
                sample.id,
                file.display()
            );
        }
    }
}

#[test]
fn detection_keeps_its_baseline() {
    let set = fixtures();
    let engine = ScannerEngine::default();
    let mut scores = Vec::new();
    let mut detected = 0_usize;
    for sample in smartdoc(&set) {
        let photo = decode(&engine, &set, &sample.photo);
        let truth = sample.truth().unwrap();
        let (page_w, page_h) = sample.page_size();
        let found = engine.detect_photo(&photo.view()).unwrap();
        let score = found.first().map_or(0.0, |c| {
            detected = detected.saturating_add(1);
            // Every candidate must be a page that `scan` accepts.
            let (width, height) = (u32_to_f32(photo.width()), u32_to_f32(photo.height()));
            assert!(
                c.corners.is_within(width, height),
                "{}: corners outside the frame",
                sample.id
            );
            document_iou(&c.corners, &truth, page_w, page_h).unwrap_or(0.0)
        });
        if FOUND_IN_BASELINE.contains(&sample.id.as_str()) {
            assert!(score >= 0.9, "{}: document IoU {score:.3}", sample.id);
        }
        if matches!(
            sample.id.as_str(),
            "smartdoc-bg05-patent001" | "smartdoc-bg05-tax001"
        ) {
            assert!(score >= 0.8, "{}: document IoU {score:.3}", sample.id);
        }
        scores.push(score);
    }
    let mean = scores.iter().sum::<f64>() / f64::from(u32::try_from(scores.len()).unwrap());
    assert!(mean >= MIN_MEAN_DOCUMENT_IOU, "mean document IoU {mean:.3}");
    assert!(detected >= MIN_DETECTED, "a page on {detected} frames");
}

#[test]
fn rectified_pages_match_their_references() {
    let set = fixtures();
    let engine = ScannerEngine::default();
    let options = |corners| ScanOptions {
        corners: Some(corners),
        enhancement: EnhancementOptions::new(EnhanceMode::Original),
        ..ScanOptions::default()
    };
    let (mut found_sum, mut true_sum, mut count) = (0.0, 0.0, 0.0);
    for sample in smartdoc(&set)
        .into_iter()
        .filter(|s| s.id.starts_with("smartdoc-bg01-"))
    {
        let photo = decode(&engine, &set, &sample.photo);
        let reference = decode(&engine, &set, sample.reference.as_ref().unwrap());
        let truth = sample.truth().unwrap();
        let found = engine.detect_photo(&photo.view()).unwrap();
        let corners = aligned(&found.first().unwrap().corners, &truth);
        let page = engine.scan(&photo.view(), &options(corners)).unwrap();
        found_sum += compare(&page.image.view(), &reference.view()).unwrap();
        let page = engine.scan(&photo.view(), &options(truth)).unwrap();
        true_sum += compare(&page.image.view(), &reference.view()).unwrap();
        count += 1.0;
    }
    assert!((count - 6.0f64).abs() < f64::EPSILON);
    let (found, truth) = (found_sum / count, true_sum / count);
    assert!(
        found >= MIN_SSIM_FOUND,
        "SSIM with found corners {found:.3}"
    );
    assert!(truth >= MIN_SSIM_TRUE, "SSIM with true corners {truth:.3}");
}

fn ocr_engine() -> PaddleOcrEngine {
    let dir = PathBuf::from(
        std::env::var_os("FASTSCAN_MODELS_DIR").unwrap_or_else(|| "set FASTSCAN_MODELS_DIR".into()),
    );
    let manifest = ModelManifest::bundled().unwrap();
    let read = |role| {
        let entry = manifest.model(role).unwrap();
        let bytes = std::fs::read(dir.join(&entry.file)).unwrap();
        entry.verify(&bytes).unwrap();
        bytes
    };
    let dictionary = String::from_utf8(read(ModelRole::Dictionary)).unwrap();
    PaddleOcrEngine::from_model_bytes(
        read(ModelRole::Detection),
        read(ModelRole::Recognition),
        &dictionary,
    )
    .unwrap()
}

/// Baseline over the 10 CORD receipts: CER 0.068 on the photo, 0.076 on the page.
#[test]
#[ignore = "needs the OCR models in FASTSCAN_MODELS_DIR"]
fn receipt_text_keeps_its_baseline() {
    let set = fixtures();
    let engine = ScannerEngine::default();
    let mut ocr = ocr_engine();
    let results = set
        .samples
        .iter()
        .filter(|s| s.dataset == "cord-v2")
        .map(|sample| evaluate_sample(&engine, &set, sample, Some(&mut ocr), None))
        .collect();
    let report = Report::new(results, Vec::new());
    let summary = report.summary("cord-v2").unwrap();
    assert_eq!(summary.errors, 0);
    let photo = summary.cer_photo.unwrap();
    let page = summary.cer.unwrap();
    assert!(photo <= 0.09, "CER on the photo {photo:.3}");
    assert!(page <= 0.1, "CER on the scanned page {page:.3}");
}
