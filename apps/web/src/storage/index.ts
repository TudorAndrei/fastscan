import type { DocumentStore } from "../lib/contracts";
import { createDocumentStore } from "./store";

export { createDocumentStore, type DocumentStoreOptions } from "./store";
export { IdbBlobStore, OpfsBlobStore, type BlobStore } from "./blobs";
export { openFastscanDb } from "./db";
export type { PageHit, SearchHit } from "./search";

/** App-wide store. The database opens on first use. */
export const documentStore: DocumentStore = createDocumentStore();
export { BACKUP_EXTENSION, BACKUP_LIMITS, PartialImportError, backupFileName } from "./backup";
export { StorageFullError, isQuotaExceeded } from "./health";
