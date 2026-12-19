//! PDFs from outside the app (merge, split, page count) are untrusted input.
//!
//! Cases that `fuzz/fuzz_targets/pdf_edit.rs` found are kept here as regular tests.
// Clippy exempts `#[test]` functions, not the helpers that build the input for them.
#![expect(
    clippy::unwrap_used,
    reason = "test helpers fail the test on unexpected input"
)]

use lopdf::Document;
use scanner_core::{ImageBuffer, PixelFormat, ScannerError};
use scanner_pdf::{PageRange, PdfOptions, PdfPage, merge_pdfs, page_count, split_pdf, write_pdf};

/// A valid PDF with `pages` small gray pages.
fn pdf_with_pages(pages: usize) -> Vec<u8> {
    let image = ImageBuffer::filled(8, 8, PixelFormat::Gray8, 200).unwrap();
    let pages: Vec<PdfPage<'_>> = (0..pages).map(|_| PdfPage::Image(image.view())).collect();
    write_pdf(&pages, &PdfOptions::default()).unwrap()
}

#[test]
fn rejects_a_page_tree_that_refers_to_missing_pages() {
    let mut doc = Document::load_mem(&pdf_with_pages(3)).unwrap();
    let last = doc.get_pages()[&3];
    doc.objects.remove(&last);
    let mut damaged = Vec::new();
    doc.save_to(&mut damaged).unwrap();

    // The page tree says 3 pages, but only 2 exist: a split of "all pages" would lose one.
    assert!(matches!(
        page_count(&damaged),
        Err(ScannerError::InvalidPdf)
    ));
    assert!(matches!(
        split_pdf(&damaged, &[PageRange::new(1, 3)]),
        Err(ScannerError::InvalidPdf)
    ));
    assert!(matches!(
        merge_pdfs(&[&damaged]),
        Err(ScannerError::InvalidPdf)
    ));
}

#[test]
fn splits_and_merges_a_valid_pdf() {
    let pdf = pdf_with_pages(3);
    assert_eq!(page_count(&pdf).unwrap(), 3);
    let parts = split_pdf(&pdf, &[PageRange::new(1, 1), PageRange::new(1, 3)]).unwrap();
    assert_eq!(page_count(&parts[0]).unwrap(), 1);
    assert_eq!(page_count(&parts[1]).unwrap(), 3);
    assert_eq!(page_count(&merge_pdfs(&[&pdf, &pdf]).unwrap()).unwrap(), 6);
}
