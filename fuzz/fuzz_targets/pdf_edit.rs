//! Reads arbitrary bytes as a PDF and merges and splits it.
//!
//! `page_count`, `split_pdf` and `merge_pdfs` read PDFs that the user chose, so the input is
//! untrusted. Each must return a result or an error, never panic. Merge and split may reject a
//! damaged PDF that `page_count` reads, because they follow more of its objects. Every document
//! that they return must parse again, with the expected page count.
#![no_main]

use libfuzzer_sys::fuzz_target;
use scanner_pdf::{PageRange, merge_pdfs, page_count, split_pdf};

fuzz_target!(|data: &[u8]| {
    let Ok(pages) = page_count(data) else {
        return;
    };
    let Ok(last) = u32::try_from(pages) else {
        return;
    };
    if let Ok(parts) = split_pdf(data, &[PageRange::new(1, 1), PageRange::new(1, last)]) {
        let counts: Vec<usize> = parts
            .iter()
            .map(|part| page_count(part).expect("a split part parses"))
            .collect();
        assert_eq!(counts, [1, pages]);
    }
    if let Ok(merged) = merge_pdfs(&[data, data]) {
        assert_eq!(
            page_count(&merged).expect("the merged PDF parses"),
            pages * 2
        );
    }
});
