import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { DocumentStore } from "../src/lib/contracts";
import type { NewPage, PageUpdate } from "../src/lib/types";
import { IdbBlobStore, createDocumentStore, openFastscanDb, type BlobStore } from "../src/storage";

let counter = 0;

function setup(): { store: DocumentStore; blobs: BlobStore } {
  const dbName = `fastscan-test-${++counter}-${crypto.randomUUID()}`;
  const blobs = new IdbBlobStore(openFastscanDb(dbName));
  return { store: createDocumentStore({ dbName, blobs }), blobs };
}

const corners = {
  topLeft: { x: 0, y: 0 },
  topRight: { x: 10, y: 0 },
  bottomRight: { x: 10, y: 20 },
  bottomLeft: { x: 0, y: 20 },
};

function update(tag: string): PageUpdate {
  return {
    processed: new Blob([`processed-${tag}`]),
    thumbnail: new Blob([`thumbnail-${tag}`]),
    width: 10,
    height: 20,
    corners,
    rotation: "none",
    enhancement: { mode: "auto", brightness: 0, contrast: 0, sharpen: 0 },
    engineVersion: "test",
  };
}

function newPage(tag: string): NewPage {
  return { original: new Blob([`original-${tag}`]), ...update(tag) };
}

async function pageOrder(store: DocumentStore, documentId: string) {
  const pages = await store.getPages(documentId);
  const document = await store.getDocument(documentId);
  return {
    ids: pages.map((p) => p.id),
    positions: pages.map((p) => p.position),
    pageIds: document?.pageIds,
  };
}

describe("DocumentStore", () => {
  it("lists documents with the most recently updated first", async () => {
    const { store } = setup();
    const a = await store.createDocument("  A  ");
    const b = await store.createDocument("B");
    expect(a.title).toBe("A");
    expect((await store.listDocuments()).map((d) => d.id)).toEqual([b.id, a.id]);

    await store.renameDocument(a.id, "A2");
    const listed = await store.listDocuments();
    expect(listed.map((d) => d.id)).toEqual([a.id, b.id]);
    expect(listed[0]?.title).toBe("A2");
  });

  it("appends pages at the end and stores their binaries", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const p0 = await store.addPage(doc.id, newPage("0"));
    const p1 = await store.addPage(doc.id, newPage("1"));

    expect([p0.position, p1.position]).toEqual([0, 1]);
    expect(p0.originalImagePath).toBe(`documents/${doc.id}/pages/${p0.id}/original.jpg`);
    expect(await pageOrder(store, doc.id)).toEqual({
      ids: [p0.id, p1.id],
      positions: [0, 1],
      pageIds: [p0.id, p1.id],
    });
    expect(await (await store.readBlob(p1.processedImagePath)).text()).toBe("processed-1");
    const updatedAt = (await store.getDocument(doc.id))?.updatedAt;
    expect(updatedAt).toBeInstanceOf(Date);
    expect(updatedAt!.getTime()).toBeGreaterThan(doc.updatedAt.getTime());
  });

  it("moves a page and rewrites all positions", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const [p0, p1, p2] = [
      await store.addPage(doc.id, newPage("0")),
      await store.addPage(doc.id, newPage("1")),
      await store.addPage(doc.id, newPage("2")),
    ];

    await store.movePage(p2.id, 0);
    expect(await pageOrder(store, doc.id)).toEqual({
      ids: [p2.id, p0.id, p1.id],
      positions: [0, 1, 2],
      pageIds: [p2.id, p0.id, p1.id],
    });

    await store.movePage(p2.id, 2);
    expect((await pageOrder(store, doc.id)).ids).toEqual([p0.id, p1.id, p2.id]);
  });

  it("renumbers pages and removes binaries when a page is deleted", async () => {
    const { store, blobs } = setup();
    const doc = await store.createDocument("Doc");
    const p0 = await store.addPage(doc.id, newPage("0"));
    const p1 = await store.addPage(doc.id, newPage("1"));
    const p2 = await store.addPage(doc.id, newPage("2"));

    await store.deletePage(p1.id);
    expect(await pageOrder(store, doc.id)).toEqual({
      ids: [p0.id, p2.id],
      positions: [0, 1],
      pageIds: [p0.id, p2.id],
    });
    expect((await blobs.list()).filter((path) => path.includes(p1.id))).toEqual([]);
    await expect(store.readBlob(p1.originalImagePath)).rejects.toThrow();
  });

  it("removes all pages and binaries of a deleted document", async () => {
    const { store, blobs } = setup();
    const doc = await store.createDocument("Doc");
    const other = await store.createDocument("Other");
    await store.addPage(doc.id, newPage("0"));
    await store.addPage(doc.id, newPage("1"));
    const kept = await store.addPage(other.id, newPage("2"));

    await store.deleteDocument(doc.id);
    expect(await store.getDocument(doc.id)).toBeUndefined();
    expect(await store.getPages(doc.id)).toEqual([]);
    expect((await blobs.list()).sort()).toEqual(
      [kept.originalImagePath, kept.processedImagePath, kept.thumbnailPath].sort(),
    );
  });

  it("replaces the processed image on update and keeps the original", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const page = await store.addPage(doc.id, newPage("old"));

    const updated = await store.updatePage(page.id, { ...update("new"), rotation: "half" });
    expect(updated.rotation).toBe("half");
    expect(updated.processedImagePath).toBe(page.processedImagePath);
    expect(await (await store.readBlob(page.originalImagePath)).text()).toBe("original-old");
    expect(await (await store.readBlob(page.processedImagePath)).text()).toBe("processed-new");
    expect(await (await store.readBlob(page.thumbnailPath)).text()).toBe("thumbnail-new");
    expect((await store.getPages(doc.id))[0]?.rotation).toBe("half");
  });

  it("keeps the enhancement and page size of each page for reprocessing", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const enhancement = {
      mode: "grayscale" as const,
      brightness: 0.4,
      contrast: -0.2,
      sharpen: 1.5,
    };
    const page = await store.addPage(doc.id, {
      ...newPage("0"),
      enhancement,
      aspect: { type: "a4" },
    });
    expect(page.aspect).toEqual({ type: "a4" });

    await store.updatePage(page.id, { ...update("1"), aspect: { type: "usLetter" } });
    const [stored] = await store.getPages(doc.id);
    expect(stored?.aspect).toEqual({ type: "usLetter" });

    await store.updatePage(page.id, { ...update("2"), enhancement });
    const [kept] = await store.getPages(doc.id);
    expect(kept?.enhancement).toEqual(enhancement);
    expect(kept?.aspect).toEqual({ type: "usLetter" });
  });

  it("rejects empty titles and unknown ids", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    await expect(store.renameDocument(doc.id, "   ")).rejects.toThrow(/empty/);
    expect((await store.getDocument(doc.id))?.title).toBe("Doc");
    await expect(store.renameDocument("missing", "X")).rejects.toThrow(/unknown document/);
    await expect(store.deletePage("missing")).rejects.toThrow(/unknown page/);
    await expect(store.movePage("missing", 0)).rejects.toThrow(/unknown page/);
    await expect(store.updatePage("missing", update("x"))).rejects.toThrow(/unknown page/);
  });

  it("removes orphan binaries and keeps referenced ones", async () => {
    const { store, blobs } = setup();
    const doc = await store.createDocument("Doc");
    const page = await store.addPage(doc.id, newPage("0"));
    const orphan = `documents/${doc.id}/pages/interrupted/original.jpg`;
    await blobs.put(orphan, new Blob(["left over"]));

    expect(await store.cleanupOrphans()).toBe(1);
    expect((await blobs.list()).sort()).toEqual(
      [page.originalImagePath, page.processedImagePath, page.thumbnailPath].sort(),
    );
    expect(await store.cleanupOrphans()).toBe(0);
  });

  it("leaves no binaries behind when the metadata write fails", async () => {
    const { store, blobs } = setup();
    await expect(store.addPage("missing", newPage("0"))).rejects.toThrow(/unknown document/);
    expect(await blobs.list()).toEqual([]);
  });

  it("reports zero storage when the Storage API is unavailable", async () => {
    const { store } = setup();
    expect(await store.estimate()).toEqual({ usage: 0, quota: 0, persisted: false });
    expect(await store.requestPersistence()).toBe(false);
  });
});

