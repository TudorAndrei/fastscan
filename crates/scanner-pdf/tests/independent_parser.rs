//! Reads generated PDFs back with lopdf, a parser independent of pdf-writer.
//!
//! The unit tests in `src/` search the output for byte patterns. These tests
//! check what a PDF reader sees instead: a valid cross-reference table, the
//! page tree, page boxes, image `XObject`s and their decoded pixels, and the
//! document information dictionary.
// Clippy exempts `#[test]` functions, not the helpers that check output for them.
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    reason = "test helpers fail the test on malformed output"
)]

use std::collections::BTreeMap;

use lopdf::{Dictionary, Document, Object, ObjectId};
use proptest::prelude::*;
use scanner_codecs::{EncodeFormat, encode};
use scanner_core::{ImageBuffer, PixelFormat};
use scanner_pdf::{ImageCompression, PdfOptions, PdfPage, PdfPageSize, write_pdf};

/// What one page of a parsed PDF holds.
#[derive(Debug)]
struct ParsedPage {
    media_box: [f64; 4],
    width: i64,
    height: i64,
    color_space: Vec<u8>,
    bits: i64,
    filter: Vec<u8>,
    /// Stream bytes as stored, before any filter is undone.
    raw: Vec<u8>,
    /// The content stream, decoded.
    content: Vec<u8>,
}

/// Fails unless every `xref` entry points at the object it names.
///
/// lopdf repairs a broken cross-reference table silently, so this checks
/// the table itself, as a strict reader would.
fn check_xref(pdf: &[u8]) {
    // Offsets count bytes, and image streams are binary: work on bytes.
    let keyword = b"startxref";
    let start = pdf
        .windows(keyword.len())
        .rposition(|w| w == keyword)
        .expect("startxref keyword");
    let tail = String::from_utf8(pdf[start + keyword.len()..].to_vec()).unwrap();
    let offset: usize = tail
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .expect("startxref offset");
    assert!(
        pdf[offset..].starts_with(b"xref"),
        "startxref must point at the table"
    );
    let table = String::from_utf8(pdf[offset..start].to_vec()).unwrap();
    let mut lines = table.lines().skip(1);
    let header: Vec<usize> = lines
        .next()
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect();
    let (first, count) = (header[0], header[1]);
    let entries: Vec<&str> = lines.take(count).collect();
    assert_eq!(entries.len(), count, "xref has {count} entries");
    for (id, line) in (first..).zip(entries) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields[2] == "f" {
            continue;
        }
        let at: usize = fields[0].parse().unwrap();
        assert!(
            pdf[at..].starts_with(format!("{id} 0 obj").as_bytes()),
            "xref entry {id} points at byte {at}, which is not object {id}"
        );
    }
}

fn name(dict: &Dictionary, key: &[u8]) -> Vec<u8> {
    dict.get(key).unwrap().as_name().unwrap().to_vec()
}

fn number(object: &Object) -> f64 {
    match *object {
        Object::Integer(i) => i.to_string().parse().unwrap(),
        Object::Real(r) => r,
        ref other => panic!("not a number: {other:?}"),
    }
}

fn parse(pdf: &[u8]) -> (Document, Vec<ParsedPage>) {
    assert!(pdf.starts_with(b"%PDF-1."), "header");
    check_xref(pdf);
    let doc = Document::load_mem(pdf).expect("lopdf parses the document");
    let pages: BTreeMap<u32, ObjectId> = doc.get_pages();
    let parsed = pages
        .values()
        .map(|&page_id| {
            let page = doc.get_dictionary(page_id).unwrap();
            assert_eq!(name(page, b"Type"), b"Page");
            let media_box: [f64; 4] = page
                .get(b"MediaBox")
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .map(number)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let resources = page.get(b"Resources").unwrap().as_dict().unwrap();
            let x_objects = resources.get(b"XObject").unwrap().as_dict().unwrap();
            assert_eq!(x_objects.len(), 1, "one image per page");
            let image_id = x_objects.get(b"Im0").unwrap().as_reference().unwrap();
            let image = doc.get_object(image_id).unwrap().as_stream().unwrap();
            assert_eq!(name(&image.dict, b"Subtype"), b"Image");
            let content_id = page.get(b"Contents").unwrap().as_reference().unwrap();
            let content = doc
                .get_object(content_id)
                .unwrap()
                .as_stream()
                .unwrap()
                .decompressed_content()
                .unwrap_or_else(|_| {
                    doc.get_object(content_id)
                        .unwrap()
                        .as_stream()
                        .unwrap()
                        .content
                        .clone()
                });
            ParsedPage {
                media_box,
                width: image.dict.get(b"Width").unwrap().as_i64().unwrap(),
                height: image.dict.get(b"Height").unwrap().as_i64().unwrap(),
                color_space: name(&image.dict, b"ColorSpace"),
                bits: image
                    .dict
                    .get(b"BitsPerComponent")
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                filter: name(&image.dict, b"Filter"),
                raw: image.content.clone(),
                content,
            }
        })
        .collect();
    (doc, parsed)
}

