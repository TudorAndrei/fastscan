# 0026. Detect storage eviction and keep files whose metadata is gone

- Status: Accepted
- Spec list: none
- Sources: spec sections 13.2 and 19.1; `apps/web/src/storage/health.ts`;
  `apps/web/src/storage/store.ts`; `apps/web/src/App.svelte`;
  `apps/web/features/storage.feature`; `apps/web/tests/storage-health.test.ts`

## Context

A browser can delete the storage of a site that is not persistent when the device is low on
space. The app keeps metadata in IndexedDB and files in OPFS (ADR 0004). These are separate
systems, so a browser can delete one and keep the other, or delete single files. Before this
record, the app did not see a loss. The start-up clean-up deleted every file that no metadata
referred to, so a lost IndexedDB also caused the loss of the files that stayed in OPFS.

A write can also fail because the quota is used up. The journal (ADR 0005) rolled back such a
write, but the user saw the browser's error text.

## Decision

- At start-up, before the orphan clean-up, the app compares the metadata with the stored files
  (`checkStorageHealth`). It finds two states:
  - `filesMissing`: pages refer to files that are not stored.
  - `metadataMissing`: no document is stored, but files of documents are.
- In both states the app shows a message with an "Open settings" action. Settings shows
  "Stored files: Missing", tells the user to restore a backup, and, when the storage is not
  persistent, to select "Keep data on this device".
- In the `metadataMissing` state the start-up clean-up does not run. The files stay until the
  user restores a backup or selects "Clean up unused files". The app does not try to make
  documents again from files without metadata: the corners, filters and order of the pages are
  in the metadata only.
- A quota error from IndexedDB or OPFS becomes `StorageFullError` with a message for the user.
  The write rolls back as before. A backup import that stops after some documents rejects with
  `PartialImportError`, which says how many documents it restored, and does not say that
  nothing changed.
- The app does not ask for persistent storage without a user action. Firefox shows a prompt for
  `navigator.storage.persist()`; a prompt at start-up, before the user has stored anything,
  would be noise. The request stays a button in Settings.

## Consequences

- A user whose browser deleted data learns it at the next start, and is told how to recover.
- In the `metadataMissing` state the orphaned files use storage until the user acts.
- The check reads all page records and lists all stored files at each start. With 1,000 pages
  this is one `getAll` and one directory walk; the start-up clean-up already did the same.
- A browser that deletes both IndexedDB and OPFS leaves nothing to compare. The app then looks
  like a new installation; only a backup or sync can restore the data.

## Alternatives considered

- A marker file in OPFS and a marker record in IndexedDB, to detect the loss of either store
  even when both are empty. Rejected: when both are empty, there is nothing to recover, and the
  comparison of records and files finds every other case.
- Make documents again from orphaned files. Rejected: without metadata the app knows neither the
  corners nor the page order, and the processed file alone is not a complete page.
- Ask for persistent storage at the first start. Rejected: see the decision.
