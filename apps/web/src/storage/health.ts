// Storage eviction detection and quota errors (spec section 13.2).
//
// The browser can delete an origin's storage under storage pressure when it is not persistent.
// IndexedDB (metadata) and OPFS (files) are separate systems, so a browser can lose one and keep
// the other, or delete single files. The health check compares the two sides.

import type { DocumentRecord, PageRecord, StorageHealth } from "../lib/types";

/** A write failed because the browser's storage quota for this site is used up. */
export class StorageFullError extends Error {
  override readonly name = "StorageFullError";

  constructor(options?: { cause?: unknown }) {
    super(
      "The storage on this device is full. Nothing was saved. Delete documents or free space on the device, then try again.",
      options,
    );
  }
}

/** True for the quota errors of IndexedDB, OPFS and the Storage API in each browser. */
export function isQuotaExceeded(error: unknown): boolean {
  if (error instanceof StorageFullError) return true;
  if (typeof error !== "object" || error === null) return false;
  const { name, code } = error as { name?: unknown; code?: unknown };
  // Chromium and WebKit: "QuotaExceededError" (legacy code 22); Firefox: NS_ERROR_DOM_QUOTA_REACHED.
  return name === "QuotaExceededError" || name === "NS_ERROR_DOM_QUOTA_REACHED" || code === 22;
}

/** Gives a StorageFullError for a quota error, else the error itself. */
export function storageError(error: unknown): unknown {
  return isQuotaExceeded(error) && !(error instanceof StorageFullError)
    ? new StorageFullError({ cause: error })
    : error;
}

/** The document id of a stored file path `documents/{id}/...`, if it has one. */
function documentIdOf(path: string): string | undefined {
  const [root, id] = path.split("/");
  return root === "documents" && id !== undefined && id !== "" ? id : undefined;
}

/**
 * Compares the metadata with the stored files.
 *
 * - `filesMissing`: pages refer to files that are not stored. The browser deleted files, or all
 *   of OPFS while IndexedDB stayed.
 * - `metadataMissing`: no document is stored, but files of documents are. The browser deleted
 *   IndexedDB while OPFS stayed. The files are kept so that nothing is lost before the user
 *   decides; the app cannot show them without their metadata.
 */
export function checkStorageHealth(
  documents: readonly DocumentRecord[],
  pages: readonly PageRecord[],
  files: readonly string[],
): StorageHealth {
  const stored = new Set(files);
  if (documents.length === 0) {
    const orphaned = new Set(files.flatMap((path) => documentIdOf(path) ?? []));
    return orphaned.size === 0
      ? { state: "ok" }
      : { state: "metadataMissing", documents: orphaned.size, files: files.length };
  }
  const titles = new Map(documents.map((document) => [document.id, document.title]));
  const affected = new Map<string, string>();
  let missingFiles = 0;
  for (const page of pages) {
    for (const path of [page.originalImagePath, page.processedImagePath, page.thumbnailPath]) {
      if (stored.has(path)) continue;
      missingFiles += 1;
      affected.set(page.documentId, titles.get(page.documentId) ?? "Untitled");
    }
  }
  return missingFiles === 0
    ? { state: "ok" }
    : {
        state: "filesMissing",
        documents: [...affected].map(([id, title]) => ({ id, title })),
        missingFiles,
      };
}
