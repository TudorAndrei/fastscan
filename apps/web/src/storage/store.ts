import type { IDBPTransaction } from "idb";
import type { DocumentStore } from "../lib/contracts";
import { nameKey, normalizeTags, parseFolderName } from "../lib/organization";
import type {
  DocumentRecord,
  FolderRecord,
  NewPage,
  PageRecord,
  StorageEstimate,
} from "../lib/types";
import { exportBackup, importBackup } from "./backup";
import {
  LazyBlobStore,
  detectBlobStore,
  documentDir,
  pagePaths,
  revisionPaths,
  type BlobStore,
} from "./blobs";
import { checkStorageHealth, storageError } from "./health";
import { DEFAULT_DB_NAME, openFastscanDb, type FastscanDB, type FastscanDatabase } from "./db";
import { recoverJournal, type JournalEntry, type JournalOperation } from "./journal";
import {
  indexDocument,
  indexPage,
  rebuildIndex,
  searchIndex,
  unindexDocument,
  unindexPage,
} from "./search";
import { createReplica } from "./replica";

export interface DocumentStoreOptions {
  /** IndexedDB database name. Default "fastscan". */
  dbName?: string;
  /** Binary storage. Default: OPFS when it can write files, else IndexedDB. */
  blobs?: BlobStore;
}

type MetaStore = "documents" | "pages" | "folders" | "journal" | "search";
const META_STORES: MetaStore[] = ["documents", "pages", "folders", "journal", "search"];

export type MetaTx = IDBPTransaction<FastscanDB, MetaStore[], "readwrite">;

/**
 * Runs `fn` in one readwrite transaction over the metadata stores.
 * `fn` must only await IndexedDB requests of `tx`, or the transaction commits early.
 */
export async function inMetaTx<T>(
  db: FastscanDatabase,
  fn: (tx: MetaTx) => Promise<T>,
): Promise<T> {
  const tx = db.transaction(META_STORES, "readwrite");
  try {
    const result = await fn(tx);
    await tx.done;
    return result;
  } catch (error) {
    tx.done.catch(() => undefined);
    try {
      tx.abort();
    } catch {
      // The transaction already finished.
    }
    throw storageError(error);
  }
}

/** Gives StorageFullError for a write that fails because the storage quota is used up. */
class QuotaAwareBlobStore implements BlobStore {
  constructor(private readonly inner: BlobStore) {}

  async put(path: string, blob: Blob): Promise<void> {
    try {
      await this.inner.put(path, blob);
    } catch (error) {
      throw storageError(error);
    }
  }
  get(path: string): Promise<Blob> {
    return this.inner.get(path);
  }
  delete(path: string): Promise<void> {
    return this.inner.delete(path);
  }
  deletePrefix(prefix: string): Promise<void> {
    return this.inner.deletePrefix(prefix);
  }
  list(): Promise<string[]> {
    return this.inner.list();
  }
}

async function requireDocument(tx: MetaTx, id: string): Promise<DocumentRecord> {
  const document = await tx.objectStore("documents").get(id);
  if (document === undefined) throw new Error(`unknown document: ${id}`);
  return document;
}

async function requireFolder(tx: MetaTx, id: string): Promise<FolderRecord> {
  const folder = await tx.objectStore("folders").get(id);
  if (folder === undefined) throw new Error(`unknown folder: ${id}`);
  return folder;
}

/** Rejects a folder name that another folder already has (case does not matter). */
async function requireUniqueFolderName(tx: MetaTx, name: string, exceptId?: string): Promise<void> {
  const key = nameKey(name);
  const folders = await tx.objectStore("folders").getAll();
  if (folders.some((folder) => folder.id !== exceptId && nameKey(folder.name) === key)) {
    throw new Error(`a folder named "${name}" already exists`);
  }
}

function pageFiles(page: PageRecord): string[] {
  return [page.originalImagePath, page.processedImagePath, page.thumbnailPath];
}

async function requirePage(tx: MetaTx, id: string): Promise<PageRecord> {
  const page = await tx.objectStore("pages").get(id);
  if (page === undefined) throw new Error(`unknown page: ${id}`);
  return page;
}

/** Writes `position` of every page in `pageIds` to match its index. */
async function renumber(tx: MetaTx, pageIds: string[]): Promise<void> {
  const pages = tx.objectStore("pages");
  for (const [position, id] of pageIds.entries()) {
    const page = await pages.get(id);
    if (page !== undefined && page.position !== position) {
      await pages.put({ ...page, position });
    }
  }
}

