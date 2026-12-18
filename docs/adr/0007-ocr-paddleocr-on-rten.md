# 0007. OCR with PaddleOCR PP-OCRv5 on rten

- Status: Accepted
- Spec list: ADR-010
- Sources: spec sections 8, 8.1, 8.2 and 19; `crates/scanner-ocr`, `crates/scanner-ocr-paddle`;
  commits `988ad15`, `839708f`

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

## Consequences

- The Latin dictionary has every letter of the six languages (verified).
- Measured on rendered text (Arial, 40 px, one line per language): character error rate 1.1 %.
  The errors are dropped ț letters. Evaluation on real photos (CER and WER) is still planned, and
  the spec lists OCR accuracy on real photos and the ț gap as a high risk.
- Lines are cropped as axis-aligned boxes, so the input must be the rectified page.
- The models are not in git; see ADR 0009.

## Alternatives considered

- ocrs with its default models (the plan before this decision): rejected because the recognition
  alphabet of its default model is ASCII only (`DEFAULT_ALPHABET` in ocrs 0.14.0), so it cannot
  read the required diacritics. The model card of the default weights
  (<https://huggingface.co/robertknight/ocrs>) gives the licence CC-BY-SA-4.0, which is harder to
  ship with an MIT OR Apache-2.0 app than the Apache-2.0 PP-OCRv5 weights.
- Tesseract compiled to WASM: kept as the planned fallback (spec section 8.2) if PP-OCRv5 does not
  meet the language or quality requirements. It would be an independent module behind the same
  trait. Not implemented.
