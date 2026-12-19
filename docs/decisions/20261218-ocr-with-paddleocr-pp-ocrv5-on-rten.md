---
id: DEC-20261218-ocr-with-paddleocr-pp-ocrv5-on-rten
kind: decision
title: OCR with PaddleOCR PP-OCRv5 on rten
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-ocr/src/**/*.rs'
  - 'crates/scanner-ocr-paddle/src/**/*.rs'
targets:
  symbols:
    - 'crates/scanner-ocr/src/lib.rs#type:OcrResult'
    - 'crates/scanner-ocr/src/lib.rs#type:CancellationToken'
    - 'crates/scanner-ocr/src/lib.rs#type:Language'
    - 'crates/scanner-ocr-paddle/src/lib.rs#type:PaddleOcrEngine'
    - 'crates/scanner-ocr-paddle/src/recognition.rs#fn:romanian_commas'
---

# OCR with PaddleOCR PP-OCRv5 on rten

## Context

OCR must run offline on the device, in the browser and in the CLI. It must give bounding boxes,
reading order, incremental multi-page processing and cancellation. The first languages are
English, Romanian, German, French, Spanish and Italian, so the recognizer must read diacritics
such as ă, â, î, ș and ț.

## Decision

- `scanner-ocr` defines a backend-agnostic `OcrEngine` trait, the result types and a cancellation
  token.
- `scanner-ocr-paddle` implements it with the PaddleOCR PP-OCRv5 models
  `PP-OCRv5_mobile_det` (detection) and `latin_PP-OCRv5_mobile_rec` (recognition, 836-character
  Latin dictionary), Apache-2.0, on the pure Rust `rten` runtime, which loads the ONNX files
  directly.
- When Romanian is selected, the engine replaces the cedilla forms ş and ţ with ș and ț.
- fastscan uses the PaddleOCR models as they are. The project does not plan an OCR accuracy
  evaluation of its own.

## Consequences

- The Latin dictionary has every letter of the six languages (verified).
- Measured on rendered text (Arial, 40 px, one line per language): character error rate 1.1 %.
  The errors are dropped ț letters.
- Lines are cropped as axis-aligned boxes, so the input must be the rectified page.
- The models are not in git; see [[20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified|DEC-20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified]].

## Alternatives considered

- ocrs with its default models (the plan before this decision): rejected because the recognition
  alphabet of its default model is ASCII only (`DEFAULT_ALPHABET` in ocrs 0.14.0), so it cannot
  read the required diacritics. The model card of the default weights
  (<https://huggingface.co/robertknight/ocrs>) gives the licence CC-BY-SA-4.0, which is harder to
  ship with an MIT OR Apache-2.0 app than the Apache-2.0 PP-OCRv5 weights.
- Tesseract compiled to WASM: kept as the planned fallback (spec section 8.2) if PP-OCRv5 does not
  meet the language or quality requirements. It would be an independent module behind the same
  trait. Not implemented.

## Sources

Technical specification sections 8, 8.1 and 8.2; `crates/scanner-ocr`, `crates/scanner-ocr-paddle`;
commits `988ad15`, `839708f`.
