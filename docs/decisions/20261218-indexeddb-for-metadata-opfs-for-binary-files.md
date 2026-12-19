---
id: DEC-20261218-indexeddb-for-metadata-opfs-for-binary-files
kind: decision
title: 'IndexedDB for metadata, OPFS for binary files'
status: accepted
date: 2026-12-18
governs:
  - apps/web/src/storage/db.ts
  - apps/web/src/storage/blobs.ts
  - apps/web/src/storage/store.ts
targets:
  symbols:
    - 'apps/web/src/storage/db.ts#fn:openFastscanDb'
    - 'apps/web/src/storage/blobs.ts#type:OpfsBlobStore'
    - 'apps/web/src/storage/blobs.ts#type:IdbBlobStore'
    - 'apps/web/src/storage/blobs.ts#fn:detectBlobStore'
    - 'apps/web/src/storage/store.ts#fn:orphans'
---

# IndexedDB for metadata, OPFS for binary files

## Context

The app stores documents, pages, folders, tags, OCR results and search data, and large binary
files: original photos, processed pages, thumbnails, PDFs and OCR models.

## Decision

- Structured metadata goes into IndexedDB, through the `idb` wrapper. Each metadata change is one
  IndexedDB transaction. Schema migrations are additive and run in order in the `upgrade`
  handler.
- Binary files go into the Origin Private File System (OPFS). When OPFS is not available, binary
  files go into an IndexedDB object store.
- A new page writes its files first and its metadata last, so an interruption leaves only
  orphaned files, which a clean-up pass deletes.

## Consequences

- Large files do not pass through IndexedDB transactions and can be read as files.
- IndexedDB and OPFS do not share transactions. Operations that change or delete existing files
  need the operation journal ([[20261218-recoverable-operation-journal-for-file-changes|DEC-20261218-recoverable-operation-journal-for-file-changes]]).
- The IndexedDB fallback lists only document files, as OPFS does, so orphan clean-up keeps the
  model files.

## Alternatives considered

- Only IndexedDB for everything: kept only as the fallback when OPFS is not available.

## Sources

Technical specification section 13; `apps/web/src/storage/`.