export function createDocumentStore(options: DocumentStoreOptions = {}): DocumentStore {
  let rawDb: Promise<FastscanDatabase> | undefined;
  const openDb = (): Promise<FastscanDatabase> => {
    rawDb ??= openFastscanDb(options.dbName ?? DEFAULT_DB_NAME);
    return rawDb;
  };
  // The IndexedDB blob fallback uses the database before recovery has finished.
  const blobs = new QuotaAwareBlobStore(
    options.blobs ?? new LazyBlobStore(() => detectBlobStore(openDb())),
  );

  // Every operation waits for journal recovery, so it never sees a half-done change.
  let ready: Promise<FastscanDatabase> | undefined;
  const db = (): Promise<FastscanDatabase> => {
    ready ??= openDb().then(async (database) => {
      await recoverJournal(database, blobs);
      return database;
    });
    return ready;
  };

  /** Paths written but not yet committed; cleanupOrphans must not delete them. */
  const pending = new Set<string>();

  // Strictly increasing timestamps keep "most recently updated" ordering stable
  // when two mutations happen within the same millisecond.
  let lastStamp = 0;
  const now = (): Date => {
    lastStamp = Math.max(Date.now(), lastStamp + 1);
    return new Date(lastStamp);
  };

  async function writeBlobs(files: [path: string, blob: Blob][]): Promise<void> {
    for (const [path] of files) pending.add(path);
    try {
      // Do not remove any files until every pending write has finished.
      const writes = await Promise.allSettled(files.map(([path, blob]) => blobs.put(path, blob)));
      for (const result of writes) {
        if (result.status === "rejected") throw result.reason;
      }
    } catch (error) {
      await Promise.allSettled(files.map(([path]) => blobs.delete(path)));
      for (const [path] of files) pending.delete(path);
      throw error;
    }
  }

  function settle(files: [path: string, blob: Blob][]): void {
    for (const [path] of files) pending.delete(path);
  }

  /**
   * Runs an operation that changes or deletes existing files through the journal.
   * `apply` checks and writes the metadata; `operation` is stored for the record.
   */
  async function journaled<T>(
    operation: JournalOperation,
    files: [path: string, blob: Blob][],
    deletes: string[],
    apply: (tx: MetaTx) => Promise<T>,
  ): Promise<T> {
    const database = await db();
    const entry: JournalEntry = {
      ...operation,
      id: crypto.randomUUID(),
      createdAt: new Date().toISOString(),
      writes: files.map(([path]) => path),
      deletes,
      committed: false,
    };
    // 1. The entry exists before the first file change.
    try {
      await database.add("journal", entry);
    } catch (error) {
      throw storageError(error);
    }
    let result: T;
    try {
      // 2. New files only; nothing that metadata refers to changes yet.
      await writeBlobs(files);
      try {
        // 3. Metadata and the commit mark in one transaction.
        result = await inMetaTx(database, async (tx) => {
          const value = await apply(tx);
          await tx.objectStore("journal").put({ ...entry, committed: true });
          return value;
        });
      } finally {
        settle(files);
      }
    } catch (error) {
      // Roll back now; recovery at the next start does the same if this is interrupted.
      await Promise.allSettled(entry.writes.map((path) => blobs.delete(path)));
      await database.delete("journal", entry.id).catch(() => undefined);
      throw error;
    }
    // 4. The change is durable. A failure here leaves the entry for recovery.
    try {
      await Promise.all(deletes.map((path) => blobs.delete(path)));
      await database.delete("journal", entry.id);
    } catch {
      // Recovery at the next start deletes the remaining old files.
    }
    return result;
  }

  function newDocument(title: string): DocumentRecord {
    const stamp = now();
    return {
      id: crypto.randomUUID(),
      title: title.trim() || "Untitled",
      createdAt: stamp,
      updatedAt: stamp,
      pageIds: [],
      tags: [],
    };
  }

  async function addPages(
    target: { documentId: string } | { title: string },
    inputs: readonly [NewPage, ...NewPage[]],
  ): Promise<PageRecord[]> {
    const destination = "title" in target ? newDocument(target.title) : target.documentId;
    const documentId = typeof destination === "string" ? destination : destination.id;
    const fresh = typeof destination === "string" ? null : destination;
    const files: [string, Blob][] = [];
    const records = inputs.map(({ original, processed, thumbnail, ...params }): PageRecord => {
      const id = crypto.randomUUID();
      const paths = pagePaths(documentId, id);
      files.push(
        [paths.original, original],
        [paths.processed, processed],
        [paths.thumbnail, thumbnail],
      );
      return {
        ...params,
        id,
        documentId,
        position: 0,
        originalImagePath: paths.original,
        processedImagePath: paths.processed,
        thumbnailPath: paths.thumbnail,
      };
    });
    await writeBlobs(files);
    try {
      return await inMetaTx(await db(), async (tx) => {
        const document = fresh ?? (await requireDocument(tx, documentId));
        for (const page of records) {
          page.position = document.pageIds.length;
          document.pageIds.push(page.id);
          await tx.objectStore("pages").add(page);
        }
        document.updatedAt = now();
        await tx.objectStore("documents").put(document);
        if (fresh) await indexDocument(tx.objectStore("search"), document);
        return records;
      });
    } catch (error) {
      await Promise.allSettled(files.map(([path]) => blobs.delete(path)));
      throw error;
    } finally {
      settle(files);
    }
  }

  return {
    async listDocuments() {
      const documents = await (await db()).getAllFromIndex("documents", "updatedAt");
      return documents.reverse();
    },

    async getDocument(id) {
      return (await db()).get("documents", id);
    },

    async getPages(documentId) {
      const pages = await (await db()).getAllFromIndex("pages", "documentId", documentId);
      return pages.sort((a, b) => a.position - b.position);
    },

    async createDocument(title) {
      const document = newDocument(title);
      await inMetaTx(await db(), async (tx) => {
        await tx.objectStore("documents").add(document);
        await indexDocument(tx.objectStore("search"), document);
      });
      return document;
    },

    async renameDocument(id, title) {
      const trimmed = title.trim();
      if (trimmed === "") throw new Error("document title must not be empty");
      await inMetaTx(await db(), async (tx) => {
        const document = await requireDocument(tx, id);
        const renamed = { ...document, title: trimmed, updatedAt: now() };
        await tx.objectStore("documents").put(renamed);
        await indexDocument(tx.objectStore("search"), renamed);
      });
    },

    async deleteDocument(id) {
      const database = await db();
      if ((await database.get("documents", id)) === undefined)
        throw new Error(`unknown document: ${id}`);
      const files = (await database.getAllFromIndex("pages", "documentId", id)).flatMap(pageFiles);
      await journaled(
        { kind: "deleteDocument", metadata: { documentId: id } },
        [],
        files,
        async (tx) => {
          await requireDocument(tx, id);
          const pages = tx.objectStore("pages");
          const pageIds = await pages.index("documentId").getAllKeys(id);
          for (const pageId of pageIds) await pages.delete(pageId);
          await tx.objectStore("documents").delete(id);
          await unindexDocument(tx.objectStore("search"), id);
        },
      );
      // Files outside the page records, such as exports. Orphan cleanup also finds them.
      await blobs.deletePrefix(documentDir(id)).catch(() => undefined);
    },

    async addPage(documentId, page) {
      return (await addPages({ documentId }, [page]))[0]!;
    },

    addPages,

    async updatePage(pageId, update) {
      const current = await (await db()).get("pages", pageId);
      if (current === undefined) throw new Error(`unknown page: ${pageId}`);
      // New paths: the old files stay valid until the metadata points to the new ones.
      const paths = revisionPaths(current.documentId, pageId, crypto.randomUUID());
      const record: PageRecord = {
        ...current,
        processedImagePath: paths.processed,
        thumbnailPath: paths.thumbnail,
        width: update.width,
        height: update.height,
        corners: update.corners,
        rotation: update.rotation,
        enhancement: update.enhancement,
        ...(update.aspect ? { aspect: update.aspect } : {}),
        engineVersion: update.engineVersion,
      };
      // The update states the correction; absent means off, so an old setting does not linger.
      if (update.dewarp) record.dewarp = update.dewarp;
      else delete record.dewarp;
      // The recognized text belongs to the old image.
      delete record.ocr;
      const replaced = [current.processedImagePath, current.thumbnailPath];
      return journaled(
        { kind: "replacePage", metadata: { page: record, replacedPaths: replaced } },
        [
          [paths.processed, update.processed],
          [paths.thumbnail, update.thumbnail],
        ],
        replaced,
        async (tx) => {
          const page = await requirePage(tx, pageId);
          if (
            page.processedImagePath !== current.processedImagePath ||
            page.thumbnailPath !== current.thumbnailPath
          ) {
            throw new Error(`page changed during the update: ${pageId}`);
          }
          const document = await requireDocument(tx, page.documentId);
          const stored: PageRecord = { ...record, position: page.position };
          await tx.objectStore("pages").put(stored);
          await unindexPage(tx.objectStore("search"), stored);
          await tx.objectStore("documents").put({ ...document, updatedAt: now() });
          return stored;
        },
      );
    },

    async setPageOcr(pageId, ocr, processedImagePath) {
      return inMetaTx(await db(), async (tx) => {
        const page = await tx.objectStore("pages").get(pageId);
        if (page === undefined || page.processedImagePath !== processedImagePath) return false;
        // Derived data: the document's updatedAt (library order) does not change.
        const stored = { ...page, ocr };
        await tx.objectStore("pages").put(stored);
        await indexPage(tx.objectStore("search"), stored);
        return true;
      });
    },

    async setDocumentType(documentId, type) {
      await inMetaTx(await db(), async (tx) => {
        const document = await requireDocument(tx, documentId);
        const {
          documentType: _type,
          documentTypeSource: _source,
          documentTypeConfidence: _confidence,
          ...rest
        } = document;
        await tx.objectStore("documents").put({
          ...rest,
          ...(type === null ? {} : { documentType: type, documentTypeSource: "user" as const }),
          updatedAt: now(),
        });
      });
    },

    async applyAnalysis(documentId, { classification, receipt }) {
      return inMetaTx(await db(), async (tx) => {
        const document = await tx.objectStore("documents").get(documentId);
        if (document === undefined) return undefined;
        // Derived data: the document's updatedAt (library order) does not change.
        const next: DocumentRecord = { ...document };
        if (classification && document.documentTypeSource !== "user") {
          next.documentType = classification.documentType;
          next.documentTypeSource = "auto";
          next.documentTypeConfidence = classification.confidence;
        }
        if (receipt !== undefined && document.receiptSource !== "user") {
          delete next.receipt;
          delete next.receiptSource;
          if (receipt !== null) {
            next.receipt = receipt;
            next.receiptSource = "auto";
          }
        }
        await tx.objectStore("documents").put(next);
        return next;
      });
    },

    async setReceipt(documentId, receipt) {
      await inMetaTx(await db(), async (tx) => {
        const document = await requireDocument(tx, documentId);
        const { receipt: _receipt, receiptSource: _source, ...rest } = document;
        await tx.objectStore("documents").put({
          ...rest,
          ...(receipt === null ? {} : { receipt, receiptSource: "user" as const }),
          updatedAt: now(),
        });
      });
    },

    async deletePage(pageId) {
      const current = await (await db()).get("pages", pageId);
      if (current === undefined) throw new Error(`unknown page: ${pageId}`);
      await journaled(
        { kind: "deletePage", metadata: { pageId } },
        [],
        pageFiles(current),
        async (tx) => {
          const page = await requirePage(tx, pageId);
          const document = await requireDocument(tx, page.documentId);
          const pageIds = document.pageIds.filter((id) => id !== pageId);
          await tx.objectStore("pages").delete(pageId);
          await unindexPage(tx.objectStore("search"), page);
          await tx.objectStore("documents").put({ ...document, pageIds, updatedAt: now() });
          await renumber(tx, pageIds);
        },
      );
    },

    async movePage(pageId, index) {
      if (!Number.isInteger(index)) throw new Error(`invalid page index: ${index}`);
      await inMetaTx(await db(), async (tx) => {
        const page = await requirePage(tx, pageId);
        const document = await requireDocument(tx, page.documentId);
        const pageIds = document.pageIds.filter((id) => id !== pageId);
        const target = Math.min(Math.max(index, 0), pageIds.length);
        pageIds.splice(target, 0, pageId);
        await tx.objectStore("documents").put({ ...document, pageIds, updatedAt: now() });
        await renumber(tx, pageIds);
      });
    },

    async listFolders() {
      const folders = await (await db()).getAll("folders");
      return folders.sort((a, b) => a.name.localeCompare(b.name));
    },

    async createFolder(name) {
      const parsed = parseFolderName(name);
      return inMetaTx(await db(), async (tx) => {
        await requireUniqueFolderName(tx, parsed);
        const folder: FolderRecord = {
          id: crypto.randomUUID(),
          name: parsed,
          createdAt: new Date(),
        };
        await tx.objectStore("folders").add(folder);
        return folder;
      });
    },

    async renameFolder(id, name) {
      const parsed = parseFolderName(name);
      await inMetaTx(await db(), async (tx) => {
        const folder = await requireFolder(tx, id);
        await requireUniqueFolderName(tx, parsed, id);
        await tx.objectStore("folders").put({ ...folder, name: parsed });
      });
    },

    async deleteFolder(id) {
      await inMetaTx(await db(), async (tx) => {
        await requireFolder(tx, id);
        const documents = tx.objectStore("documents");
        // The documents stay; they move out of the folder.
        for (const document of await documents.index("folderId").getAll(id)) {
          const { folderId: _folderId, ...rest } = document;
          await documents.put({ ...rest, updatedAt: now() });
        }
        await tx.objectStore("folders").delete(id);
      });
    },

    async moveToFolder(documentId, folderId) {
      await inMetaTx(await db(), async (tx) => {
        const document = await requireDocument(tx, documentId);
        if (folderId !== null) await requireFolder(tx, folderId);
        const { folderId: _folderId, ...rest } = document;
        await tx.objectStore("documents").put({
          ...rest,
          ...(folderId === null ? {} : { folderId }),
          updatedAt: now(),
        });
      });
    },

    async setTags(documentId, tags) {
      const normalized = normalizeTags(tags);
      await inMetaTx(await db(), async (tx) => {
        const document = await requireDocument(tx, documentId);
        const tagged = { ...document, tags: normalized, updatedAt: now() };
        await tx.objectStore("documents").put(tagged);
        await indexDocument(tx.objectStore("search"), tagged);
      });
      return normalized;
    },

    async listTags() {
      const database = await db();
      const tags = new Set<string>();
      // A "nextunique" cursor fails with "Unable to open cursor" in iOS Safari 26.5, so the
      // cursor visits every key and the set removes the duplicates.
      let cursor = await database.transaction("documents").store.index("tags").openKeyCursor();
      while (cursor) {
        tags.add(cursor.key);
        cursor = await cursor.continue();
      }
      return [...tags].sort((a, b) => a.localeCompare(b));
    },

    async search(query) {
      const database = await db();
      return searchIndex(database, query, () => {
        // An entry without a record: make the index again from the records.
        void inMetaTx(database, rebuildIndex).catch((error: unknown) => {
          console.warn("Could not rebuild the search index", error);
        });
      });
    },

    async rebuildSearchIndex() {
      return inMetaTx(await db(), rebuildIndex);
    },

    async exportBackup(info) {
      return exportBackup({ db: await db(), blobs }, info);
    },

    async importBackup(archive, importOptions) {
      return importBackup({ db: await db(), blobs, pending }, archive, importOptions);
    },

    syncReplica(makeThumbnail) {
      // A later local change must get a newer `updatedAt` than a synchronized version.
      const observe = (stamp: Date) => {
        lastStamp = Math.max(lastStamp, stamp.getTime());
      };
      return createReplica({ db, blobs, pending, now, observe, journaled, makeThumbnail });
    },

    async readBlob(path) {
      return blobs.get(path);
    },

    async cleanupOrphans() {
      const database = await db();
      const referenced = new Set<string>();
      for (const page of await database.getAll("pages")) {
        referenced.add(page.originalImagePath);
        referenced.add(page.processedImagePath);
        referenced.add(page.thumbnailPath);
      }
      const orphans = (await blobs.list()).filter(
        (path) => !referenced.has(path) && !pending.has(path),
      );
      await Promise.all(orphans.map((path) => blobs.delete(path)));
      return orphans.length;
    },

    async checkHealth() {
      const database = await db();
      const [documents, pages, files] = await Promise.all([
        database.getAll("documents"),
        database.getAll("pages"),
        blobs.list(),
      ]);
      return checkStorageHealth(documents, pages, files);
    },

    async estimate(): Promise<StorageEstimate> {
      const storage = typeof navigator === "undefined" ? undefined : navigator.storage;
      if (storage === undefined) return { usage: 0, quota: 0, persisted: false };
      const [estimate, persisted] = await Promise.all([
        typeof storage.estimate === "function" ? storage.estimate() : Promise.resolve(undefined),
        typeof storage.persisted === "function" ? storage.persisted() : Promise.resolve(false),
      ]);
      return { usage: estimate?.usage ?? 0, quota: estimate?.quota ?? 0, persisted };
    },

    async requestPersistence() {
      const storage = typeof navigator === "undefined" ? undefined : navigator.storage;
      if (storage === undefined || typeof storage.persist !== "function") return false;
      return storage.persist();
    },
  };
}
