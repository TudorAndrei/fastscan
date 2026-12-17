// LocalReplica on the document store (spec section 13.4). Every change keeps the storage rules
// of section 13.2: new files have new paths, metadata changes in one transaction, and a change
// that replaces or deletes existing files goes through the operation journal.

import { nameKey } from "../lib/organization";
import type { DocumentRecord, FolderRecord, PageRecord } from "../lib/types";
import { documentFiles } from "../sync/layout";
import type { LocalReplica } from "../sync/replica";
import type { PlannedDocument } from "./backup";
import { documentDir, pageDir, pagePaths, revisionPaths, type BlobStore } from "./blobs";
import type { FastscanDatabase } from "./db";
import type { JournalOperation } from "./journal";
import { indexDocument, indexPage, unindexDocument } from "./search";
import { inMetaTx, type MetaTx } from "./store";

/** Adds the search entries of a document and its pages in the same transaction as the records. */
async function indexAll(tx: MetaTx, document: DocumentRecord, pages: PageRecord[]): Promise<void> {
  const search = tx.objectStore("search");
  await indexDocument(search, document);
  for (const page of pages) await indexPage(search, page);
}

export interface ReplicaContext {
  db(): Promise<FastscanDatabase>;
  blobs: BlobStore;
  /** Paths written but not yet committed; orphan cleanup must not delete them. */
  pending: Set<string>;
  /** Strictly increasing timestamps of the store. */
  now(): Date;
  /** Makes `now()` return later times than `stamp` from here on. */
  observe(stamp: Date): void;
  journaled<T>(
    operation: JournalOperation,
    files: [path: string, blob: Blob][],
    deletes: string[],
    apply: (tx: MetaTx) => Promise<T>,
  ): Promise<T>;
  makeThumbnail(processed: Blob): Promise<Blob>;
}

/** The stored document changed after the sync engine read it. */
class ChangedError extends Error {
  constructor() {
    super("the document changed during synchronization");
    this.name = "ChangedError";
  }
}

function pageFiles(page: PageRecord): string[] {
  return [page.originalImagePath, page.processedImagePath, page.thumbnailPath];
}

async function checkUpdatedAt(tx: MetaTx, id: string, expected: number): Promise<DocumentRecord> {
  const document = await tx.objectStore("documents").get(id);
  if (document === undefined || document.updatedAt.getTime() !== expected) throw new ChangedError();
  return document;
}

/** Rejects a page id that a different document already uses. */
async function checkPageIds(tx: MetaTx, documentId: string, pageIds: string[]): Promise<void> {
  for (const pageId of pageIds) {
    const page = await tx.objectStore("pages").get(pageId);
    if (page !== undefined && page.documentId !== documentId) {
      throw new Error(`page ${pageId} belongs to another document`);
    }
  }
}

