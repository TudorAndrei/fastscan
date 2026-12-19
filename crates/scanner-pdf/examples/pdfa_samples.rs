//! Writes PDF/A-2b sample files for an independent conformance validator.
//!
//! `mise run validate-pdfa` runs this example and then veraPDF on its output
//! (spec section 9.2, decision record
//! `DEC-20261218-claim-pdf-a-only-after-an-independent-validator-accepts-the-file`).
//! The samples cover the image paths of the writer: JPEG pass-through, raw pixels as JPEG and as Flate, gray, RGB and
//! RGBA (soft mask) images, and the invisible OCR text layer with an embedded
//! font subset.
//!
//! Usage: `cargo run -p scanner-pdf --example pdfa_samples -- <output dir>`

use std::error::Error;
use std::path::PathBuf;

use scanner_codecs::{EncodeFormat, encode};
use scanner_core::{BoundingBox, ImageBuffer, PixelFormat};
use scanner_ocr::{OcrResult, TextBlock, TextLine, TextWord};
use scanner_pdf::{
    ImageCompression, PdfConformance, PdfOptions, PdfPage, PdfPageSize, SearchablePage,
    write_searchable_pdf,
};

const fn bounds(x: f32, y: f32, width: f32, height: f32) -> BoundingBox {
    BoundingBox {
        x,
        y,
        width,
        height,
    }
}

/// One line of recognised text with Romanian and German diacritics.
fn text() -> OcrResult {
    let words: Vec<TextWord> = [("Știință", 40.0), ("până", 220.0), ("Größe", 340.0)]
        .into_iter()
        .map(|(word, x)| TextWord {
            text: word.into(),
            bounds: bounds(x, 40.0, 110.0, 30.0),
            confidence: Some(0.9),
        })
        .collect();
    let line = "Știință până Größe".to_owned();
    OcrResult {
        text: line.clone(),
        blocks: vec![TextBlock {
            text: line.clone(),
            bounds: bounds(40.0, 40.0, 410.0, 30.0),
            lines: vec![TextLine {
                text: line,
                bounds: bounds(40.0, 40.0, 410.0, 30.0),
                words,
            }],
        }],
        language: None,
        confidence: Some(0.9),
    }
}

fn options(compression: ImageCompression, page_size: PdfPageSize) -> PdfOptions {
    PdfOptions {
        page_size,
        margin_pt: 18.0,
        compression,
        title: Some("fastscan PDF/A sample".into()),
        author: Some("fastscan".into()),
        conformance: PdfConformance::PdfA2b,
        ..PdfOptions::default()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("usage: pdfa_samples <output dir>")?,
    );
    std::fs::create_dir_all(&dir)?;

    let rgb = ImageBuffer::filled(600, 800, PixelFormat::Rgb8, 235)?;
    let gray = ImageBuffer::filled(600, 800, PixelFormat::Gray8, 240)?;
    let rgba = ImageBuffer::filled(600, 800, PixelFormat::Rgba8, 200)?;
    let jpeg = encode(&rgb.view(), EncodeFormat::Jpeg { quality: 80 })?;
    let gray_jpeg = encode(&gray.view(), EncodeFormat::Jpeg { quality: 80 })?;
    let png = encode(&rgba.view(), EncodeFormat::Png)?;
    let ocr = text();

    let encoded = [
        SearchablePage {
            image: PdfPage::Encoded(&jpeg),
            ocr: Some(&ocr),
        },
        SearchablePage {
            image: PdfPage::Encoded(&gray_jpeg),
            ocr: None,
        },
        SearchablePage {
            image: PdfPage::Encoded(&png),
            ocr: Some(&ocr),
        },
    ];
    let raw = [
        SearchablePage {
            image: PdfPage::Image(rgb.view()),
            ocr: Some(&ocr),
        },
        SearchablePage {
            image: PdfPage::Image(gray.view()),
            ocr: None,
        },
        SearchablePage {
            image: PdfPage::Image(rgba.view()),
            ocr: Some(&ocr),
        },
    ];

    let samples = [
        (
            "encoded-a4.pdf",
            write_searchable_pdf(
                &encoded,
                &options(ImageCompression::default(), PdfPageSize::A4),
            )?,
        ),
        (
            "raw-jpeg-fit.pdf",
            write_searchable_pdf(
                &raw,
                &options(ImageCompression::default(), PdfPageSize::FitImage),
            )?,
        ),
        (
            "raw-lossless-letter.pdf",
            write_searchable_pdf(
                &raw,
                &options(ImageCompression::Lossless, PdfPageSize::UsLetter),
            )?,
        ),
    ];
    for (name, bytes) in samples {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        println!("{}", path.display());
    }
    Ok(())
}
