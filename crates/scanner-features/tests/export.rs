//! Runs the scenarios in `features/export`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]
#![expect(
    clippy::needless_pass_by_value,
    reason = "cucumber passes captured strings by value"
)]

use std::str::FromStr;
use std::sync::OnceLock;

use anyhow::{Context as _, anyhow, bail, ensure};
use cucumber::{Parameter, World as _, given, then, when};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, LoadOptions, Object};
use scanner_engine::core::num::u32_to_f32;
use scanner_engine::core::{BoundingBox, ImageBuffer, ScannerError};
use scanner_engine::ocr::{OcrResult, TextBlock, TextLine, TextWord};
use scanner_engine::pdf::{
    PageRange, PdfConformance, PdfOptions, PdfPage, PdfPageSize, PdfPassword, SearchablePage,
};
use scanner_engine::{ScanOptions, ScannerEngine};
use scanner_features::{StepResult, page_photo};

#[derive(Debug, Default, cucumber::World)]
struct ExportWorld {
    engine: ScannerEngine,
    photo: Option<ImageBuffer>,
    pages: Vec<ImageBuffer>,
    /// OCR result of each page, by index.
    ocr: Vec<Option<OcrResult>>,
    options: PdfOptions,
    pdf: Option<Result<Vec<u8>, ScannerError>>,
    /// Input files of a merge.
    inputs: Vec<Vec<u8>>,
    /// Result of a merge or split.
    outputs: Option<Result<Vec<Vec<u8>>, ScannerError>>,
}

impl ExportWorld {
    fn pdf(&self) -> anyhow::Result<&[u8]> {
        match self.pdf.as_ref().context("the document was not exported")? {
            Ok(bytes) => Ok(bytes),
            Err(err) => Err(anyhow!("the export failed: {err}")),
        }
    }

    fn document(&self) -> anyhow::Result<Document> {
        Ok(Document::load_mem(self.pdf()?)?)
    }

    fn outputs(&self) -> anyhow::Result<&[Vec<u8>]> {
        match self.outputs.as_ref().context("no PDF operation ran")? {
            Ok(outputs) => Ok(outputs),
            Err(err) => Err(anyhow!("the PDF operation failed: {err}")),
        }
    }

    /// Scans the photo `times` times as pages with no OCR result.
    fn scan(&mut self, times: usize) -> StepResult {
        // Every scenario scans the same photo with the same options; scan it once.
        static PAGE: OnceLock<ImageBuffer> = OnceLock::new();
        let photo = self.photo.as_ref().context("no photo was given")?;
        let page = if let Some(page) = PAGE.get() {
            page
        } else {
            let scanned = self.engine.scan(&photo.view(), &ScanOptions::default())?;
            PAGE.get_or_init(|| scanned.image)
        };
        self.pages = vec![page.clone(); times];
        self.ocr = vec![None; times];
        Ok(())
    }

    fn export(&self) -> Result<Vec<u8>, ScannerError> {
        let pages: Vec<SearchablePage<'_>> = self
            .pages
            .iter()
            .zip(&self.ocr)
            .map(|(image, ocr)| SearchablePage {
                image: PdfPage::Image(image.view()),
                ocr: ocr.as_ref(),
            })
            .collect();
        self.engine.export_searchable_pdf(&pages, &self.options)
    }
}

/// A paper size for PDF pages, as the user names it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "paper", regex = "A4|A3|US Letter|US Legal")]
struct Paper(PdfPageSize);

impl FromStr for Paper {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "A4" => PdfPageSize::A4,
            "A3" => PdfPageSize::A3,
            "US Letter" => PdfPageSize::UsLetter,
            "US Legal" => PdfPageSize::UsLegal,
            other => return Err(anyhow!("unknown paper {other:?}")),
        }))
    }
}

/// Why a PDF operation failed, as the user reads it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(
    name = "pdf_failure",
    regex = "an input PDF is not valid|the options are not valid"
)]
enum PdfFailure {
    InvalidPdf,
    InvalidOptions,
}

impl FromStr for PdfFailure {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s {
            "an input PDF is not valid" => Ok(Self::InvalidPdf),
            "the options are not valid" => Ok(Self::InvalidOptions),
            other => Err(anyhow!("unknown failure {other:?}")),
        }
    }
}

impl PdfFailure {
    const fn matches(self, err: &ScannerError) -> bool {
        matches!(
            (self, err),
            (Self::InvalidPdf, ScannerError::InvalidPdf)
                | (Self::InvalidOptions, ScannerError::InvalidOptions(_))
        )
    }
}

