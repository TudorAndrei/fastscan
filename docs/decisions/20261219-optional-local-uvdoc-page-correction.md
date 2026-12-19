---
id: DEC-20261219-optional-local-uvdoc-page-correction
kind: decision
title: Optional local UVDoc page correction
status: accepted
date: 2026-12-19
governs:
  - crates/scanner-geometry/src/uvdoc.rs
  - crates/scanner-ocr-wasm/src/uvdoc.rs
  - apps/web/src/uvdoc/model.ts
  - apps/web/src/components/PageEditor.svelte
---

# Optional local UVDoc page correction

## Context

A crumpled page can bend in more than one direction. The geometric book
correction assumes a much simpler surface. The [UVDoc evaluation](../../models/vision/uvdoc/README.md)
shows that a learned grid can recover these shapes on synthetic pages.
The model is 31.6 MB and needs a separate inference step.

## Decision

Keep the existing geometric tools available offline. Let the user import a
verified UVDoc model and apply it to a selected crop. Run inference in a
separate worker on request. Reuse the OCR WebAssembly runtime without loading
the OCR models. Keep UVDoc weights out of the web bundle and backups.

Store the normalized sampling grid with the page. Validate its size, range
and local orientation. Combine its coordinates with the perspective transform
to sample the original photo once. Apply rotation and filters after this step.
Use separate grids for the two pages of a book. A different crop requires a
new prediction.

## Consequences

The user can stop inference, compare the result and undo the correction.
A saved page can be rendered after model removal. Each correction adds 2,790
coordinates to page metadata. Earlier clients that only support named
correction modes cannot restore backups containing a grid. The checks reject
folded cells but cannot establish that the model preserved all text.