export function createReplica(ctx: ReplicaContext): LocalReplica {
  const { blobs, pending } = ctx;

  /** Builds the page records and files for a remote document; `paths` picks the file names. */
  async function plan(
    document: PlannedDocument,
    paths: (pageId: string) => { original: string; processed: string; thumbnail: string },
  ): Promise<{ files: [string, Blob][]; pages: PageRecord[] }> {
    const files: [string, Blob][] = [];
    const pages: PageRecord[] = [];
    for (const page of document.pages) {
      const target = paths(page.data.id);
      const thumbnail = await ctx.makeThumbnail(page.processed).catch(() => page.processed);
      files.push(
        [target.original, page.original],
        [target.processed, page.processed],
        [target.thumbnail, thumbnail],
      );
      pages.push({
        ...page.data,
        originalImagePath: target.original,
        processedImagePath: target.processed,
        thumbnailPath: target.thumbnail,
      });
    }
    return { files, pages };
  }

  async function writeNew(files: [string, Blob][], commit: () => Promise<void>): Promise<void> {
    for (const [path] of files) pending.add(path);
    try {
      for (const [path, blob] of files) await blobs.put(path, blob);
      await commit();
    } catch (error) {
      await Promise.allSettled(files.map(([path]) => blobs.delete(path)));
      throw error;
    } finally {
      for (const [path] of files) pending.delete(path);
    }
  }

  return {
    async listDocuments() {
      const documents = await (await ctx.db()).getAll("documents");
      return documents.map(({ id, title, updatedAt }) => ({ id, title, updatedAt }));
    },

    async exportDocument(id) {
      const database = await ctx.db();
      const tx = database.transaction(["documents", "pages"]);
      const [record, pages] = await Promise.all([
        tx.objectStore("documents").get(id),
        tx.objectStore("pages").index("documentId").getAll(id),
        tx.done,
      ]);
      if (record === undefined) return undefined;
      return { record, files: await documentFiles(record, pages, (path) => blobs.get(path)) };
    },

    async applyDocument(document, expectedUpdatedAt) {
      const { record } = document;
      ctx.observe(record.updatedAt);
      const pageIds = document.pages.map((page) => page.data.id);
      const database = await ctx.db();
      try {
        if (expectedUpdatedAt === null) {
          const { files, pages } = await plan(document, (pageId) => pagePaths(record.id, pageId));
          await writeNew(files, () =>
            inMetaTx(database, async (tx) => {
              if ((await tx.objectStore("documents").getKey(record.id)) !== undefined) {
                throw new ChangedError();
              }
              await checkPageIds(tx, record.id, pageIds);
              for (const page of pages) await tx.objectStore("pages").put(page);
              await tx.objectStore("documents").add(record);
              await indexAll(tx, record, pages);
            }),
          );
          return true;
        }
        const current = await database.getAllFromIndex("pages", "documentId", record.id);
        const revision = crypto.randomUUID();
        const { files, pages } = await plan(document, (pageId) =>
          revisionPaths(record.id, pageId, revision),
        );
        await ctx.journaled(
          { kind: "replaceDocument", metadata: { documentId: record.id } },
          files,
          current.flatMap(pageFiles),
          async (tx) => {
            await checkUpdatedAt(tx, record.id, expectedUpdatedAt);
            const store = tx.objectStore("pages");
            const stored = await store.index("documentId").getAllKeys(record.id);
            if (
              stored.length !== current.length ||
              stored.some((id) => !current.some((p) => p.id === id))
            ) {
              throw new ChangedError();
            }
            for (const id of stored) await store.delete(id);
            await checkPageIds(tx, record.id, pageIds);
            for (const page of pages) await store.put(page);
            await tx.objectStore("documents").put(record);
            await unindexDocument(tx.objectStore("search"), record.id);
            await indexAll(tx, record, pages);
          },
        );
        return true;
      } catch (error) {
        if (error instanceof ChangedError) return false;
        throw error;
      }
    },

    async deleteDocument(id, expectedUpdatedAt) {
      const database = await ctx.db();
      const files = (await database.getAllFromIndex("pages", "documentId", id)).flatMap(pageFiles);
      try {
        await ctx.journaled(
          { kind: "deleteDocument", metadata: { documentId: id } },
          [],
          files,
          async (tx) => {
            await checkUpdatedAt(tx, id, expectedUpdatedAt);
            const pages = tx.objectStore("pages");
            for (const pageId of await pages.index("documentId").getAllKeys(id)) {
              await pages.delete(pageId);
            }
            await tx.objectStore("documents").delete(id);
            await unindexDocument(tx.objectStore("search"), id);
          },
        );
      } catch (error) {
        if (error instanceof ChangedError) return false;
        throw error;
      }
      await blobs.deletePrefix(documentDir(id)).catch(() => undefined);
      return true;
    },

    async copyDocument(id, title) {
      const database = await ctx.db();
      const source = await database.get("documents", id);
      if (source === undefined) throw new Error(`unknown document: ${id}`);
      const sourcePages = await database.getAllFromIndex("pages", "documentId", id);
      const byId = new Map(sourcePages.map((page) => [page.id, page]));
      const copyId = crypto.randomUUID();
      const files: [string, Blob][] = [];
      const pages: PageRecord[] = [];
      for (const pageId of source.pageIds) {
        const page = byId.get(pageId);
        if (!page) continue;
        const newId = crypto.randomUUID();
        const paths = pagePaths(copyId, newId);
        files.push(
          [paths.original, await blobs.get(page.originalImagePath)],
          [paths.processed, await blobs.get(page.processedImagePath)],
          [paths.thumbnail, await blobs.get(page.thumbnailPath)],
        );
        pages.push({
          ...page,
          id: newId,
          documentId: copyId,
          position: pages.length,
          originalImagePath: paths.original,
          processedImagePath: paths.processed,
          thumbnailPath: paths.thumbnail,
        });
      }
      const stamp = ctx.now();
      const copy: DocumentRecord = {
        ...source,
        id: copyId,
        title,
        createdAt: stamp,
        updatedAt: stamp,
        pageIds: pages.map((page) => page.id),
      };
      try {
        await writeNew(files, () =>
          inMetaTx(database, async (tx) => {
            for (const page of pages) await tx.objectStore("pages").add(page);
            await tx.objectStore("documents").add(copy);
            await indexAll(tx, copy, pages);
          }),
        );
      } catch (error) {
        await Promise.allSettled(pages.map((page) => blobs.deletePrefix(pageDir(copyId, page.id))));
        throw error;
      }
      return copyId;
    },

    async listFolders() {
      return (await ctx.db()).getAll("folders");
    },

    async putFolder(folder) {
      await inMetaTx(await ctx.db(), async (tx) => {
        const store = tx.objectStore("folders");
        const key = nameKey(folder.name);
        const all = await store.getAll();
        if (all.some((other) => other.id !== folder.id && nameKey(other.name) === key)) {
          throw new Error(`a folder named "${folder.name}" already exists`);
        }
        const existing = all.find((other) => other.id === folder.id);
        const record: FolderRecord = existing ? { ...existing, name: folder.name } : folder;
        await store.put(record);
      });
    },

    async deleteFolder(id) {
      await inMetaTx(await ctx.db(), async (tx) => {
        if ((await tx.objectStore("folders").getKey(id)) === undefined) return;
        const documents = tx.objectStore("documents");
        for (const document of await documents.index("folderId").getAll(id)) {
          const { folderId: _folderId, ...rest } = document;
          await documents.put({ ...rest, updatedAt: ctx.now() });
        }
        await tx.objectStore("folders").delete(id);
      });
    },
  };
}
