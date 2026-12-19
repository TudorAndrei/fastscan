---
id: DEC-20261219-independent-vision-models-with-a-classical-scanner-by-default
kind: decision
title: Independent vision models with a classical scanner by default
status: accepted
date: 2026-12-19
supersedes:
  - DEC-20261219-no-ocr-fallback-engine-and-no-ml-document-detection
governs:
  - 'crates/scanner-ocr/src/**/*.rs'
  - 'crates/scanner-vision/src/detect.rs'
  - 'crates/scanner-vision/src/refine.rs'
  - 'crates/scanner-eval/examples/scene.rs'
---

# Independent vision models with a classical scanner by default

## Context

The earlier decision kept all page detection classical. The detector can select a stack
of paper or a cable on a cluttered desk. A single scale can also lose receipt lines.
We want to test learned page masks without a new download for every scanner user.

## Decision

Keep the classical detector in the web app and CLI. Retry uncertain still photos at a
smaller scale before full-resolution refinement. Keep live preview at one scale.

Permit independent vision models in offline experiments. Train from generated data or
attributed datasets. Keep the weights out of the web bundle. Evaluate the mask on held-out
documents and measure the resulting crop separately. Test the runtime cost on phones
before selecting a model for the app.

Keep PaddleOCR PP-OCRv5 on rten as the only OCR engine. The OCR trait remains independent
of the backend.

## Consequences

The [model recipes](../../models/vision/README.md) require a separate training environment.
The Rust experiment uses the existing rten runtime as a development dependency. Neither
the browser nor the scanner CLI needs Python. The [comparison](../research/scanner-vision.md)
describes the source of each measurement and the limits of the experiments.
