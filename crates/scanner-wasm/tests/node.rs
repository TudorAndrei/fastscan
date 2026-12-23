//! Runs the browser bindings as WebAssembly, in Node.js, with wasm-bindgen-test.
//!
//! These tests cross the real JS boundary: options go in as JS objects and
//! results come back as JS values, as in the web app's worker.
//! Run them with `mise run test-wasm`. On native targets this file is empty.
#![cfg(target_arch = "wasm32")]
// Clippy's test exemptions see `#[test]`, not `#[wasm_bindgen_test]`.
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed unwrap fails the test with its message"
)]

use js_sys::{JSON, Reflect, Uint8Array};
use scanner_engine::core::{DocumentCandidate, PixelFormat, Quadrilateral};
use scanner_testkit::curved::curved_scenes;
use scanner_testkit::metrics::normalized_corner_error;
use scanner_testkit::synth::{Scene, scenes};
use scanner_wasm::{RasterImage, Scanner};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::wasm_bindgen_test;

/// Largest accepted corner error, as a fraction of the frame diagonal.
const MAX_CORNER_ERROR: f32 = 0.02;

fn js(json: &str) -> JsValue {
    JSON::parse(json).unwrap()
}

fn get(value: &JsValue, key: &str) -> JsValue {
    Reflect::get(value, &JsValue::from_str(key)).unwrap()
}

const fn scene() -> Scene {
    scenes()[0]
}

/// The synthetic photo as RGBA pixels, as a canvas would give them.
fn rgba_photo(scene: &Scene) -> Vec<u8> {
    scene
        .render()
        .unwrap()
        .view()
        .convert(PixelFormat::Rgba8)
        .into_data()
}

fn corner_error(found: &Quadrilateral, scene: &Scene) -> f32 {
    normalized_corner_error(found, &scene.quadrilateral(), scene.width, scene.height)
}

#[wasm_bindgen_test]
fn reports_the_engine_version() {
    assert_eq!(
        Scanner::engine_version(),
        scanner_engine::core::ENGINE_VERSION
    );
}

