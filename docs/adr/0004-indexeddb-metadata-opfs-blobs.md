# 0004. IndexedDB for metadata, OPFS for binary files

- Status: Accepted
- Spec list: ADR-007, ADR-008
- Sources: spec section 13; `apps/web/src/storage/`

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
  need the operation journal (ADR 0005).
- The IndexedDB fallback lists only document files, as OPFS does, so orphan clean-up keeps the
  model files.

## Alternatives considered

- Only IndexedDB for everything: kept only as the fallback when OPFS is not available.
