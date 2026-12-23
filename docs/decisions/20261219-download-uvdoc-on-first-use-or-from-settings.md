---
id: DEC-20261219-download-uvdoc-on-first-use-or-from-settings
kind: decision
title: Download UVDoc on first use or from Settings
status: accepted
date: 2026-12-19
supersedes:
  - DEC-20261219-optional-local-uvdoc-page-correction
governs:
  - crates/scanner-geometry/src/uvdoc.rs
  - crates/scanner-ocr-wasm/src/uvdoc.rs
  - apps/web/src/uvdoc/model.ts
  - apps/web/src/components/PageEditor.svelte
  - apps/web/src/editor/flattening.svelte.ts
  - apps/web/src/screens/SettingsScreen.svelte
  - apps/web/vite.config.ts
---

# Download UVDoc on first use or from Settings

## Context

A crumpled page can bend in more than one direction. The geometric book
correction assumes a much simpler surface. The [UVDoc evaluation](../../models/vision/uvdoc/README.md)
shows that a learned grid can recover these shapes on synthetic pages.
The model is 31.6 MB. Manual import required each user to obtain a specific
ONNX export. The deployment can prepare this file once and serve it alongside
the OCR downloads.

## Decision

[Build the ONNX file](../../models/vision/uvdoc/prepare_web.py) from the pinned upstream code and checkpoint. Include
the upstream license with the model. Embed the export digest in the app.

Keep the existing geometric tools available offline. Serve a verified UVDoc
export from the app origin. Download it on the first request to flatten a
crop or from Settings. Check its size and SHA-256 digest before storage and
inference. Settings also caches the shared WebAssembly runtime for offline
use. Run inference in a separate worker without loading OCR models. Keep
UVDoc weights out of the app shell and backups.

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
