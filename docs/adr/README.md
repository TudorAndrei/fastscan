# Architecture decision records

Each file records one decision: the context, the decision, its status, the consequences and the
alternatives considered. The records were written on 2026-12-18 from the technical specification
(section 18), the commit messages and the code. They record decisions that were already made; the
dates of the commits are in the sources of each record. Where the repository does not record a
reason, the record says so.

| ADR | Decision | Status | Spec list |
| --- | -------- | ------ | --------- |
| [0001](0001-rust-engine-wasm-and-native.md) | Rust engine, WebAssembly in the browser, native for the CLI | Accepted | ADR-001, ADR-002, ADR-004, ADR-013 |
| [0002](0002-pure-rust-dependencies.md) | Pure Rust computer vision dependencies | Accepted | ADR-003 |
| [0003](0003-local-first-no-backend.md) | Local-first operation without a backend, hosted on GitHub Pages | Accepted | ADR-011, ADR-016 |
| [0004](0004-indexeddb-metadata-opfs-blobs.md) | IndexedDB for metadata, OPFS for binary files | Accepted | ADR-007, ADR-008 |
| [0005](0005-operation-journal.md) | Recoverable operation journal for file changes | Accepted | — |
| [0006](0006-web-workers.md) | Web Workers for engine calls | Accepted | ADR-005 |
| [0007](0007-ocr-paddleocr-on-rten.md) | OCR with PaddleOCR PP-OCRv5 on rten | Accepted | ADR-010 |
| [0008](0008-separate-ocr-module-and-worker.md) | Separate OCR WebAssembly module and OCR worker | Accepted | — |
| [0009](0009-ocr-model-delivery.md) | OCR models downloaded on demand from the same origin and verified | Accepted | ADR-012 |
| [0010](0010-pdf-libraries.md) | pdf-writer to write PDFs, lopdf to change and to check them | Accepted | — |
| [0011](0011-text-layer-font.md) | skrifa and subsetter with a Noto Sans subset for the PDF text layer | Accepted | — |
| [0012](0012-pdfa-claims.md) | Claim PDF/A only after an independent validator accepts the file | Accepted | — |
| [0013](0013-wasm-build-variants.md) | Baseline and SIMD128 WASM builds; threaded build deferred | Accepted; deferral superseded by 0023 | ADR-006, ADR-014 |
| [0014](0014-curved-page-cylinder-model.md) | Curved book pages corrected with a cylinder model from the page edges | Accepted; extended by 0024 | — |
| [0015](0015-rule-based-classification.md) | Deterministic rules for classification and receipt extraction | Accepted | — |
| [0016](0016-provider-agnostic-sync.md) | Provider-agnostic synchronization over the backup layout | Accepted; build settings superseded by 0022 | — |
| [0017](0017-full-text-search-index.md) | Full-text search as an inverted index in IndexedDB | Accepted | — |
| [0018](0018-no-digital-signatures.md) | Digital signatures are out of scope | Accepted | — |
| [0019](0019-non-destructive-editing.md) | Non-destructive image editing | Accepted | ADR-009 |
| [0020](0020-svelte-pwa.md) | Svelte 5 for the PWA | Accepted | ADR-015 |
| [0021](0021-gherkin-executable-specification.md) | Gherkin features as the executable specification | Accepted | ADR-017 |
| [0022](0022-runtime-sync-settings.md) | Sync targets set up by each user at run time | Accepted | — |
| [0023](0023-threaded-wasm-build.md) | Threaded WASM build, cross-origin isolated by the service worker | Accepted | ADR-006, ADR-014 |
| [0024](0024-curved-page-text-lines.md) | Curved pages without visible edges corrected from their text lines | Accepted | — |
| [0025](0025-real-photo-evaluation.md) | Real-photo evaluation with public datasets | Accepted | — |
| [0026](0026-storage-eviction-handling.md) | Detect storage eviction and keep files whose metadata is gone | Accepted | — |

"Spec list" gives the IDs of the earlier list in section 18 of the specification that each record
covers.

## Adding a record

Copy the format of an existing record:

```markdown
# NNNN. Title

- Status: Proposed | Accepted | Deprecated | Superseded by NNNN
- Spec list: ADR-0xx (if any)
- Sources: spec sections, files, commits

## Context
## Decision
## Consequences
## Alternatives considered
```

Use the next free number. Do not change the decision of an accepted record; write a new record
that supersedes it, and set the old record's status to "Superseded by NNNN".
