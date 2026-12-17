//! Recognition with the real PP-OCRv5 models on rendered text.
//!
//! The models are not in git, and the text is drawn with a system font, so
//! this test is ignored by default. To run it:
//!
//! ```sh
//! cargo run -p scanner-cli -- models download --dir /tmp/fastscan-models
//! FASTSCAN_MODELS_DIR=/tmp/fastscan-models \
//!   cargo nextest run -p scanner-ocr-paddle --all-features --run-ignored only --no-capture
//! ```
//!
//! `FASTSCAN_TEST_FONT` selects the font; the default is Arial on macOS or
//! DejaVu Sans on Linux. The font must have the Romanian comma-below letters.
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test helpers: fixed small images and strings"
)]

use std::path::PathBuf;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use scanner_core::{ImageView, PixelFormat};
use scanner_ocr::{CancellationToken, Language, OcrEngine, OcrOptions};
use scanner_ocr_paddle::PaddleOcrEngine;
use scanner_ocr_paddle::manifest::{ModelManifest, ModelRole};

const LINES: [&str; 6] = [
    "Știință și învățământ în România",
    "Größe und Übung für Köche",
    "Café, crème brûlée à côté",
    "Mañana el niño comió piña",
    "Perché la città è già più bella",
    "The quick brown fox jumps over 42 dogs",
];

fn font() -> FontVec {
    let path = std::env::var_os("FASTSCAN_TEST_FONT").map_or_else(
        || {
            [
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.exists())
            .expect("no system font found; set FASTSCAN_TEST_FONT")
        },
        PathBuf::from,
    );
    FontVec::try_from_vec(std::fs::read(path).unwrap()).unwrap()
}

/// Draws `lines` in black on a white grayscale page, `px` pixels high.
fn render(lines: &[&str], px: f32) -> (u32, u32, Vec<u8>) {
    let font = font();
    let scaled = font.as_scaled(PxScale::from(px));
    let margin = px;
    let line_gap = px * 1.8;
    let width = 2000_usize;
    let height = line_gap.mul_add(lines.len() as f32, margin * 2.0) as usize;
    let mut pixels = vec![255_u8; width * height];
    for (row, text) in lines.iter().enumerate() {
        let baseline = line_gap.mul_add(row as f32, margin + scaled.ascent());
        let mut x = margin;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            let glyph = id.with_scale_and_position(px, ab_glyph::point(x, baseline));
            x += scaled.h_advance(id);
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    let px = bounds.min.x as i64 + i64::from(gx);
                    let py = bounds.min.y as i64 + i64::from(gy);
                    if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                        let slot = &mut pixels[py as usize * width + px as usize];
                        *slot = (*slot).min((255.0 * (1.0 - coverage)) as u8);
                    }
                });
            }
        }
    }
    (width as u32, height as u32, pixels)
}

fn load_engine() -> PaddleOcrEngine {
    let dir = PathBuf::from(
        std::env::var_os("FASTSCAN_MODELS_DIR")
            .expect("set FASTSCAN_MODELS_DIR to a directory with the downloaded models"),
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

/// Levenshtein distance in Unicode scalar values.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

#[test]
#[ignore = "needs the downloaded OCR models; set FASTSCAN_MODELS_DIR"]
fn reads_latin_text_with_diacritics() {
    let mut engine = load_engine();
    let (width, height, pixels) = render(&LINES, 40.0);
    let image = ImageView::try_new(width, height, PixelFormat::Gray8, &pixels).unwrap();
    let options = OcrOptions {
        languages: vec![Language::Romanian],
    };

    let started = std::time::Instant::now();
    let result = engine
        .recognize(&image, &options, &CancellationToken::new())
        .unwrap();
    let elapsed = started.elapsed();

    let lines: Vec<&str> = result
        .blocks
        .iter()
        .flat_map(|b| &b.lines)
        .map(|l| l.text.as_str())
        .collect();
    let expected = LINES.join("\n");
    let actual = lines.join("\n");
    let errors = edit_distance(&expected, &actual);
    let cer = errors as f32 / expected.chars().count() as f32;
    println!("recognised in {elapsed:?}, CER {cer:.4} ({errors} edits):\n{actual}");
    for line in result.blocks.iter().flat_map(|b| &b.lines) {
        for word in &line.words {
            let confidence = word.confidence.unwrap();
            assert!((0.0..=1.0).contains(&confidence), "{word:?}");
            assert!(
                word.bounds.x >= line.bounds.x && word.bounds.width > 0.0,
                "{word:?}"
            );
        }
    }
    assert_eq!(lines.len(), LINES.len(), "{actual}");
    // ș, ă and î are reliable. The model sometimes drops ț (blank wins over ț),
    // so this test bounds the error rate instead of asking for every ț.
    for word in ["Ști", "și", "în", "România"] {
        assert!(lines[0].contains(word), "{word:?} in {actual}");
    }
    assert!(cer <= 0.03, "CER {cer} is above 3 %:\n{actual}");
}

#[test]
#[ignore = "needs the downloaded OCR models; set FASTSCAN_MODELS_DIR"]
fn cancelled_job_returns_cancelled() {
    let mut engine = load_engine();
    let (width, height, pixels) = render(&LINES[..1], 40.0);
    let image = ImageView::try_new(width, height, PixelFormat::Gray8, &pixels).unwrap();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = engine.recognize(&image, &OcrOptions::default(), &cancel);
    assert_eq!(result, Err(scanner_core::ScannerError::Cancelled));
}
