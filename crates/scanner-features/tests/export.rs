//! Runs the scenarios in `features/export`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]

use std::str::FromStr;

use anyhow::{Context as _, anyhow, ensure};
use cucumber::{Parameter, World as _, given, then, when};
use scanner_engine::core::{ImageBuffer, ScannerError};
use scanner_engine::pdf::{PdfOptions, PdfPage, PdfPageSize};
use scanner_engine::{ScanOptions, ScannerEngine};
use scanner_features::{StepResult, page_photo};

#[derive(Debug, Default, cucumber::World)]
struct ExportWorld {
    engine: ScannerEngine,
    photo: Option<ImageBuffer>,
    pages: Vec<ImageBuffer>,
    options: PdfOptions,
    pdf: Option<Result<Vec<u8>, ScannerError>>,
}

impl ExportWorld {
    fn pdf(&self) -> anyhow::Result<&[u8]> {
        match self.pdf.as_ref().context("the document was not exported")? {
            Ok(bytes) => Ok(bytes),
            Err(err) => Err(anyhow!("the export failed: {err}")),
        }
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

/// Number of non-overlapping occurrences of `needle` in `haystack`.
fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

#[given("a photo of a page that lies in perspective on a dark desk")]
fn page_in_perspective(world: &mut ExportWorld) -> StepResult {
    world.photo = Some(page_photo()?);
    Ok(())
}

#[given(expr = "the user scanned the photo {int} time(s)")]
fn scan_times(world: &mut ExportWorld, times: usize) -> StepResult {
    let photo = world.photo.as_ref().context("no photo was given")?;
    let page = world.engine.scan(&photo.view(), &ScanOptions::default())?;
    world.pages = vec![page.image; times];
    Ok(())
}

#[given(expr = "the user selects {paper} paper")]
const fn select_paper(world: &mut ExportWorld, paper: Paper) {
    world.options.page_size = paper.0;
}

#[given(expr = "the user names the document {string}")]
fn name_document(world: &mut ExportWorld, title: String) {
    world.options.title = Some(title);
}

#[when("the user exports the document as a PDF")]
fn export(world: &mut ExportWorld) {
    let pages: Vec<PdfPage<'_>> = world
        .pages
        .iter()
        .map(|image| PdfPage::Image(image.view()))
        .collect();
    world.pdf = Some(world.engine.export_pdf(&pages, &world.options));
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
#[expect(
    clippy::needless_pass_by_value,
    reason = "cucumber passes captured strings by value"
)]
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