/// Number of non-overlapping occurrences of `needle` in `haystack`.
fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

/// One line of OCR words, laid out left to right across the upper part of a page.
fn ocr_line(text: &str, page_width: u32) -> OcrResult {
    let words: Vec<&str> = text.split_whitespace().collect();
    let slots = u32_to_f32(u32::try_from(words.len()).unwrap_or(u32::MAX).max(1));
    let slot = u32_to_f32(page_width) * 0.8 / slots;
    let words: Vec<TextWord> = (0u16..)
        .zip(&words)
        .map(|(index, word)| TextWord {
            text: (*word).to_owned(),
            bounds: BoundingBox {
                x: f32::from(index).mul_add(slot, u32_to_f32(page_width) * 0.1),
                y: 100.0,
                width: slot * 0.9,
                height: 30.0,
            },
            confidence: Some(0.9),
        })
        .collect();
    let bounds = BoundingBox {
        x: u32_to_f32(page_width) * 0.1,
        y: 100.0,
        width: u32_to_f32(page_width) * 0.8,
        height: 30.0,
    };
    OcrResult {
        text: text.to_owned(),
        blocks: vec![TextBlock {
            text: text.to_owned(),
            bounds,
            lines: vec![TextLine {
                text: text.to_owned(),
                bounds,
                words,
            }],
        }],
        language: None,
        confidence: Some(0.9),
    }
}

