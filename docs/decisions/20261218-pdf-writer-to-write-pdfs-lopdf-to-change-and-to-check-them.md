---
id: DEC-20261218-pdf-writer-to-write-pdfs-lopdf-to-change-and-to-check-them
kind: decision
title: 'pdf-writer to write PDFs, lopdf to change and to check them'
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-pdf/src/**/*.rs'
  - 'crates/scanner-pdf/tests/**/*.rs'
  - 'fuzz/fuzz_targets/**/*.rs'
targets:
  symbols:
    - 'crates/scanner-pdf/src/lib.rs#fn:write_pdf'
    - 'crates/scanner-pdf/src/edit.rs#fn:merge_pdfs'
    - 'crates/scanner-pdf/src/edit.rs#fn:split_pdf'
    - 'crates/scanner-pdf/src/edit.rs#fn:protect_pdf'
---

# pdf-writer to write PDFs, lopdf to change and to check them

## Context

The engine writes multi-page PDFs with JPEG pass-through, Flate pages, metadata and an OCR text
layer. It must also merge, split and password-protect existing PDFs. Tests need to check the
written files with a reader that does not share code with the writer.

## Decision

- `pdf-writer` writes all new PDFs.
- `lopdf` merges, splits and encrypts existing PDFs (AES-256, revision 6).
- `lopdf` is also the independent parser in the tests: they read generated PDFs back and check
  the page tree, MediaBox, image XObjects, decoded pixels, metadata and the position of each OCR
  word. The `pdf` fuzz target reads every result back with lopdf.

## Consequences

- A writer bug that a reader cannot parse is found by tests. Commit `6d6f6d4` fixed such a case
  (NaN or very large page geometry).
- Two PDF crates are dependencies. They have different jobs, so this does not break the rule
  against two libraries for the same work.
- lopdf is one parser. It does not prove that every PDF reader accepts the file.

## Alternatives considered

- lopdf for writing too: not recorded as evaluated.

## Sources

Technical specification sections 9 and 16; `crates/scanner-pdf`; commits `6d00aa2`, `34d0c2a`,
`894e6f9`.