#[wasm_bindgen_test]
fn accepts_partial_config_and_rejects_zero_limits() {
    assert!(Scanner::new(JsValue::UNDEFINED).is_ok());
    assert!(Scanner::new(js(r#"{"detection":{"analysisSize":320}}"#)).is_ok());
    assert!(Scanner::new(js(r#"{"limits":{"maxDimension":0}}"#)).is_err());
    assert!(Scanner::new(js(r#"{"limits":"none"}"#)).is_err());
}

#[wasm_bindgen_test]
fn detects_the_page_in_a_photo() {
    let scene = scene();
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let photo = RasterImage::from_rgba(scene.width, scene.height, rgba_photo(&scene)).unwrap();
    let found = scanner.detect_photo(&photo).unwrap();
    let candidates: Vec<DocumentCandidate> = serde_wasm_bindgen::from_value(found).unwrap();
    let best = candidates.first().expect("a candidate");
    assert!(corner_error(&best.corners, &scene) < MAX_CORNER_ERROR);
}

#[wasm_bindgen_test]
fn rejects_a_frame_shorter_than_its_size() {
    let mut scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    assert!(scanner.analyze_frame(64, 64, &[0; 64], 0.0).is_err());
    assert!(RasterImage::from_rgba(64, 64, vec![0; 64]).is_err());
}

#[wasm_bindgen_test]
fn analyzes_live_frames_until_auto_capture() {
    let scene = scene();
    let rgba = rgba_photo(&scene);
    let mut scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let mut decisions = Vec::new();
    for frame in 0..40_u32 {
        let timestamp = f64::from(frame) * 100.0;
        let analysis = scanner
            .analyze_frame(scene.width, scene.height, &rgba, timestamp)
            .unwrap();
        for key in ["candidates", "corners", "quality", "decision"] {
            assert!(!get(&analysis, key).is_undefined(), "missing {key}");
        }
        let candidates: Vec<DocumentCandidate> =
            serde_wasm_bindgen::from_value(get(&analysis, "candidates")).unwrap();
        let best = candidates.first().expect("a candidate");
        assert!(corner_error(&best.corners, &scene) < MAX_CORNER_ERROR);
        let corners: Quadrilateral =
            serde_wasm_bindgen::from_value(get(&analysis, "corners")).unwrap();
        assert!(corner_error(&corners, &scene) < MAX_CORNER_ERROR);
        decisions.push(
            get(&get(&analysis, "decision"), "type")
                .as_string()
                .unwrap(),
        );
    }
    assert!(
        decisions.iter().any(|d| d == "capture"),
        "a steady sharp page is captured: {decisions:?}"
    );
    scanner.reset_capture();
}

#[wasm_bindgen_test]
fn scans_a_photo_from_encoded_bytes_to_pdf() {
    let scene = scene();
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let raw = RasterImage::from_rgba(scene.width, scene.height, rgba_photo(&scene)).unwrap();
    let png = scanner.encode(&raw, js(r#"{"type":"png"}"#)).unwrap();

    let photo = scanner.decode(&png).unwrap();
    assert_eq!((photo.width(), photo.height()), (scene.width, scene.height));

    let output = scanner
        .scan(&photo, js(r#"{"enhancement":{"mode":"grayscale"}}"#))
        .unwrap();
    let metadata = output.metadata();
    let corners: Quadrilateral = serde_wasm_bindgen::from_value(get(&metadata, "corners")).unwrap();
    assert!(corner_error(&corners, &scene) < MAX_CORNER_ERROR);
    let page = output.take_image();
    assert_eq!(
        get(&metadata, "width").as_f64(),
        Some(f64::from(page.width()))
    );
    assert_eq!(
        get(&metadata, "height").as_f64(),
        Some(f64::from(page.height()))
    );
    assert_eq!(page.format(), "gray8");
    let gray = page.data();
    let rgba = page.to_rgba();
    assert_eq!(rgba.len(), gray.len().checked_mul(4).unwrap());
    assert!(
        rgba.as_chunks::<4>()
            .0
            .iter()
            .zip(&gray)
            .all(|(px, &g)| *px == [g, g, g, 255])
    );

    let jpeg = scanner
        .encode(&page, js(r#"{"type":"jpeg","quality":80}"#))
        .unwrap();
    let pdf = scanner
        .generate_pdf(
            vec![
                Uint8Array::from(jpeg.as_slice()),
                Uint8Array::from(png.as_slice()),
            ],
            js(r#"{"pageSize":{"type":"a4"},"marginPt":36,"title":"Scan"}"#),
        )
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(
        pdf.windows(jpeg.len()).any(|w| w == jpeg.as_slice()),
        "JPEG pass-through"
    );
}

#[wasm_bindgen_test]
fn scans_with_given_corners_aspect_and_enhancement() {
    let scene = scene();
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let photo = RasterImage::from_rgba(scene.width, scene.height, rgba_photo(&scene)).unwrap();
    let corners = serde_wasm_bindgen::to_value(&scene.quadrilateral()).unwrap();

    let options =
        js(r#"{"rectify":{"aspect":{"type":"a4"}},"enhancement":{"mode":"blackAndWhite"}}"#);
    Reflect::set(&options, &JsValue::from_str("corners"), &corners).unwrap();
    let bw = scanner.scan(&photo, options).unwrap().take_image();
    // The orientation follows the corners; the sides keep the A4 ratio.
    let (long, short) = (bw.width().max(bw.height()), bw.width().min(bw.height()));
    let ratio = f64::from(long) / f64::from(short);
    assert!(
        (ratio - 297.0 / 210.0).abs() < 0.01,
        "A4 ratio, got {ratio}"
    );

    assert!(
        bw.data().iter().all(|&v| v == 0 || v == 255),
        "binary output"
    );

    let thumb = scanner.thumbnail(&bw, 64).unwrap();
    assert_eq!(thumb.width().max(thumb.height()), 64);
}

#[wasm_bindgen_test]
fn corrects_a_curved_page_when_asked() {
    let scene = curved_scenes()[0];
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let rgba = scene
        .render()
        .unwrap()
        .view()
        .convert(PixelFormat::Rgba8)
        .into_data();
    let photo = RasterImage::from_rgba(scene.width, scene.height, rgba).unwrap();
    let corners = serde_wasm_bindgen::to_value(&scene.quadrilateral().unwrap()).unwrap();
    let scan = |dewarp: &str| {
        let options = js(&format!(
            r#"{{"dewarp":"{dewarp}","enhancement":{{"mode":"original"}}}}"#
        ));
        Reflect::set(&options, &JsValue::from_str("corners"), &corners).unwrap();
        let output = scanner.scan(&photo, options).unwrap();
        let report = get(&output.metadata(), "dewarp");
        let width = output.take_image().width();
        (get(&report, "applied").as_bool(), width)
    };
    let (off, flat_width) = scan("off");
    let (on, curved_width) = scan("on");
    assert_eq!(off, Some(false));
    assert_eq!(on, Some(true));
    // The unrolled page is wider than the chord between the corners.
    assert!(curved_width > flat_width, "{curved_width} vs {flat_width}");
    assert!(
        scanner
            .scan(&photo, js(r#"{"dewarp":"sometimes"}"#))
            .is_err()
    );
}

#[wasm_bindgen_test]
fn rejects_malformed_inputs_with_errors_not_traps() {
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let image = RasterImage::from_rgba(8, 8, vec![255; 256]).unwrap();
    assert!(scanner.decode(b"not an image").is_err());
    // This photo scans without options, so only the malformed option can fail.
    let scene = scene();
    let photo = RasterImage::from_rgba(scene.width, scene.height, rgba_photo(&scene)).unwrap();
    for options in [
        r#"{"enhancement":{"mode":"sepia"}}"#,
        r#"{"corners":[1,2,3]}"#,
    ] {
        assert!(scanner.scan(&photo, js(options)).is_err(), "{options}");
    }
    assert!(scanner.encode(&image, js(r#"{"type":"gif"}"#)).is_err());
    assert!(
        scanner
            .generate_pdf(Vec::new(), JsValue::UNDEFINED)
            .is_err()
    );
    assert!(
        scanner
            .generate_pdf(vec![Uint8Array::from(&b"junk"[..])], JsValue::UNDEFINED)
            .is_err()
    );
    // A missing document is an error the app shows, not a crash.
    assert!(scanner.scan(&image, JsValue::UNDEFINED).is_err());
}

#[wasm_bindgen_test]
fn classifies_and_reads_a_receipt_across_the_js_boundary() {
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let ocr = scanner_testkit::ocr::OcrPage::new(400.0)
        .line("MEGA SHOP SRL")
        .line("BON FISCAL")
        .columns("PAINE", "4,50 A")
        .columns("TOTAL LEI", "4,50")
        .build();
    let pages: JsValue = js_sys::Array::of1(&serde_wasm_bindgen::to_value(&ocr).unwrap()).into();
    let class = scanner
        .classify_document(pages.clone(), js(r#"{"width": 400, "height": 1400}"#))
        .unwrap();
    assert_eq!(get(&class, "documentType"), JsValue::from_str("receipt"));
    let receipt = scanner.extract_receipt(pages).unwrap();
    assert_eq!(
        get(&get(&receipt, "total"), "value"),
        JsValue::from_str("4.50")
    );
    assert_eq!(
        get(&get(&receipt, "currency"), "value"),
        JsValue::from_str("RON")
    );
    assert!(scanner.extract_receipt(js(r#"{"blocks": 3}"#)).is_err());
}
