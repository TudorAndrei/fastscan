import { openDB, type DBSchema, type IDBPDatabase } from "idb";
import type { DocumentRecord, PageRecord } from "../lib/types";

export const DEFAULT_DB_NAME = "fastscan";
export const DB_VERSION = 2;

export interface FastscanDB extends DBSchema {
  documents: {
    key: string;
    value: DocumentRecord;
    indexes: { updatedAt: Date };
  };
  pages: {
    key: string;
    value: PageRecord;
    indexes: { documentId: string };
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
        // Add `case 2:` here for version 3, and so on. No break between cases.
      }
    },
  });
}