/// Text of one page, with runs of whitespace collapsed to one space.
fn page_text(doc: &Document, page: u32) -> anyhow::Result<String> {
    let text = doc.extract_text(&[page])?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `[width, height]` of a page's media box, in points.
fn media_box(doc: &Document, page_id: lopdf::ObjectId) -> anyhow::Result<[f32; 2]> {
    let page = doc.get_dictionary(page_id)?;
    let values: Vec<f32> = page
        .get(b"MediaBox")?
        .as_array()?
        .iter()
        .map(Object::as_float)
        .collect::<Result<_, _>>()?;
    match values.as_slice() {
        [x0, y0, x1, y1] => Ok([x1 - x0, y1 - y0]),
        _ => bail!("malformed media box {values:?}"),
    }
}

/// The catalog of `doc`, with references resolved.
fn catalog(doc: &Document) -> anyhow::Result<&Dictionary> {
    Ok(doc.catalog()?)
}

/// Resolves `object` if it is a reference.
fn resolve<'a>(doc: &'a Document, object: &'a Object) -> anyhow::Result<&'a Object> {
    Ok(doc.dereference(object)?.1)
}

#[given("a photo of a page that lies in perspective on a dark desk")]
fn page_in_perspective(world: &mut ExportWorld) -> StepResult {
    world.photo = Some(page_photo()?);
    Ok(())
}

#[given(expr = "the user scanned the photo {int} time(s)")]
fn scan_times(world: &mut ExportWorld, times: usize) -> StepResult {
    world.scan(times)
}

#[given(expr = "the user selects {paper} paper")]
const fn select_paper(world: &mut ExportWorld, paper: Paper) {
    world.options.page_size = paper.0;
}

#[given(expr = "the user names the document {string}")]
fn name_document(world: &mut ExportWorld, title: String) {
    world.options.title = Some(title);
}

#[given(expr = "OCR recognised the words {string} on page {int}")]
fn recognised_words(world: &mut ExportWorld, words: String, page: usize) -> StepResult {
    let index = page.checked_sub(1).context("pages count from 1")?;
    let width = world.pages.get(index).context("no such page")?.width();
    let slot = world.ocr.get_mut(index).context("no such page")?;
    *slot = Some(ocr_line(&words, width));
    Ok(())
}

#[given("OCR recognised the page number on every page")]
fn recognised_page_numbers(world: &mut ExportWorld) {
    for (number, (image, slot)) in (1u32..).zip(world.pages.iter().zip(&mut world.ocr)) {
        *slot = Some(ocr_line(&format!("page-{number}"), image.width()));
    }
}

#[given(expr = "the user protects the document with the password {string}")]
fn protect(world: &mut ExportWorld, password: String) {
    world.options.password = Some(PdfPassword {
        user: password,
        owner: None,
    });
}

#[given("the user selects PDF/A-2b output")]
const fn select_pdfa(world: &mut ExportWorld) {
    world.options.conformance = PdfConformance::PdfA2b;
}

#[given(expr = "a PDF of {int} {paper} pages and a PDF of {int} {paper} pages")]
fn two_pdfs(
    world: &mut ExportWorld,
    first: usize,
    first_paper: Paper,
    second: usize,
    second_paper: Paper,
) -> StepResult {
    world.photo = Some(page_photo()?);
    for (pages, paper) in [(first, first_paper), (second, second_paper)] {
        world.scan(pages)?;
        world.options.page_size = paper.0;
        world.inputs.push(world.export()?);
    }
    Ok(())
}

#[given(expr = "a PDF of {int} {paper} pages and a damaged PDF file")]
fn pdf_and_damaged_file(world: &mut ExportWorld, pages: usize, paper: Paper) -> StepResult {
    world.photo = Some(page_photo()?);
    world.scan(pages)?;
    world.options.page_size = paper.0;
    let pdf = world.export()?;
    let damaged = pdf.get(..pdf.len() / 3).context("empty PDF")?.to_vec();
    world.inputs = vec![pdf, damaged];
    Ok(())
}

#[when("the user exports the document as a PDF")]
#[given("the user exports the document as a PDF")]
fn export(world: &mut ExportWorld) {
    world.pdf = Some(world.export());
}

#[when("the user merges the PDFs")]
fn merge(world: &mut ExportWorld) {
    let inputs: Vec<&[u8]> = world.inputs.iter().map(Vec::as_slice).collect();
    world.outputs = Some(world.engine.merge_pdfs(&inputs).map(|pdf| vec![pdf]));
}

#[when(expr = "the user splits the PDF into the pages {string}")]
fn split(world: &mut ExportWorld, ranges: String) -> StepResult {
    let ranges = ranges
        .split(',')
        .map(|range| {
            let range = range.trim();
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            Ok(PageRange::new(first.parse()?, last.parse()?))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let pdf = world.pdf()?;
    world.outputs = Some(world.engine.split_pdf(pdf, &ranges));
    Ok(())
}

#[then(expr = "the file is a PDF with {int} page(s)")]
fn page_count(world: &mut ExportWorld, expected: usize) -> StepResult {
    let pdf = world.pdf()?;
    ensure!(pdf.starts_with(b"%PDF-"), "the file has no PDF header");
    // Page objects; the page tree is "/Type /Pages".
    let pages = count(pdf, b"/Type /Page").saturating_sub(count(pdf, b"/Type /Pages"));
    ensure!(pages == expected, "the PDF has {pages} pages");
    Ok(())
}

#[then(expr = "every PDF page is {int} by {int} points")]
fn page_size(world: &mut ExportWorld, width: u32, height: u32) -> StepResult {
    let pdf = world.pdf()?;
    let media_box = format!("/MediaBox [0 0 {width} {height}]");
    ensure!(
        count(pdf, media_box.as_bytes()) == world.pages.len(),
        "not every page has {media_box}"
    );
    Ok(())
}

#[then(expr = "the PDF has the title {string}")]
fn has_title(world: &mut ExportWorld, title: String) -> StepResult {
    let pdf = world.pdf()?;
    let entry = format!("/Title ({title})");
    ensure!(count(pdf, entry.as_bytes()) == 1, "no {entry} entry");
    Ok(())
}

#[then("the export fails because the PDF cannot be made")]
fn export_fails(world: &mut ExportWorld) -> StepResult {
    let result = world
        .pdf
        .as_ref()
        .context("the document was not exported")?;
    ensure!(
        matches!(result, Err(ScannerError::PdfGenerationFailed)),
        "expected a PDF generation error, got {:?}",
        result.as_ref().map(Vec::len)
    );
    Ok(())
}

#[then(expr = "the PDF operation fails because {pdf_failure}")]
fn operation_fails(world: &mut ExportWorld, failure: PdfFailure) -> StepResult {
    let err = match (&world.outputs, &world.pdf) {
        (Some(Err(err)), _) | (None, Some(Err(err))) => err,
        (Some(Ok(_)), _) | (None, Some(Ok(_))) => bail!("the PDF operation succeeded"),
        (None, None) => bail!("no PDF operation ran"),
    };
    ensure!(failure.matches(err), "expected {failure:?}, got {err:?}");
    Ok(())
}

#[then(expr = "the text of PDF page {int} is {string}")]
fn text_is(world: &mut ExportWorld, page: u32, expected: String) -> StepResult {
    let text = page_text(&world.document()?, page)?;
    ensure!(text == expected, "page {page} has the text {text:?}");
    Ok(())
}

#[then(expr = "PDF page {int} has no text")]
fn no_text(world: &mut ExportWorld, page: u32) -> StepResult {
    let text = page_text(&world.document()?, page)?;
    ensure!(text.is_empty(), "page {page} has the text {text:?}");
    Ok(())
}

#[then("the PDF text is invisible and uses an embedded font")]
fn text_is_invisible(world: &mut ExportWorld) -> StepResult {
    let doc = world.document()?;
    let mut text_pages = 0usize;
    for page_id in doc.get_pages().into_values() {
        let content = Content::decode(&doc.get_page_content_with_limit(page_id, 1 << 24)?)?;
        let shows_text = content.operations.iter().any(|op| op.operator == "Tj");
        if !shows_text {
            continue;
        }
        text_pages = text_pages.saturating_add(1);
        let invisible = content.operations.iter().any(|op| {
            op.operator == "Tr" && op.operands.first().and_then(|o| o.as_i64().ok()) == Some(3)
        });
        ensure!(invisible, "the text is not in rendering mode 3");
        for font in doc.get_page_fonts(page_id)?.into_values() {
            let descendants = font.get(b"DescendantFonts")?.as_array()?;
            let cid_font =
                resolve(&doc, descendants.first().context("no descendant font")?)?.as_dict()?;
            let descriptor = resolve(&doc, cid_font.get(b"FontDescriptor")?)?.as_dict()?;
            let file = resolve(&doc, descriptor.get(b"FontFile2")?)?.as_stream()?;
            ensure!(!file.content.is_empty(), "the font program is empty");
            ensure!(font.has(b"ToUnicode"), "the font has no ToUnicode map");
        }
    }
    ensure!(text_pages > 0, "no page shows text");
    Ok(())
}

#[then(expr = "the merged PDF has {int} pages")]
fn merged_pages(world: &mut ExportWorld, expected: usize) -> StepResult {
    let [merged] = world.outputs()? else {
        bail!("the merge did not give one PDF");
    };
    let pages = Document::load_mem(merged)?.get_pages().len();
    ensure!(pages == expected, "the merged PDF has {pages} pages");
    Ok(())
}

#[then(expr = "pages {int} to {int} of the merged PDF are {int} by {int} points")]
fn merged_page_sizes(
    world: &mut ExportWorld,
    first: u32,
    last: u32,
    width: u32,
    height: u32,
) -> StepResult {
    let [merged] = world.outputs()? else {
        bail!("the merge did not give one PDF");
    };
    let doc = Document::load_mem(merged)?;
    let pages = doc.get_pages();
    for number in first..=last {
        let page_id = *pages.get(&number).context("missing page")?;
        let size = media_box(&doc, page_id)?;
        let [w, h] = size;
        ensure!(
            (w - u32_to_f32(width)).abs() < 0.01 && (h - u32_to_f32(height)).abs() < 0.01,
            "page {number} is {size:?}"
        );
    }
    Ok(())
}

#[then(expr = "the split gives {int} PDFs with {int}, {int} and {int} pages")]
fn split_counts(world: &mut ExportWorld, parts: usize, a: usize, b: usize, c: usize) -> StepResult {
    let outputs = world.outputs()?;
    ensure!(
        outputs.len() == parts,
        "the split gave {} PDFs",
        outputs.len()
    );
    let counts = outputs
        .iter()
        .map(|pdf| Ok(Document::load_mem(pdf)?.get_pages().len()))
        .collect::<anyhow::Result<Vec<_>>>()?;
    ensure!(counts == [a, b, c], "the parts have {counts:?} pages");
    Ok(())
}

#[then(expr = "split PDF {int} has the text {string}")]
fn split_text(world: &mut ExportWorld, part: usize, expected: String) -> StepResult {
    let index = part.checked_sub(1).context("parts count from 1")?;
    let pdf = world.outputs()?.get(index).context("no such part")?;
    let doc = Document::load_mem(pdf)?;
    let pages: Vec<u32> = doc.get_pages().into_keys().collect();
    let text = doc.extract_text(&pages)?;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(text == expected, "part {part} has the text {text:?}");
    Ok(())
}

#[then("the PDF is encrypted with AES-256")]
fn aes_256(world: &mut ExportWorld) -> StepResult {
    let doc = world.document()?;
    let encrypt = doc.get_encrypted()?;
    let integer = |key: &[u8]| -> anyhow::Result<i64> { Ok(encrypt.get(key)?.as_i64()?) };
    ensure!(
        integer(b"V")? == 5 && integer(b"R")? == 6,
        "not the AES-256 handler"
    );
    let filter = encrypt.get(b"CF")?.as_dict()?.get(b"StdCF")?.as_dict()?;
    ensure!(
        filter.get(b"CFM")?.as_name()? == b"AESV3",
        "the crypt filter is not AES-256"
    );
    Ok(())
}

#[then("the PDF does not open without a password")]
fn needs_password(world: &mut ExportWorld) -> StepResult {
    // lopdf reads the file structure, but no page can be read without the key.
    if let Ok(doc) = Document::load_mem(world.pdf()?) {
        ensure!(doc.is_encrypted(), "the PDF is not encrypted");
        let pages = doc.get_pages().len();
        ensure!(pages == 0, "{pages} pages are readable without a password");
    }
    Ok(())
}

#[then(expr = "the PDF does not open with the password {string}")]
fn wrong_password(world: &mut ExportWorld, password: String) -> StepResult {
    let opened =
        Document::load_mem_with_options(world.pdf()?, LoadOptions::with_password(&password));
    ensure!(opened.is_err(), "the PDF opened with a wrong password");
    Ok(())
}

#[then(expr = "the PDF opens with the password {string} and has {int} page(s)")]
fn right_password(world: &mut ExportWorld, password: String, pages: usize) -> StepResult {
    let pdf = world.pdf()?;
    let doc = Document::load_mem_with_options(pdf, LoadOptions::with_password(&password))?;
    ensure!(!doc.is_encrypted(), "the PDF is still encrypted");
    let count = doc.get_pages().len();
    ensure!(count == pages, "the PDF has {count} pages");
    let page_id = *doc.get_pages().get(&1).context("no first page")?;
    ensure!(
        !doc.get_page_images(page_id)?.is_empty(),
        "the decrypted page has no image"
    );
    Ok(())
}

#[then("the PDF declares PDF/A-2 conformance B in its XMP metadata")]
fn pdfa_declared(world: &mut ExportWorld) -> StepResult {
    let xmp = xmp(&world.document()?)?;
    ensure!(
        xmp.contains("<pdfaid:part>2</pdfaid:part>"),
        "no PDF/A part in {xmp}"
    );
    ensure!(
        xmp.contains("<pdfaid:conformance>B</pdfaid:conformance>"),
        "no PDF/A conformance in {xmp}"
    );
    Ok(())
}

#[then(expr = "the XMP metadata has the title {string}")]
fn xmp_title(world: &mut ExportWorld, title: String) -> StepResult {
    let xmp = xmp(&world.document()?)?;
    ensure!(
        xmp.contains(&format!(">{title}</rdf:li>")),
        "no title in {xmp}"
    );
    Ok(())
}

/// The uncompressed XMP packet that the catalog references.
fn xmp(doc: &Document) -> anyhow::Result<String> {
    let stream = resolve(doc, catalog(doc)?.get(b"Metadata")?)?.as_stream()?;
    ensure!(
        stream.dict.get(b"Subtype")?.as_name()? == b"XML",
        "the metadata is not XML"
    );
    ensure!(!stream.dict.has(b"Filter"), "the metadata is compressed");
    Ok(String::from_utf8(stream.content.clone())?)
}

#[then("the PDF has an sRGB output intent with an embedded ICC profile")]
fn output_intent(world: &mut ExportWorld) -> StepResult {
    let doc = world.document()?;
    let intents = catalog(&doc)?.get(b"OutputIntents")?.as_array()?;
    let [intent] = intents.as_slice() else {
        bail!("expected one output intent, got {}", intents.len());
    };
    let intent = resolve(&doc, intent)?.as_dict()?;
    ensure!(
        intent.get(b"S")?.as_name()? == b"GTS_PDFA1",
        "not a PDF/A output intent"
    );
    let profile = resolve(&doc, intent.get(b"DestOutputProfile")?)?.as_stream()?;
    ensure!(
        profile.dict.get(b"N")?.as_i64()? == 3,
        "the profile is not RGB"
    );
    let mut profile = profile.clone();
    let bytes = profile
        .decompressed_content()
        .unwrap_or_else(|_| profile.content.clone());
    profile.content.clear();
    ensure!(
        bytes.get(36..40) == Some(b"acsp"),
        "the profile is not an ICC profile"
    );
    ensure!(bytes.get(16..20) == Some(b"RGB "), "the profile is not RGB");
    Ok(())
}

#[then("the PDF has a file identifier and is not encrypted")]
fn file_id_no_encryption(world: &mut ExportWorld) -> StepResult {
    let doc = world.document()?;
    let id = doc.trailer.get(b"ID")?.as_array()?;
    ensure!(id.len() == 2, "the file identifier is not a pair");
    ensure!(!doc.trailer.has(b"Encrypt"), "the PDF is encrypted");
    Ok(())
}

fn main() {
    if scanner_features::is_nextest_listing(std::env::args()) {
        return;
    }
    futures::executor::block_on(
        ExportWorld::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features/export")),
    );
}
