import { openDB, type DBSchema, type IDBPDatabase } from "idb";
import type { DocumentRecord, FolderRecord, PageRecord } from "../lib/types";
import type { JournalEntry } from "./journal";
import { rebuildIndex, type SearchEntry } from "./search";

export const DEFAULT_DB_NAME = "fastscan";
export const DB_VERSION = 4;

export interface FastscanDB extends DBSchema {
  documents: {
    key: string;
    value: DocumentRecord;
    indexes: { updatedAt: Date; folderId: string; tags: string };
  };
  pages: {
    key: string;
    value: PageRecord;
    indexes: { documentId: string };
  };
  folders: {
    key: string;
    value: FolderRecord;
  };
  /** Operations that change or delete existing files (section 13.2). */
  journal: {
    key: string;
    value: JournalEntry;
  };
  /** Full-text search index (derived from documents and pages; see search.ts). */
  search: {
    key: [documentId: string, pageId: string];
    value: SearchEntry;
    indexes: { terms: string };
  };
  /** Binary fallback when OPFS is unavailable, keyed by relative path. */
  blobs: {
    key: string;
    value: Blob;
  };
}

export type FastscanDatabase = IDBPDatabase<FastscanDB>;

/** Reads a stored timestamp. A value that is not a valid date becomes the epoch, so it sorts last. */
function toDate(value: unknown): Date {
  const date = value instanceof Date ? value : new Date(typeof value === "string" ? value : 0);
  return Number.isNaN(date.getTime()) ? new Date(0) : date;
}

/**
 * Opens the metadata database. Migrations are additive: each case upgrades
 * from one version to the next and falls through to the newer steps.
 */
export function openFastscanDb(name: string = DEFAULT_DB_NAME): Promise<FastscanDatabase> {
  return openDB<FastscanDB>(name, DB_VERSION, {
    async upgrade(db, oldVersion, _newVersion, transaction) {
      switch (oldVersion) {
        case 0: {
          const documents = db.createObjectStore("documents", { keyPath: "id" });
          documents.createIndex("updatedAt", "updatedAt");
          const pages = db.createObjectStore("pages", { keyPath: "id" });
          pages.createIndex("documentId", "documentId");
          db.createObjectStore("blobs");
        }
        // falls through
        case 1: {
          // Version 2 stores timestamps as Date values instead of ISO 8601 strings.
          let cursor = await transaction.objectStore("documents").openCursor();
          while (cursor) {
            const legacy = cursor.value as { createdAt: unknown; updatedAt: unknown };
            await cursor.update({
              ...cursor.value,
              createdAt: toDate(legacy.createdAt),
              updatedAt: toDate(legacy.updatedAt),
            });
            cursor = await cursor.continue();
          }
        }
        // falls through
        case 2: {
          // Version 3 adds folders, tags and the operation journal.
          db.createObjectStore("folders", { keyPath: "id" });
          db.createObjectStore("journal", { keyPath: "id" });
          const documents = transaction.objectStore("documents");
          documents.createIndex("folderId", "folderId");
          documents.createIndex("tags", "tags", { multiEntry: true });
          // Older records may lack `tags` or hold values that are not strings.
          let cursor = await documents.openCursor();
          while (cursor) {
            const legacy = cursor.value as { tags?: unknown; folderId?: unknown };
            const { folderId: _folderId, ...rest } = cursor.value;
            await cursor.update({
              ...rest,
              tags: Array.isArray(legacy.tags)
                ? legacy.tags.filter((tag): tag is string => typeof tag === "string")
                : [],
              ...(typeof legacy.folderId === "string" ? { folderId: legacy.folderId } : {}),
            });
            cursor = await cursor.continue();
          }
        }
        // falls through
        case 3: {
          // Version 4 adds the full-text search index and indexes the stored records.
          const search = db.createObjectStore("search", { keyPath: ["documentId", "pageId"] });
          search.createIndex("terms", "terms", { multiEntry: true });
          await rebuildIndex(transaction);
        }
        // Add `case 4:` here for version 5, and so on. No break between cases.
      }
    },
  });
}
