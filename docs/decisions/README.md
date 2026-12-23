---
id: DEC-README
kind: doc
title: Decisions
---

# Decisions

Each file in this directory records one decision of fastscan: the context, the decision, the
consequences and the alternatives considered. [criv](https://github.com/TudorAndrei/criv) checks
the records. The `governs:` globs and the `targets:` symbols of each record link it to the code
that it controls, and the `policy:` patterns block a change that breaks the decision.

The first records were written on 2026-12-18 from the technical specification (section 18), the
commit messages and the code. They record decisions that were already made. Where the repository
does not record a reason, the record says so.

## Index

- [[20261218-rust-engine-webassembly-in-the-browser-native-for-the-cli|DEC-20261218-rust-engine-webassembly-in-the-browser-native-for-the-cli]] - Rust engine, WebAssembly in the browser, native for the CLI
- [[20261218-pure-rust-computer-vision-dependencies|DEC-20261218-pure-rust-computer-vision-dependencies]] - Pure Rust computer vision dependencies
- [[20261218-local-first-operation-without-a-backend-hosted-on-github-pages|DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages]] - Local-first operation without a backend, hosted on GitHub Pages
- [[20261218-indexeddb-for-metadata-opfs-for-binary-files|DEC-20261218-indexeddb-for-metadata-opfs-for-binary-files]] - IndexedDB for metadata, OPFS for binary files
- [[20261218-recoverable-operation-journal-for-file-changes|DEC-20261218-recoverable-operation-journal-for-file-changes]] - Recoverable operation journal for file changes
- [[20261218-web-workers-for-engine-calls|DEC-20261218-web-workers-for-engine-calls]] - Web Workers for engine calls
- [[20261218-ocr-with-paddleocr-pp-ocrv5-on-rten|DEC-20261218-ocr-with-paddleocr-pp-ocrv5-on-rten]] - OCR with PaddleOCR PP-OCRv5 on rten
- [[20261218-separate-ocr-webassembly-module-and-ocr-worker|DEC-20261218-separate-ocr-webassembly-module-and-ocr-worker]] - Separate OCR WebAssembly module and OCR worker
- [[20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified|DEC-20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified]] - OCR models downloaded on demand from the same origin and verified
- [[20261218-pdf-writer-to-write-pdfs-lopdf-to-change-and-to-check-them|DEC-20261218-pdf-writer-to-write-pdfs-lopdf-to-change-and-to-check-them]] - pdf-writer to write PDFs, lopdf to change and to check them
- [[20261218-skrifa-and-subsetter-with-a-noto-sans-subset-for-the-pdf-text-layer|DEC-20261218-skrifa-and-subsetter-with-a-noto-sans-subset-for-the-pdf-text-layer]] - skrifa and subsetter with a Noto Sans subset for the PDF text layer
- [[20261218-claim-pdf-a-only-after-an-independent-validator-accepts-the-file|DEC-20261218-claim-pdf-a-only-after-an-independent-validator-accepts-the-file]] - Claim PDF/A only after an independent validator accepts the file
- [[20261218-baseline-and-simd128-wasm-builds-with-run-time-detection|DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection]] - Baseline and SIMD128 WASM builds with run-time detection
- [[20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges|DEC-20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges]] - Curved book pages corrected with a cylinder model from the page edges
- [[20261218-deterministic-rules-for-document-classification-and-receipt-extraction|DEC-20261218-deterministic-rules-for-document-classification-and-receipt-extraction]] - Deterministic rules for document classification and receipt extraction
- [[20261218-provider-agnostic-synchronization-over-the-backup-layout|DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout]] - Provider-agnostic synchronization over the backup layout
- [[20261218-full-text-search-as-an-inverted-index-in-indexeddb|DEC-20261218-full-text-search-as-an-inverted-index-in-indexeddb]] - Full-text search as an inverted index in IndexedDB
- [[20261218-non-destructive-image-editing|DEC-20261218-non-destructive-image-editing]] - Non-destructive image editing
- [[20261218-svelte-5-for-the-pwa|DEC-20261218-svelte-5-for-the-pwa]] - Svelte 5 for the PWA
- [[20261218-gherkin-features-as-the-executable-specification|DEC-20261218-gherkin-features-as-the-executable-specification]] - Gherkin features as the executable specification
- [[20261218-sync-targets-set-up-by-each-user-at-run-time|DEC-20261218-sync-targets-set-up-by-each-user-at-run-time]] - Sync targets set up by each user at run time
- [[20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker|DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker]] - Threaded WASM build, cross-origin isolated by the service worker
- [[20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines|DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines]] - Curved pages without visible edges corrected from their text lines
- [[20261219-real-photo-evaluation-with-public-datasets|DEC-20261219-real-photo-evaluation-with-public-datasets]] - Real-photo evaluation with public datasets
- [[20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone|DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone]] - Detect storage eviction and keep files whose metadata is gone
- [[20261219-no-ocr-fallback-engine-and-no-ml-document-detection|DEC-20261219-no-ocr-fallback-engine-and-no-ml-document-detection]] - No OCR fallback engine and no ML document detection
- [[20261219-independent-vision-models-with-a-classical-scanner-by-default|DEC-20261219-independent-vision-models-with-a-classical-scanner-by-default]] - Independent vision models with a classical scanner by default
- [[20261223-simd128-and-threaded-scanner-wasm-builds-without-a-baseline-build|DEC-20261223-simd128-and-threaded-scanner-wasm-builds-without-a-baseline-build]] - SIMD128 and threaded scanner WASM builds without a baseline build

## Adding a record

1. Run `criv decision new "<title>"`. It writes the draft `docs/decisions/YYYYMMDD-slug.md` with
   the ID `DEC-YYYYMMDD-slug`.
2. Write the Context, Decision and Consequences sections. Add `governs:` globs and `targets:`
   symbols for the code that the decision controls. Add a `policy:` pattern only for a rule that
   ast-grep can check.
3. Set `status: accepted`, then run `criv watch --once` and `criv check`.

Do not change an accepted record. Write a new record that names the old record in `supersedes:`.
