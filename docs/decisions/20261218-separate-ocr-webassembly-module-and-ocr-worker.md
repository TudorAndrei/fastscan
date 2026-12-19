---
id: DEC-20261218-separate-ocr-webassembly-module-and-ocr-worker
kind: decision
title: Separate OCR WebAssembly module and OCR worker
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-ocr-wasm/src/**/*.rs'
  - apps/web/src/workers/ocr.worker.ts
  - 'apps/web/src/ocr/**/*.ts'
  - mise.toml
targets:
  symbols:
    - 'crates/scanner-ocr-wasm/src/lib.rs#type:OcrEngine'
    - 'apps/web/src/workers/ocr.worker.ts#fn:getEngine'
---

# Separate OCR WebAssembly module and OCR worker

## Context

The OCR code (rten and the PP-OCRv5 pipeline) adds to the WASM size, and recognition of one page
takes seconds. Live detection must stay fast, and users who do not turn on text recognition
should not download the OCR code.

## Decision

- `scanner-ocr-wasm` is a second `wasm-bindgen` crate. It exposes `OcrEngine` to the browser: it
  loads the verified model bytes and recognizes text in an encoded page with the decoder limits.
- The app runs it in its own OCR worker, separate from the scanner worker. The worker loads the
  module only when OCR is on.
- The OCR module is built with WASM SIMD128 only (`mise.toml` task `build-wasm-ocr`). Inference is
  about ten times faster (2.2 s instead of 26.8 s for a 1200 × 1600 photo in Node.js) and the
  module is smaller. Every browser in the support matrix (spec section 2.3) runs SIMD128.

## Consequences

- The scanner module stays small, and a long recognition job does not block live detection.
- A browser without SIMD128 cannot run OCR. The scanner module keeps a baseline build ([[20261218-baseline-and-simd128-wasm-builds-with-run-time-detection|DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection]]).
- A job for a replaced or deleted page is cancelled by terminating the OCR worker.

## Alternatives considered

- OCR in the scanner module and worker: rejected for size and for blocking detection.
- A baseline (non-SIMD) OCR build: not built, because of the measured speed difference.

## Sources

Technical specification sections 3 and 8; `crates/scanner-ocr-wasm`; `mise.toml` task
`build-wasm-ocr`; commits `bd93314`, `6f41f8a`, `3e01025`.
