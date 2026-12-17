import type { IDBPTransaction } from "idb";
import type { DocumentStore } from "../lib/contracts";
import type { DocumentRecord, PageRecord, StorageEstimate } from "../lib/types";
import {
  LazyBlobStore,
  detectBlobStore,
  documentDir,
  pageDir,
  pagePaths,
  type BlobStore,
} from "./blobs";
import { DEFAULT_DB_NAME, openFastscanDb, type FastscanDB, type FastscanDatabase } from "./db";

export interface DocumentStoreOptions {
  /** IndexedDB database name. Default "fastscan". */
  dbName?: string;
  /** Binary storage. Default: OPFS when it can write files, else IndexedDB. */
  blobs?: BlobStore;
}

type MetaTx = IDBPTransaction<FastscanDB, ["documents", "pages"], "readwrite">;

/**
 * Runs `fn` in one readwrite transaction over documents and pages.
 * `fn` must only await IndexedDB requests of `tx`, or the transaction commits early.
 */
async function inMetaTx<T>(db: FastscanDatabase, fn: (tx: MetaTx) => Promise<T>): Promise<T> {
  const tx = db.transaction(["documents", "pages"], "readwrite");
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
    throw error;
  }
}

async function requireDocument(tx: MetaTx, id: string): Promise<DocumentRecord> {
  const document = await tx.objectStore("documents").get(id);
  if (document === undefined) throw new Error(`unknown document: ${id}`);
  return document;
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
  let dbPromise: Promise<FastscanDatabase> | undefined;
  const db = (): Promise<FastscanDatabase> => {
    dbPromise ??= openFastscanDb(options.dbName ?? DEFAULT_DB_NAME);
    return dbPromise;
  };
  const blobs = options.blobs ?? new LazyBlobStore(() => detectBlobStore(db()));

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
      await Promise.all(files.map(([path, blob]) => blobs.put(path, blob)));
    } catch (error) {
      await Promise.allSettled(files.map(([path]) => blobs.delete(path)));
      for (const [path] of files) pending.delete(path);
      throw error;
    }
  }

  function settle(files: [path: string, blob: Blob][]): void {
    for (const [path] of files) pending.delete(path);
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
      const trimmed = title.trim();
      const stamp = now();
      const document: DocumentRecord = {
        id: crypto.randomUUID(),
        title: trimmed === "" ? "Untitled" : trimmed,
        createdAt: stamp,
        updatedAt: stamp,
        pageIds: [],
        tags: [],
      };
      await (await db()).add("documents", document);
      return document;
    },

    async renameDocument(id, title) {
      const trimmed = title.trim();
      if (trimmed === "") throw new Error("document title must not be empty");
      await inMetaTx(await db(), async (tx) => {
        const document = await requireDocument(tx, id);
        await tx.objectStore("documents").put({ ...document, title: trimmed, updatedAt: now() });
      });
    },

    async deleteDocument(id) {
      await inMetaTx(await db(), async (tx) => {
        await requireDocument(tx, id);
        const pages = tx.objectStore("pages");
        const pageIds = await pages.index("documentId").getAllKeys(id);
        for (const pageId of pageIds) await pages.delete(pageId);
        await tx.objectStore("documents").delete(id);
      });
      await blobs.deletePrefix(documentDir(id));
    },

    async addPage(documentId, page) {
      const pageId = crypto.randomUUID();
      const paths = pagePaths(documentId, pageId);
      const files: [string, Blob][] = [
        [paths.original, page.original],
        [paths.processed, page.processed],
        [paths.thumbnail, page.thumbnail],
      ];
      await writeBlobs(files);
      try {
        return await inMetaTx(await db(), async (tx) => {
          const document = await requireDocument(tx, documentId);
          const record: PageRecord = {
            id: pageId,
            documentId,
            position: document.pageIds.length,
            originalImagePath: paths.original,
            processedImagePath: paths.processed,
            thumbnailPath: paths.thumbnail,
            width: page.width,
            height: page.height,
            corners: page.corners,
            rotation: page.rotation,
            enhancement: page.enhancement,
            engineVersion: page.engineVersion,
          };
          await tx.objectStore("pages").add(record);
          await tx.objectStore("documents").put({
            ...document,
            pageIds: [...document.pageIds, pageId],
            updatedAt: now(),
          });
          return record;
        });
      } catch (error) {
        await blobs.deletePrefix(pageDir(documentId, pageId)).catch(() => undefined);
        throw error;
      } finally {
        settle(files);
      }
    },

    async updatePage(pageId, update) {
      const current = await (await db()).get("pages", pageId);
      if (current === undefined) throw new Error(`unknown page: ${pageId}`);
      // Same paths: the new files replace the old ones in place.
      const files: [string, Blob][] = [
        [current.processedImagePath, update.processed],
        [current.thumbnailPath, update.thumbnail],
      ];
      await writeBlobs(files);
      try {
        return await inMetaTx(await db(), async (tx) => {
          const page = await requirePage(tx, pageId);
          const document = await requireDocument(tx, page.documentId);
          const record: PageRecord = {
            ...page,
            width: update.width,
            height: update.height,
            corners: update.corners,
            rotation: update.rotation,
            enhancement: update.enhancement,
            engineVersion: update.engineVersion,
          };
          // The text belongs to the old image.
          delete record.ocr;
          await tx.objectStore("pages").put(record);
          await tx.objectStore("documents").put({ ...document, updatedAt: now() });
          return record;
        });
      } finally {
        settle(files);
      }
    },

    async setPageOcr(pageId, ocr, processedImagePath) {
      return inMetaTx(await db(), async (tx) => {
        const page = await tx.objectStore("pages").get(pageId);
        if (page === undefined || page.processedImagePath !== processedImagePath) return false;
        // Derived data: the document's updatedAt (library order) does not change.
        await tx.objectStore("pages").put({ ...page, ocr });
        return true;
      });
    },

    async deletePage(pageId) {
      const page = await inMetaTx(await db(), async (tx) => {
        const page = await requirePage(tx, pageId);
        const document = await requireDocument(tx, page.documentId);
        const pageIds = document.pageIds.filter((id) => id !== pageId);
        await tx.objectStore("pages").delete(pageId);
        await tx.objectStore("documents").put({ ...document, pageIds, updatedAt: now() });
        await renumber(tx, pageIds);
        return page;
      });
      await blobs.deletePrefix(pageDir(page.documentId, page.id));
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
