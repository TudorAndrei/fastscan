---
id: DEC-20261219-local-capture-quality-scoring-and-editable-book-spreads
kind: decision
title: Local capture quality scoring and editable book spreads
status: accepted
date: 2026-12-19
supersedes:
  - DEC-20261219-independent-vision-models-with-a-classical-scanner-by-default
governs:
  - 'crates/scanner-ocr/src/**/*.rs'
  - 'crates/scanner-vision/src/detect.rs'
  - 'crates/scanner-vision/src/refine.rs'
  - 'crates/scanner-eval/examples/scene.rs'
  - 'crates/scanner-quality/src/capture.rs'
  - 'crates/scanner-wasm/src/lib.rs'
  - 'apps/web/src/components/PageEditor.svelte'
  - 'apps/web/src/editor/outlines.svelte.ts'
---

# Local capture quality scoring and editable book spreads

## Context

A book can fill the camera frame. In the [video test](../research/scanner-public-research.md),
the requirement for a complete outline blocked automatic capture before the quality check.
A single image can contain two pages with a common binding.

## Decision

Use local motion and image quality checks for capture. Allow a small model trained on
generated samples to score capture quality in Rust. Keep page detection geometric.
Keep the second scale for uncertain still photos and a single scale for live outlines.
Use the full image for review when a reliable outline is missing.

Let the user request two pages. Estimate the binding, show both outlines and allow
the user to correct them. Save both pages in one metadata transaction. Keep each page
independently editable and queue text recognition after the transaction succeeds.

Keep other experimental vision models outside the web bundle. Use independent data
and code. Keep PaddleOCR PP-OCRv5 on rten as the only OCR engine.

## Consequences

The scanner runs offline without a new model download. Camera tests must cover
duplicate pages, movement and incomplete outlines. Two saved pages use more storage
because each retains a copy of the original. A proposed split requires user review.
