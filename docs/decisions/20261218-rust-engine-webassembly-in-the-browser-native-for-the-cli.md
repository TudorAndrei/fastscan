---
id: DEC-20261218-rust-engine-webassembly-in-the-browser-native-for-the-cli
kind: decision
title: 'Rust engine, WebAssembly in the browser, native for the CLI'
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-core/src/**/*.rs'
  - 'crates/scanner-vision/src/**/*.rs'
  - 'crates/scanner-geometry/src/**/*.rs'
  - 'crates/scanner-quality/src/**/*.rs'
  - 'crates/scanner-enhance/src/**/*.rs'
  - 'crates/scanner-codecs/src/**/*.rs'
  - 'crates/scanner-ocr/src/**/*.rs'
  - 'crates/scanner-ocr-paddle/src/**/*.rs'
  - 'crates/scanner-pdf/src/**/*.rs'
  - 'crates/scanner-extract/src/**/*.rs'
  - 'crates/scanner-engine/src/**/*.rs'
  - 'crates/scanner-cli/src/**/*.rs'
  - Cargo.toml
policy:
  patterns:
    - id: no-browser-bindings-in-engine
      language: rust
      rule: |
        kind: identifier
        regex: '^(wasm_bindgen|wasm_bindgen_rayon|js_sys|web_sys)$'
      message: Only scanner-wasm and scanner-ocr-wasm use browser bindings; the engine crates stay platform-independent.
targets:
  symbols:
    - 'crates/scanner-engine/src/engine.rs#type:ScannerEngine'
    - 'crates/scanner-engine/src/engine.rs#type:ScanOptions'
    - 'crates/scanner-wasm/src/lib.rs#type:Scanner'
    - 'crates/scanner-ocr-wasm/src/lib.rs#type:OcrEngine'
    - 'crates/scanner-cli/src/main.rs#type:Cli'
---

# Rust engine, WebAssembly in the browser, native for the CLI

## Context

fastscan is a PWA. It must process photos of documents on the user's device, in the browser. The
processing must be testable without a browser, and developers need a tool that runs the same
processing from the command line for tests, benchmarks and evaluation.

## Decision

- Rust is the language of the engine: detection, geometry, quality, enhancement, codecs, OCR, PDF
  and extraction.
- The engine is a Cargo workspace of platform-independent crates (`scanner-core`,
  `scanner-vision`, `scanner-geometry`, `scanner-quality`, `scanner-enhance`, `scanner-codecs`,
  `scanner-ocr`, `scanner-ocr-paddle`, `scanner-pdf`, `scanner-extract`, `scanner-engine`).
- The browser runs the engine as WebAssembly (`wasm32-unknown-unknown`). Only `scanner-wasm`
  depends on browser bindings (`wasm-bindgen`). Since the OCR decision ([[20261218-separate-ocr-webassembly-module-and-ocr-worker|DEC-20261218-separate-ocr-webassembly-module-and-ocr-worker]]), a second binding
  crate, `scanner-ocr-wasm`, exists for the OCR module only. The engine crates do not use
  `wasm_bindgen`, `js_sys` or `web_sys`, as
  [[match:DEC-20261218-rust-engine-webassembly-in-the-browser-native-for-the-cli/no-browser-bindings-in-engine]] requires.
- The CLI (`scanner-cli`, binary `fastscan`) uses the same crates natively. It is a tool for
  development, tests, benchmarks and evaluation. It is not a product of its own.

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

- A JavaScript or TypeScript engine: not recorded as evaluated in the repository.
- OpenCV (C++) compiled to WASM: rejected, see [[20261218-pure-rust-computer-vision-dependencies|DEC-20261218-pure-rust-computer-vision-dependencies]].

## Sources

Technical specification sections 3, 5.1 and 11.
