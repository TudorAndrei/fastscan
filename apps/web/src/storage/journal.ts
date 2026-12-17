// Recoverable operation journal (spec section 13.2).
//
// IndexedDB and OPFS do not share transactions. An operation that changes or
// deletes existing files runs in these steps:
//
// 1. Store the entry before the first file change.
// 2. Write the new files (`writes`). They always have new paths.
// 3. In one transaction, apply the metadata and mark the entry committed.
// 4. Delete the old files (`deletes`), then remove the entry.
//
// At start-up, `recoverJournal` finishes each remaining entry: a pending entry
// rolls back (delete `writes`), a committed entry rolls forward (delete `deletes`).

import type { PageRecord } from "../lib/types";
import type { BlobStore } from "./blobs";
import type { FastscanDatabase } from "./db";

export type JournalKind = "replacePage" | "deletePage" | "deleteDocument" | "replaceDocument";

/** Metadata that the final transaction applies, by operation kind. */
export type JournalOperation =
  | { kind: "replacePage"; metadata: { page: PageRecord; replacedPaths: string[] } }
  | { kind: "deletePage"; metadata: { pageId: string } }
  | { kind: "deleteDocument"; metadata: { documentId: string } }
  /** A synchronized document replaces the stored version with the remote one (spec section 13.4). */
  | { kind: "replaceDocument"; metadata: { documentId: string } };

export type JournalEntry = JournalOperation & {
  /** Operation id. */
  id: string;
  /** ISO 8601. */
  createdAt: string;
  /** Files that the operation writes; deleted on rollback. */
  writes: string[];
  /** Files that the operation deletes; deleted on roll-forward. */
  deletes: string[];
  /** True once the metadata transaction has committed. */
  committed: boolean;
};

function isStringArray(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((item) => typeof item === "string");
}

/** The file lists of a stored entry, or undefined when the entry is damaged. */
function parseFiles(
  value: unknown,
): { writes: string[]; deletes: string[]; committed: boolean } | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const raw = value as Record<string, unknown>;
  if (
    !isStringArray(raw.writes) ||
    !isStringArray(raw.deletes) ||
    typeof raw.committed !== "boolean"
  ) {
    return undefined;
  }
  return { writes: raw.writes, deletes: raw.deletes, committed: raw.committed };
}

/**
 * Finishes the operations that an interruption left in the journal.
 * Never rejects because of a file error: an entry whose files could not be
 * deleted stays for the next start. Returns how many entries it read.
 */
export async function recoverJournal(db: FastscanDatabase, blobs: BlobStore): Promise<number> {
  const keys = await db.getAllKeys("journal");
  for (const key of keys) {
    const files = parseFiles(await db.get("journal", key));
    if (files) {
      const paths = files.committed ? files.deletes : files.writes;
      const results = await Promise.allSettled(paths.map((path) => blobs.delete(path)));
      // Keep the entry so that the next start tries again.
      if (results.some((result) => result.status === "rejected")) continue;
    }
    // A damaged entry cannot say which files are safe to delete; orphan cleanup handles them.
    await db.delete("journal", key);
  }
  return keys.length;
}
