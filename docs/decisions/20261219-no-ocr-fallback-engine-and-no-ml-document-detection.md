---
id: DEC-20261219-no-ocr-fallback-engine-and-no-ml-document-detection
kind: decision
title: No OCR fallback engine and no ML document detection
status: accepted
date: 2026-12-19
governs:
  - 'crates/scanner-ocr/src/**/*.rs'
  - 'crates/scanner-vision/src/detect.rs'
---

# No OCR fallback engine and no ML document detection

## Context

Two planned items stayed open after Phase 5:

- [[20261218-ocr-with-paddleocr-pp-ocrv5-on-rten|DEC-20261218-ocr-with-paddleocr-pp-ocrv5-on-rten]]
  kept Tesseract compiled to WASM as the fallback engine, for use if PP-OCRv5 does not meet the
  quality requirements.
- The Phase 5 roadmap listed ML document detection: a neural network that finds the page corners.
  The reason was that the classical detector took pale desks for the page (mean page-frame IoU
  0.31 on SmartDoc).

New measurements (spec section 16.3):

- Receipt OCR with PP-OCRv5 has a CER of 0.068 on the photo and 0.161 on the scanned page.
- The classical detector with color planes has a mean page-frame IoU of 0.935 on 2,555 SmartDoc
  frames. 88.9 % of the frames have an IoU of 0.9 or more.

## Decision

- PaddleOCR PP-OCRv5 on rten is the only OCR engine. Do not add Tesseract or another fallback
  engine. The `OcrEngine` trait stays backend-agnostic.
- Page detection stays classical computer vision in `scanner-vision`. Do not add an ML detection
  model.
- This decision replaces only the fallback item of
  [[20261218-ocr-with-paddleocr-pp-ocrv5-on-rten|DEC-20261218-ocr-with-paddleocr-pp-ocrv5-on-rten]].
  The rest of that decision stays active.

## Consequences

- Phase 5 is done. The spec has no OCR fallback row and no ML detection item.
- The app downloads one model set only.
- Clutter (SmartDoc background 5, IoU 0.65) stays the weak part of detection. Fix it in the
  classical detector. Make a new decision if a model becomes necessary.
