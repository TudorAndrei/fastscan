// Persistent synchronization state (spec section 13.4).
//
// It lives in its own IndexedDB database ("fastscan-sync"), so the document database schema
// does not change. The state is the "base" of a three-way comparison: what this device and the
// remote agreed on at the last sync of each document.

import { openDB, type DBSchema, type IDBPDatabase } from "idb";

export interface DocumentBase {
  id: string;
  /** Local `updatedAt` (milliseconds) of the version that was last in sync. */
  localUpdatedAt: number;
  /** Remote manifest etag of the version that was last in sync. */
  manifestEtag: string;
}

/** What this device last wrote or read at a remote path. Lets an upload resume and skip files. */
export interface FileState {
  path: string;
  sha256: string;
  etag: string;
  /** For a tombstone: its deletion time, so the engine reads each tombstone once. */
  deletedAt?: number;
}

export interface FolderBase {
  /** Etag of `folders.json` at the last sync; null when it did not exist. */
  etag: string | null;
  /** Folder id to name. */
  folders: Record<string, string>;
}

export type ConflictKind =
  /** Both devices changed the document; the local version is kept as a copy. */
  | "edited"
  /** Another device deleted the document, but it changed here; it is kept. */
  | "deletedRemotely"
  /** This device deleted the document, but it changed on another device; it is restored. */
  | "deletedLocally";

export interface SyncConflict {
  id: string;
  kind: ConflictKind;
  documentId: string;
  /** The local copy that keeps this device's version ("edited" only). */
  copyId?: string;
  title: string;
  /** The remote manifest etag that caused the conflict; a retry does not copy again. */
  remoteEtag: string;
  /** The local `updatedAt` (milliseconds) at the conflict; with `remoteEtag`, it prevents a second copy. */
  localUpdatedAt: number;
  detectedAt: string;
}

export interface SyncState {
  listBases(): Promise<DocumentBase[]>;
  putBase(base: DocumentBase): Promise<void>;
  deleteBase(id: string): Promise<void>;
  getFile(path: string): Promise<FileState | undefined>;
  putFile(file: FileState): Promise<void>;
  deleteFile(path: string): Promise<void>;
  getFolders(): Promise<FolderBase | undefined>;
  putFolders(base: FolderBase): Promise<void>;
  listConflicts(): Promise<SyncConflict[]>;
  addConflict(conflict: SyncConflict): Promise<void>;
  removeConflict(id: string): Promise<void>;
  getLastSync(): Promise<Date | undefined>;
  setLastSync(date: Date): Promise<void>;
  /** Forgets everything, for example after the user disconnects. */
  clear(): Promise<void>;
}

/** State in memory, for tests. */
export function memorySyncState(): SyncState {
  const bases = new Map<string, DocumentBase>();
  const files = new Map<string, FileState>();
  const conflicts = new Map<string, SyncConflict>();
  let folders: FolderBase | undefined;
  let lastSync: Date | undefined;
  return {
    listBases: async () => [...bases.values()],
    putBase: async (base) => void bases.set(base.id, { ...base }),
    deleteBase: async (id) => void bases.delete(id),
    getFile: async (path) => files.get(path),
    putFile: async (file) => void files.set(file.path, { ...file }),
    deleteFile: async (path) => void files.delete(path),
    getFolders: async () => folders,
    putFolders: async (base) => void (folders = structuredClone(base)),
    listConflicts: async () => [...conflicts.values()],
    addConflict: async (conflict) => void conflicts.set(conflict.id, { ...conflict }),
    removeConflict: async (id) => void conflicts.delete(id),
    getLastSync: async () => lastSync,
    setLastSync: async (date) => void (lastSync = date),
    clear: async () => {
      bases.clear();
      files.clear();
      conflicts.clear();
      folders = undefined;
      lastSync = undefined;
    },
  };
}

export const SYNC_DB_NAME = "fastscan-sync";
const SYNC_DB_VERSION = 1;

interface SyncDB extends DBSchema {
  bases: { key: string; value: DocumentBase };
  files: { key: string; value: FileState };
  conflicts: { key: string; value: SyncConflict };
  /** Small values: folder base, last sync time, connection. */
  meta: { key: string; value: unknown };
}

export type SyncDatabase = IDBPDatabase<SyncDB>;

export function openSyncDb(name: string = SYNC_DB_NAME): Promise<SyncDatabase> {
  return openDB<SyncDB>(name, SYNC_DB_VERSION, {
    upgrade(db, oldVersion) {
      switch (oldVersion) {
        case 0:
          db.createObjectStore("bases", { keyPath: "id" });
          db.createObjectStore("files", { keyPath: "path" });
          db.createObjectStore("conflicts", { keyPath: "id" });
          db.createObjectStore("meta");
        // Add `case 1:` here for version 2. No break between cases.
      }
    },
  });
}

function isFolderBase(value: unknown): value is FolderBase {
  if (typeof value !== "object" || value === null) return false;
  const raw = value as Record<string, unknown>;
  return (
    (raw.etag === null || typeof raw.etag === "string") &&
    typeof raw.folders === "object" &&
    raw.folders !== null
  );
}

export function idbSyncState(database: Promise<SyncDatabase>): SyncState {
  return {
    listBases: async () => (await database).getAll("bases"),
    putBase: async (base) => void (await (await database).put("bases", base)),
    deleteBase: async (id) => (await database).delete("bases", id),
    getFile: async (path) => (await database).get("files", path),
    putFile: async (file) => void (await (await database).put("files", file)),
    deleteFile: async (path) => (await database).delete("files", path),
    async getFolders() {
      const value = await (await database).get("meta", "folders");
      return isFolderBase(value) ? value : undefined;
    },
    putFolders: async (base) => void (await (await database).put("meta", base, "folders")),
    listConflicts: async () => (await database).getAll("conflicts"),
    addConflict: async (conflict) => void (await (await database).put("conflicts", conflict)),
    removeConflict: async (id) => (await database).delete("conflicts", id),
    async getLastSync() {
      const value = await (await database).get("meta", "lastSync");
      return value instanceof Date ? value : undefined;
    },
    setLastSync: async (date) => void (await (await database).put("meta", date, "lastSync")),
    async clear() {
      const db = await database;
      const tx = db.transaction(["bases", "files", "conflicts", "meta"], "readwrite");
      await Promise.all([
        tx.objectStore("bases").clear(),
        tx.objectStore("files").clear(),
        tx.objectStore("conflicts").clear(),
        tx.objectStore("meta").delete("folders"),
        tx.objectStore("meta").delete("lastSync"),
        tx.done,
      ]);
    },
  };
}
