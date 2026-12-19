---
id: DEC-20261218-recoverable-operation-journal-for-file-changes
kind: decision
title: Recoverable operation journal for file changes
status: accepted
date: 2026-12-18
governs:
  - apps/web/src/storage/journal.ts
  - apps/web/src/storage/store.ts
targets:
  symbols:
    - 'apps/web/src/storage/journal.ts#fn:recoverJournal'
    - 'apps/web/src/storage/store.ts#fn:journaled'
    - 'apps/web/src/storage/blobs.ts#fn:revisionPaths'
---

# Recoverable operation journal for file changes

## Context

Reprocessing a page, deleting a page, deleting a document and replacing a document from sync
change metadata in IndexedDB and files in OPFS. The two stores do not share transactions. The
browser can stop the app at any step (tab closed, crash, power loss).

## Decision

These operations go through a journal stored in IndexedDB. Each entry has `writes` (new files),
`deletes` (old files), the metadata to apply, and a `committed` flag.

1. Store the entry before the first file change.
2. Write the new files. They always have new paths (for example `processed-{revision}.jpg`), so
   no file that metadata refers to changes.
3. In one transaction, apply the metadata and mark the entry committed.
4. Delete the old files, then remove the entry.
5. At start-up, before any other storage operation: an entry that is not committed rolls back
   (delete `writes`); a committed entry rolls forward (delete `deletes`). An entry whose files
   cannot be deleted stays for the next start.

The entry is marked committed in the same transaction as the metadata, and before the old files
are deleted. Thus the flag always tells which set of files the stored metadata refers to. If old
files were deleted first and the app stopped before the metadata commit, the metadata would refer
to files that no longer exist, and recovery could not repair it.

## Consequences

- After any interruption, start-up recovery leaves exactly the files that the metadata refers to.
  Unit tests interrupt each operation at each step and check this.
- An error that is not an interruption (for example a full disk) rolls back at once.
- Schema version 3 added the `journal` store. Sync added the kind `replaceDocument`.
- Reprocessed files need revision suffixes in their paths.

## Alternatives considered

- Overwrite files in place: an interruption could leave metadata that refers to a half-written or
  changed file. Not recorded as evaluated in detail.

## Sources

Technical specification section 13.2; `apps/web/src/storage/journal.ts`; commit `48c6846`.