/// Decodes a PDF text string: UTF-16BE with a byte order mark, or `PDFDocEncoding` (ASCII here).
fn text(object: &Object) -> String {
    let bytes = object.as_str().unwrap();
    match bytes {
        [0xfe, 0xff, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| u16::from_be_bytes(pair))
                .collect();
            String::from_utf16(&units).unwrap()
        }
        _ => String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

/// A test image with a horizontal and a vertical gradient, so rows and columns differ.
fn gradient(width: u32, height: u32, format: PixelFormat) -> ImageBuffer {
    let mut image = ImageBuffer::filled(width, height, format, 0).unwrap();
    let channels = format.channels();
    let row_bytes = image.row_bytes();
    for (y, row) in image.data_mut().chunks_exact_mut(row_bytes).enumerate() {
        for (x, px) in row.chunks_exact_mut(channels).enumerate() {
            for (c, v) in px.iter_mut().enumerate() {
                *v = u8::try_from((x * 3 + y * 5 + c * 70) % 256).unwrap();
            }
        }
    }
    image
}

#[test]
fn mixed_document_reads_back_page_by_page() {
    let color = gradient(120, 80, PixelFormat::Rgb8);
    let gray = gradient(60, 90, PixelFormat::Gray8);
    let rgba = gradient(40, 30, PixelFormat::Rgba8);
    let jpeg = encode(&color.view(), EncodeFormat::Jpeg { quality: 85 }).unwrap();
    let png = encode(&gray.view(), EncodeFormat::Png).unwrap();
    let pages = [
        PdfPage::Image(color.view()),
        PdfPage::Image(gray.view()),
        PdfPage::Image(rgba.view()),
        PdfPage::Encoded(&jpeg),
        PdfPage::Encoded(&png),
    ];
    let options = PdfOptions {
        page_size: PdfPageSize::A4,
        margin_pt: 36.0,
        compression: ImageCompression::Lossless,
        title: Some("Reçu n° 42 — März".into()),
        author: Some("fastscan tests".into()),
        ..PdfOptions::default()
    };
    let pdf = write_pdf(&pages, &options).unwrap();
    let (doc, parsed) = parse(&pdf);

    assert_eq!(parsed.len(), 5);
    let expected = [
        (120, 80, &b"DeviceRGB"[..], &b"FlateDecode"[..]),
        (60, 90, b"DeviceGray", b"FlateDecode"),
        (40, 30, b"DeviceRGB", b"FlateDecode"),
        (120, 80, b"DeviceRGB", b"DCTDecode"),
        (60, 90, b"DeviceGray", b"FlateDecode"),
    ];
    for (page, (w, h, space, filter)) in parsed.iter().zip(expected) {
        assert_eq!((page.width, page.height), (w, h));
        assert_eq!(page.color_space, space);
        assert_eq!(page.filter, filter);
        assert_eq!(page.bits, 8);
        // A4 turned to the image orientation.
        let landscape = w > h;
        let a4 = if landscape {
            [0.0, 0.0, 842.0, 595.0]
        } else {
            [0.0, 0.0, 595.0, 842.0]
        };
        assert_eq!(page.media_box, a4);
        let content = String::from_utf8_lossy(&page.content);
        assert!(
            content.contains("/Im0 Do"),
            "content draws the image: {content}"
        );
    }

    // Lossless pages decode to the exact source pixels (RGBA loses alpha).
    let doc_image = |i: usize| -> Vec<u8> {
        let page_id = doc.get_pages()[&u32::try_from(i + 1).unwrap()];
        let page = doc.get_dictionary(page_id).unwrap();
        let resources = page.get(b"Resources").unwrap().as_dict().unwrap();
        let x_objects = resources.get(b"XObject").unwrap().as_dict().unwrap();
        let id = x_objects.get(b"Im0").unwrap().as_reference().unwrap();
        doc.get_object(id)
            .unwrap()
            .as_stream()
            .unwrap()
            .decompressed_content()
            .unwrap()
    };
    assert_eq!(doc_image(0), color.data());
    assert_eq!(doc_image(1), gray.data());
    assert_eq!(doc_image(2), rgba.view().to_rgb().data());
    assert_eq!(doc_image(4), gray.data());
    // JPEG input is stored byte for byte.
    assert_eq!(parsed[3].raw, jpeg);

    let info_id = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
    let info = doc.get_dictionary(info_id).unwrap();
    assert_eq!(text(info.get(b"Title").unwrap()), "Reçu n° 42 — März");
    assert_eq!(text(info.get(b"Author").unwrap()), "fastscan tests");
    assert!(text(info.get(b"Producer").unwrap()).starts_with("fastscan "));
}

#[test]
fn fit_image_pages_match_the_image_at_the_dpi() {
    let image = gradient(300, 150, PixelFormat::Gray8);
    let options = PdfOptions {
        dpi: 150.0,
        margin_pt: 10.0,
        ..PdfOptions::default()
    };
    let pdf = write_pdf(&[PdfPage::Image(image.view())], &options).unwrap();
    let (_, parsed) = parse(&pdf);
    // 300 px at 150 dpi is 2 in = 144 pt, plus 10 pt margins.
    assert_eq!(parsed[0].media_box, [0.0, 0.0, 164.0, 92.0]);
}

/// Page sizes, including degenerate custom ones.
fn page_size() -> impl Strategy<Value = PdfPageSize> {
    prop_oneof![
        Just(PdfPageSize::FitImage),
        Just(PdfPageSize::A4),
        Just(PdfPageSize::A3),
        Just(PdfPageSize::UsLetter),
        Just(PdfPageSize::UsLegal),
        (1.0f32..5000.0, 1.0f32..5000.0).prop_map(|(width_pt, height_pt)| {
            PdfPageSize::Custom {
                width_pt,
                height_pt,
            }
        }),
    ]
}

fn page_format() -> impl Strategy<Value = PixelFormat> {
    prop_oneof![
        Just(PixelFormat::Gray8),
        Just(PixelFormat::Rgb8),
        Just(PixelFormat::Rgba8),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Any document the writer accepts is one lopdf reads back with the same pages.
    #[test]
    fn every_written_document_parses(
        specs in prop::collection::vec((1u32..48, 1u32..48, page_format(), any::<bool>()), 1..5),
        size in page_size(),
        margin in 0.0f32..200.0,
        dpi in 10.0f32..1200.0,
        lossless in any::<bool>(),
    ) {
        let images: Vec<(ImageBuffer, bool)> = specs
            .iter()
            .map(|&(w, h, format, as_jpeg)| (gradient(w, h, format), as_jpeg))
            .collect();
        let jpegs: Vec<Option<Vec<u8>>> = images
            .iter()
            .map(|(img, as_jpeg)| {
                as_jpeg.then(|| encode(&img.view().to_rgb().view(), EncodeFormat::default()).unwrap())
            })
            .collect();
        let pages: Vec<PdfPage<'_>> = images
            .iter()
            .zip(&jpegs)
            .map(|((img, _), jpeg)| {
                jpeg.as_ref()
                    .map_or_else(|| PdfPage::Image(img.view()), |bytes| PdfPage::Encoded(bytes))
            })
            .collect();
        let options = PdfOptions {
            page_size: size,
            margin_pt: margin,
            dpi,
            compression: if lossless {
                ImageCompression::Lossless
            } else {
                ImageCompression::Jpeg { quality: 75 }
            },
            ..PdfOptions::default()
        };
        let pdf = write_pdf(&pages, &options).unwrap();
        let (_, parsed) = parse(&pdf);
        prop_assert_eq!(parsed.len(), specs.len());
        for (page, &(w, h, ..)) in parsed.iter().zip(&specs) {
            prop_assert_eq!((page.width, page.height), (i64::from(w), i64::from(h)));
            let [x0, y0, x1, y1] = page.media_box;
            prop_assert!(x0 == 0.0 && y0 == 0.0 && x1 > 0.0 && y1 > 0.0 && x1 <= 14_400.0 && y1 <= 14_400.0,
                "media box {:?}", page.media_box);
        }
    }

    /// Option values from untrusted JS either fail or still give a readable PDF
    /// with a finite, positive page.
    #[test]
    fn any_option_values_give_a_valid_pdf_or_an_error(
        margin in any::<f32>(),
        dpi in any::<f32>(),
        width_pt in any::<f32>(),
        height_pt in any::<f32>(),
        custom in any::<bool>(),
    ) {
        let image = gradient(16, 12, PixelFormat::Gray8);
        let options = PdfOptions {
            page_size: if custom {
                PdfPageSize::Custom { width_pt, height_pt }
            } else {
                PdfPageSize::FitImage
            },
            margin_pt: margin,
            dpi,
            ..PdfOptions::default()
        };
        if let Ok(pdf) = write_pdf(&[PdfPage::Image(image.view())], &options) {
            let (_, parsed) = parse(&pdf);
            let [_, _, x1, y1] = parsed[0].media_box;
            prop_assert!(x1.is_finite() && y1.is_finite() && x1 > 0.0 && y1 > 0.0,
                "options {:?} gave media box {:?}", options, parsed[0].media_box);
        }
    }
}
