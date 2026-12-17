import { openDB, type DBSchema, type IDBPDatabase } from "idb";
import type { DocumentRecord, PageRecord } from "../lib/types";

export const DEFAULT_DB_NAME = "fastscan";
export const DB_VERSION = 1;

export interface FastscanDB extends DBSchema {
  documents: {
    key: string;
    value: DocumentRecord;
    indexes: { updatedAt: string };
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

/**
 * Opens the metadata database. Migrations are additive: each case upgrades
 * from one version to the next and falls through to the newer steps.
 */
export function openFastscanDb(name: string = DEFAULT_DB_NAME): Promise<FastscanDatabase> {
  return openDB<FastscanDB>(name, DB_VERSION, {
    upgrade(db, oldVersion) {
      switch (oldVersion) {
        case 0: {
          const documents = db.createObjectStore("documents", { keyPath: "id" });
          documents.createIndex("updatedAt", "updatedAt");
          const pages = db.createObjectStore("pages", { keyPath: "id" });
          pages.createIndex("documentId", "documentId");
          db.createObjectStore("blobs");
        }
        // Add `case 1:` here for version 2, and so on. No break between cases.
      }
    },
  });
}
