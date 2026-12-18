# 0001. Rust engine, WebAssembly in the browser, native for the CLI

- Status: Accepted
- Spec list: ADR-001, ADR-002, ADR-004, ADR-013
- Sources: spec sections 3, 5.1, 11 and 19

## Context

fastscan must process photos of documents on the user's device, in a browser and on the command
line. The same results are necessary on both, and the processing must be testable without a
browser. The spec describes fastscan as "a portable Rust document processing SDK with a PWA as its
first consumer", not as a web app that happens to use WASM.

## Decision

- Rust is the language of the engine: detection, geometry, quality, enhancement, codecs, OCR, PDF
  and extraction.
- The engine is a Cargo workspace of platform-independent crates (`scanner-core`,
  `scanner-vision`, `scanner-geometry`, `scanner-quality`, `scanner-enhance`, `scanner-codecs`,
  `scanner-ocr`, `scanner-ocr-paddle`, `scanner-pdf`, `scanner-extract`, `scanner-engine`).
- The browser runs the engine as WebAssembly (`wasm32-unknown-unknown`). Only `scanner-wasm`
  depends on browser bindings (`wasm-bindgen`). Since the OCR decision (ADR 0008), a second
  binding crate, `scanner-ocr-wasm`, exists for the OCR module only.
- The CLI (`scanner-cli`, binary `fastscan`) uses the same crates natively. It is also the tool for
  tests, benchmarks and SDK use.

## Consequences

- Engine code is tested natively with cargo-nextest, proptest, Criterion and Cucumber, and the
  bindings are tested as WASM in Node.js with wasm-bindgen-test.
- Browser APIs (camera, storage, workers) stay in the TypeScript app. The engine has no knowledge
  of them.
- Native builds can use features that WASM cannot, for example the optional `parallel` feature
  (rayon), which the CLI turns on.
- Options and results cross the WASM boundary as plain objects with camelCase keys. A key
  mismatch is silently ignored by serde defaults; commit `65fe456` fixed one such bug in `Limits`.

## Alternatives considered

- A JavaScript or TypeScript engine: not recorded as evaluated in the repo.
- OpenCV (C++) compiled to WASM: rejected, see ADR 0002.
