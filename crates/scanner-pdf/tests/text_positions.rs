//! Checks where a PDF reader finds the invisible OCR text of a searchable PDF.
//!
//! The OCR boxes are in pixels of the page image. The writer scales and
//! centres the image inside the page margins (spec section 9.1) and must put
//! each word over the same part of the image. This test reads the PDF back
//! with lopdf, follows the text operators and the font widths and metrics, and
//! compares each word's box in points with the box that the page layout gives
//! for its pixel box. The expected layout is computed here from the options,
//! not taken from the writer.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    reason = "test helpers fail the test on malformed output"
)]
#![expect(
    clippy::suboptimal_flops,
    reason = "the expected layout is written as plain formulas, to read like the specification"
)]

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object};
use scanner_codecs::{EncodeFormat, encode};
use scanner_core::{BoundingBox, ImageBuffer, PixelFormat};
use scanner_ocr::{OcrResult, TextBlock, TextLine, TextWord};
use scanner_pdf::{PdfOptions, PdfPage, PdfPageSize, SearchablePage, write_searchable_pdf};

/// A box in PDF points, origin at the bottom left.
#[derive(Debug, Clone, Copy)]
struct PtBox {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

/// One shown word as a reader places it.
#[derive(Debug)]
struct Shown {
    cids: Vec<u16>,
    area: PtBox,
}

fn number(object: &Object) -> f64 {
    match *object {
        Object::Integer(i) => i.to_string().parse().unwrap(),
        Object::Real(r) => r,
        ref other => panic!("not a number: {other:?}"),
    }
}

fn dict<'a>(doc: &'a Document, object: &'a Object) -> &'a Dictionary {
    match object {
        Object::Reference(id) => doc.get_dictionary(*id).unwrap(),
        Object::Dictionary(d) => d,
        other => panic!("not a dictionary: {other:?}"),
    }
}

/// Image rectangle for a page: the expected layout of spec section 9.1.
fn expected_image_rect(width: u32, height: u32, options: &PdfOptions) -> (f64, f64, f64, f64) {
    let (iw, ih) = (f64::from(width), f64::from(height));
    let margin = f64::from(options.margin_pt);
    if let Some((pw, ph)) = options.page_size.points() {
        let (pw, ph) = (f64::from(pw), f64::from(ph));
        // Landscape images get landscape paper.
        let (pw, ph) = if (iw > ih) == (pw > ph) {
            (pw, ph)
        } else {
            (ph, pw)
        };
        let scale = ((pw - 2.0 * margin) / iw).min((ph - 2.0 * margin) / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        ((pw - dw) / 2.0, (ph - dh) / 2.0, dw, dh)
    } else {
        let dpi = f64::from(options.dpi);
        (margin, margin, iw * 72.0 / dpi, ih * 72.0 / dpi)
    }
}

/// Maps a pixel box (origin top left) into the image rectangle on the page.
fn to_points(b: BoundingBox, image: (u32, u32), rect: (f64, f64, f64, f64)) -> PtBox {
    let (x, y, dw, dh) = rect;
    let sx = dw / f64::from(image.0);
    let sy = dh / f64::from(image.1);
    PtBox {
        left: x + f64::from(b.x) * sx,
        right: x + f64::from(b.x + b.width) * sx,
        top: y + dh - f64::from(b.y) * sy,
        bottom: y + dh - f64::from(b.y + b.height) * sy,
    }
}

/// Reads the text of one page: each `Tj` with the area its glyphs cover.
fn shown_words(doc: &Document, page_number: u32) -> Vec<Shown> {
    let page_id = doc.get_pages()[&page_number];
    let page = doc.get_dictionary(page_id).unwrap();
    let resources = dict(doc, page.get(b"Resources").unwrap());
    let fonts = dict(doc, resources.get(b"Font").unwrap());
    let type0 = dict(doc, fonts.get(b"F0").unwrap());
    let descendant = &type0.get(b"DescendantFonts").unwrap().as_array().unwrap()[0];
    let cid_font = dict(doc, descendant);
    let descriptor = dict(doc, cid_font.get(b"FontDescriptor").unwrap());
    let ascent = number(descriptor.get(b"Ascent").unwrap()) / 1000.0;
    let descent = number(descriptor.get(b"Descent").unwrap()) / 1000.0;

    // `/W [first [w1 w2 ...]]`: widths of consecutive CIDs, in thousandths.
    let w = cid_font.get(b"W").unwrap().as_array().unwrap();
    let first = u16::try_from(w[0].as_i64().unwrap()).unwrap();
    let widths: Vec<f64> = w[1].as_array().unwrap().iter().map(number).collect();
    let width_of = |cid: u16| widths[usize::from(cid - first)] / 1000.0;

    let content_id = page.get(b"Contents").unwrap().as_reference().unwrap();
    let stream = doc.get_object(content_id).unwrap().as_stream().unwrap();
    let bytes = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    let content = Content::decode(&bytes).unwrap();

    let (mut size, mut scaling, mut origin) = (0.0, 100.0, (0.0, 0.0));
    let mut out = Vec::new();
    for op in &content.operations {
        match op.operator.as_str() {
            "Tf" => size = number(&op.operands[1]),
            "Tz" => scaling = number(&op.operands[0]),
            "Tm" => {
                let m: Vec<f64> = op.operands.iter().map(number).collect();
                assert_eq!(&m[..4], &[1.0, 0.0, 0.0, 1.0], "no rotation or skew");
                origin = (m[4], m[5]);
            }
            "Tj" => {
                let raw = op.operands[0].as_str().unwrap();
                let cids: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_be_bytes(pair))
                    .collect();
                let natural: f64 = cids.iter().map(|&cid| width_of(cid)).sum();
                let advance = natural * size * scaling / 100.0;
                out.push(Shown {
                    cids,
                    area: PtBox {
                        left: origin.0,
                        right: origin.0 + advance,
                        bottom: origin.1 + descent * size,
                        top: origin.1 + ascent * size,
                    },
                });
            }
            _ => {}
        }
    }
    out
}

fn word(text: &str, x: f32, y: f32, width: f32, height: f32) -> TextWord {
    TextWord {
        text: text.into(),
        bounds: BoundingBox {
            x,
            y,
            width,
            height,
        },
        confidence: Some(0.9),
    }
}

/// One line per word, so no run carries a trailing space.
fn result(words: &[TextWord]) -> OcrResult {
    let lines: Vec<TextLine> = words
        .iter()
        .map(|w| TextLine {
            text: w.text.clone(),
            bounds: w.bounds,
            words: vec![w.clone()],
        })
        .collect();
    OcrResult {
        text: words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        blocks: vec![TextBlock {
            text: String::new(),
            bounds: BoundingBox {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            lines,
        }],
        language: None,
        confidence: Some(0.9),
    }
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() < 0.05,
        "{what}: got {actual}, expected {expected}"
    );
}

/// Writes a page of `width` x `height` pixels with words at the corners and the centre, and
/// checks that each word covers its box on the page.
fn check(width: u32, height: u32, options: &PdfOptions) {
    let image = ImageBuffer::filled(width, height, PixelFormat::Rgb8, 230).unwrap();
    let jpeg = encode(&image.view(), EncodeFormat::Jpeg { quality: 80 }).unwrap();
    let (w, h) = (
        f32::from(u16::try_from(width).unwrap()),
        f32::from(u16::try_from(height).unwrap()),
    );
    let words = [
        word("Știință", 0.0, 0.0, w * 0.3, h * 0.05),
        word("până", w * 0.4, h * 0.45, w * 0.2, h * 0.04),
        word("Größe", w * 0.7, h * 0.95, w * 0.3, h * 0.05),
    ];
    let ocr = result(&words);
    let pdf = write_searchable_pdf(
        &[SearchablePage {
            image: PdfPage::Encoded(&jpeg),
            ocr: Some(&ocr),
        }],
        options,
    )
    .unwrap();
    let doc = Document::load_mem(&pdf).unwrap();
    let rect = expected_image_rect(width, height, options);
    let shown = shown_words(&doc, 1);
    assert_eq!(shown.len(), words.len(), "one text run per word");
    for (word, shown) in words.iter().zip(&shown) {
        assert_eq!(
            shown.cids.len(),
            word.text.chars().count(),
            "{} glyphs",
            word.text
        );
        let expected = to_points(word.bounds, (width, height), rect);
        let what = |edge: &str| format!("{} {edge} ({options:?})", word.text);
        assert_close(shown.area.left, expected.left, &what("left"));
        assert_close(shown.area.right, expected.right, &what("right"));
        assert_close(shown.area.bottom, expected.bottom, &what("bottom"));
        assert_close(shown.area.top, expected.top, &what("top"));
    }
}

fn options(page_size: PdfPageSize, margin_pt: f32, dpi: f32) -> PdfOptions {
    PdfOptions {
        page_size,
        margin_pt,
        dpi,
        ..PdfOptions::default()
    }
}

#[test]
fn words_cover_their_boxes_on_a4_with_margins() {
    check(1000, 1414, &options(PdfPageSize::A4, 36.0, 200.0));
}

#[test]
fn words_cover_their_boxes_on_turned_paper_for_a_landscape_page() {
    check(1400, 1000, &options(PdfPageSize::A4, 20.0, 200.0));
}

#[test]
fn words_cover_their_boxes_when_the_page_height_limits_the_image() {
    check(500, 1000, &options(PdfPageSize::UsLetter, 0.0, 200.0));
}

#[test]
fn words_cover_their_boxes_on_pages_that_fit_the_image() {
    check(800, 600, &options(PdfPageSize::FitImage, 10.0, 150.0));
}

#[test]
fn words_cover_their_boxes_on_a_custom_page_size() {
    check(
        900,
        1200,
        &options(
            PdfPageSize::Custom {
                width_pt: 400.0,
                height_pt: 400.0,
            },
            12.0,
            200.0,
        ),
    );
}
