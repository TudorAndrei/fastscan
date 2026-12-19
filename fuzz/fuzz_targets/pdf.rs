//! Builds PDFs from arbitrary pages and options.
//!
//! `write_pdf` must return a document or an error, never panic. Every
//! document it returns must parse with lopdf, an independent reader, and
//! have one page per input page, each with a finite, non-empty `MediaBox`.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use scanner_core::{ImageBuffer, PixelFormat};
use scanner_pdf::{ImageCompression, PdfConformance, PdfOptions, PdfPage, PdfPageSize, write_pdf};

#[derive(Debug, Arbitrary)]
enum Page {
    /// Raw pixels; dimensions stay small so each run is fast.
    Raw {
        width: u8,
        height: u8,
        format: u8,
        pixels: Vec<u8>,
    },
    /// Encoded bytes, as the web app passes them (JPEG, PNG or WebP, or junk).
    Encoded(Vec<u8>),
}

#[derive(Debug, Arbitrary)]
enum Size {
    FitImage,
    A4,
    A3,
    UsLetter,
    UsLegal,
    Custom(f32, f32),
}

#[derive(Debug, Arbitrary)]
struct Input {
    pages: Vec<Page>,
    size: Size,
    margin_pt: f32,
    dpi: f32,
    /// `None` is lossless; `Some(q)` is JPEG at quality `q`.
    jpeg_quality: Option<u8>,
    title: Option<String>,
    author: Option<String>,
    /// PDF/A-2b instead of plain PDF 1.7.
    pdfa: bool,
}

const FORMATS: [PixelFormat; 3] = [PixelFormat::Gray8, PixelFormat::Rgb8, PixelFormat::Rgba8];

fuzz_target!(|input: Input| {
    if input.pages.len() > 4 {
        return;
    }
    let raws: Vec<Option<ImageBuffer>> = input
        .pages
        .iter()
        .map(|page| match page {
            Page::Raw {
                width,
                height,
                format,
                pixels,
            } => {
                let format = FORMATS[usize::from(*format) % FORMATS.len()];
                ImageBuffer::try_new(
                    u32::from(*width),
                    u32::from(*height),
                    format,
                    pixels.clone(),
                )
                .ok()
            }
            Page::Encoded(_) => None,
        })
        .collect();
    let mut pages = Vec::with_capacity(input.pages.len());
    for (page, raw) in input.pages.iter().zip(&raws) {
        match (page, raw) {
            (Page::Encoded(bytes), _) => pages.push(PdfPage::Encoded(bytes)),
            (Page::Raw { .. }, Some(image)) => pages.push(PdfPage::Image(image.view())),
            (Page::Raw { .. }, None) => return,
        }
    }
    let options = PdfOptions {
        page_size: match input.size {
            Size::FitImage => PdfPageSize::FitImage,
            Size::A4 => PdfPageSize::A4,
            Size::A3 => PdfPageSize::A3,
            Size::UsLetter => PdfPageSize::UsLetter,
            Size::UsLegal => PdfPageSize::UsLegal,
            Size::Custom(width_pt, height_pt) => PdfPageSize::Custom {
                width_pt,
                height_pt,
            },
        },
        margin_pt: input.margin_pt,
        dpi: input.dpi,
        compression: input
            .jpeg_quality
            .map_or(ImageCompression::Lossless, |quality| {
                ImageCompression::Jpeg { quality }
            }),
        title: input.title,
        author: input.author,
        conformance: if input.pdfa {
            PdfConformance::PdfA2b
        } else {
            PdfConformance::Standard
        },
        // Encryption is not fuzzed here: lopdf would need the password to check the output.
        password: None,
    };
    let Ok(pdf) = write_pdf(&pages, &options) else {
        return;
    };
    let doc = lopdf::Document::load_mem(&pdf).expect("lopdf reads every written PDF");
    let page_ids = doc.get_pages();
    assert_eq!(page_ids.len(), pages.len());
    for id in page_ids.into_values() {
        let page = doc.get_dictionary(id).expect("page dictionary");
        let media_box = page
            .get(b"MediaBox")
            .and_then(lopdf::Object::as_array)
            .expect("MediaBox array");
        let side = |i: usize| media_box.get(i).and_then(|o| o.as_float().ok());
        let (width, height) = (side(2).expect("width"), side(3).expect("height"));
        assert!(
            width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0,
            "MediaBox {media_box:?}"
        );
    }
});
