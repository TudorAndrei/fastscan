---
id: DEC-20261218-non-destructive-image-editing
kind: decision
title: Non-destructive image editing
status: accepted
date: 2026-12-18
governs:
  - apps/web/src/lib/page.ts
  - apps/web/src/lib/types.ts
targets:
  symbols:
    - 'apps/web/src/storage/blobs.ts#fn:revisionPaths'
    - 'crates/scanner-engine/src/engine.rs#type:ScanOptions'
---

# Non-destructive image editing

## Context

Users adjust corners, rotation and filters after capture, and may want to export a page again at
full quality.

## Decision

An edit never overwrites the original photo. Each page stores the original photo, the corners,
the page size, the rotation, the enhancement parameters, the curved page setting, the processed
image and the engine version.

## Consequences

- The app can process a page again from the original without quality loss, for example for a PNG
  export or after an engine update.
- Storage holds the original and the processed image for each page.
- Reprocessing writes new files with new paths through the operation journal ([[20261218-recoverable-operation-journal-for-file-changes|DEC-20261218-recoverable-operation-journal-for-file-changes]]).

## Alternatives considered

- Store only the processed image: smaller, but every edit would lose quality. Not recorded as
  evaluated in detail.

## Sources

Technical specification sections 7.2 and 13.1; commits `8ea55b4`, `c0214f0`, `22ea2b5`.