describe("openFastscanDb", () => {
  // Opens a database in the version 1 layout, which stored ISO 8601 strings.
  async function createVersion1(name: string, documents: object[]): Promise<void> {
    const request = indexedDB.open(name, 1);
    request.onupgradeneeded = () => {
      const db = request.result;
      db.createObjectStore("documents", { keyPath: "id" }).createIndex("updatedAt", "updatedAt");
      db.createObjectStore("pages", { keyPath: "id" }).createIndex("documentId", "documentId");
      db.createObjectStore("blobs");
      for (const document of documents) {
        request.transaction!.objectStore("documents").add(document);
      }
    };
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
    db.close();
  }

  it("turns version 1 timestamps into dates", async () => {
    const name = `fastscan-migration-${crypto.randomUUID()}`;
    const base = { title: "Old", pageIds: [], tags: [] };
    await createVersion1(name, [
      {
        ...base,
        id: "a",
        createdAt: "2026-01-02T03:04:05.000Z",
        updatedAt: "2026-01-02T03:04:06.000Z",
      },
      { ...base, id: "b", createdAt: "not a date", updatedAt: "2026-03-01T00:00:00.000Z" },
    ]);

    const db = await openFastscanDb(name);
    const a = await db.get("documents", "a");
    expect(a?.createdAt).toEqual(new Date("2026-01-02T03:04:05.000Z"));
    expect(a?.updatedAt).toEqual(new Date("2026-01-02T03:04:06.000Z"));
    // A damaged value becomes the epoch instead of an invalid date.
    expect((await db.get("documents", "b"))?.createdAt).toEqual(new Date(0));
    // The index orders by the new Date values.
    expect((await db.getAllFromIndex("documents", "updatedAt")).map((d) => d.id)).toEqual([
      "a",
      "b",
    ]);
    db.close();
  });
});
