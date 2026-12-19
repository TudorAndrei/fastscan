import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { DocumentStore } from "../src/lib/contracts";
import type { NewPage, PageRecord, PageUpdate } from "../src/lib/types";
import type { JournalEntry } from "../src/storage/journal";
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

  it("saves a spread in order and keeps both pages independently editable", async () => {
    const { store } = setup();
    const [left, right] = await store.addPages({ title: "Book" }, [newPage("L"), newPage("R")]);
    const id = left!.documentId;
    expect((await store.getDocument(id))?.pageIds).toEqual([left!.id, right!.id]);
    expect([left!.position, right!.position]).toEqual([0, 1]);
    await store.updatePage(left!.id, update("edited"));
    expect(await (await store.readBlob(right!.processedImagePath)).text()).toBe("processed-R");
    const more = await store.addPages({ documentId: id }, [newPage("L2"), newPage("R2")]);
    expect(more.map((page) => page.position)).toEqual([2, 3]);
  });

  it("rolls back both pages if the second thumbnail cannot be written", async () => {
    const { store, blobs } = setup();
    const put = blobs.put.bind(blobs);
    const right = newPage("R");
    blobs.put = async (path, blob) => {
      if (blob === right.thumbnail) throw new Error("Write failed");
      await put(path, blob);
    };
    await expect(store.addPages({ title: "Book" }, [newPage("L"), right])).rejects.toThrow(
      "Write failed",
    );
    expect(await store.listDocuments()).toEqual([]);
    expect(await blobs.list()).toEqual([]);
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
    const { store, blobs } = setup();
    const doc = await store.createDocument("Doc");
    const page = await store.addPage(doc.id, newPage("old"));

    const updated = await store.updatePage(page.id, { ...update("new"), rotation: "half" });
    expect(updated.rotation).toBe("half");
    expect(updated.originalImagePath).toBe(page.originalImagePath);
    expect(await (await store.readBlob(page.originalImagePath)).text()).toBe("original-old");
    expect(await (await store.readBlob(updated.processedImagePath)).text()).toBe("processed-new");
    expect(await (await store.readBlob(updated.thumbnailPath)).text()).toBe("thumbnail-new");
    expect((await store.getPages(doc.id))[0]).toEqual(updated);
    // The replaced files are gone.
    expect((await blobs.list()).sort()).toEqual(
      [updated.originalImagePath, updated.processedImagePath, updated.thumbnailPath].sort(),
    );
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

  it("keeps the curved page setting until an edit changes it", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const page = await store.addPage(doc.id, { ...newPage("0"), dewarp: "on" });
    expect(page.dewarp).toBe("on");
    expect((await store.getPages(doc.id))[0]?.dewarp).toBe("on");

    await store.updatePage(page.id, { ...update("1"), dewarp: "off" });
    expect((await store.getPages(doc.id))[0]?.dewarp).toBe("off");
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

describe("library organization", () => {
  it("creates, renames and lists folders by name", async () => {
    const { store } = setup();
    const taxes = await store.createFolder("  Taxes ");
    await store.createFolder("Bills");
    expect(taxes.name).toBe("Taxes");
    await expect(store.createFolder("taxes")).rejects.toThrow(/already exists/);
    await expect(store.createFolder("   ")).rejects.toThrow(/empty/);

    await store.renameFolder(taxes.id, "Receipts");
    expect((await store.listFolders()).map((f) => f.name)).toEqual(["Bills", "Receipts"]);
    await expect(store.renameFolder(taxes.id, "bills")).rejects.toThrow(/already exists/);
    await expect(store.renameFolder("missing", "X")).rejects.toThrow(/unknown folder/);
  });

  it("moves documents into and out of folders", async () => {
    const { store } = setup();
    const folder = await store.createFolder("Work");
    const doc = await store.createDocument("Doc");

    await store.moveToFolder(doc.id, folder.id);
    expect((await store.getDocument(doc.id))?.folderId).toBe(folder.id);
    await expect(store.moveToFolder(doc.id, "missing")).rejects.toThrow(/unknown folder/);

    await store.moveToFolder(doc.id, null);
    const moved = await store.getDocument(doc.id);
    expect(moved && "folderId" in moved).toBe(false);
  });

  it("keeps the documents of a deleted folder", async () => {
    const { store } = setup();
    const folder = await store.createFolder("Old");
    const doc = await store.createDocument("Doc");
    await store.moveToFolder(doc.id, folder.id);

    await store.deleteFolder(folder.id);
    expect(await store.listFolders()).toEqual([]);
    const kept = await store.getDocument(doc.id);
    expect(kept?.title).toBe("Doc");
    expect(kept && "folderId" in kept).toBe(false);
  });

  it("normalizes tags and lists every tag in use once", async () => {
    const { store } = setup();
    const a = await store.createDocument("A");
    const b = await store.createDocument("B");

    expect(await store.setTags(a.id, [" Tax ", "tax", "", "2026", "work   trip"])).toEqual([
      "Tax",
      "2026",
      "work trip",
    ]);
    await store.setTags(b.id, ["Tax", "home"]);
    expect((await store.getDocument(a.id))?.tags).toEqual(["Tax", "2026", "work trip"]);
    expect(await store.listTags()).toEqual(["2026", "home", "Tax", "work trip"]);

    await store.setTags(a.id, []);
    expect(await store.listTags()).toEqual(["home", "Tax"]);
    await expect(store.setTags("missing", ["x"])).rejects.toThrow(/unknown document/);
  });
});

/** Never settles: the page stopped here. */
const crash = () => new Promise<never>(() => {});

/**
 * Blob store over the same files as `inner` that crashes the page at the
 * `call`-th call (1-based) of `method`, before or after that call changes the file.
 */
function crashingStore(
  inner: BlobStore,
  method: "put" | "delete",
  call: number,
  when: "before" | "after",
): BlobStore {
  let calls = 0;
  const hit = () => ++calls === call;
  return {
    put: async (path, blob) => {
      if (method !== "put" || !hit()) return inner.put(path, blob);
      if (when === "after") await inner.put(path, blob);
      return crash();
    },
    delete: async (path) => {
      if (method !== "delete" || !hit()) return inner.delete(path);
      if (when === "after") await inner.delete(path);
      return crash();
    },
    get: (path) => inner.get(path),
    deletePrefix: (prefix) => inner.deletePrefix(prefix),
    list: () => inner.list(),
  };
}

describe("operation journal", () => {
  interface Fixture {
    dbName: string;
    blobs: BlobStore;
    store: DocumentStore;
    docId: string;
    pages: PageRecord[];
  }

  async function fixture(): Promise<Fixture> {
    const dbName = `fastscan-journal-${crypto.randomUUID()}`;
    const blobs = new IdbBlobStore(openFastscanDb(dbName));
    const store = createDocumentStore({ dbName, blobs });
    const doc = await store.createDocument("Doc");
    const pages = [
      await store.addPage(doc.id, newPage("0")),
      await store.addPage(doc.id, newPage("1")),
    ];
    return { dbName, blobs, store, docId: doc.id, pages };
  }

  /** A second session after the crash: a new store over the same database and files. */
  async function restart(f: Fixture): Promise<DocumentStore> {
    const store = createDocumentStore({ dbName: f.dbName, blobs: f.blobs });
    await store.listDocuments(); // Any first call runs recovery.
    return store;
  }

  /** Files are exactly those that the stored pages refer to, and the journal is empty. */
  async function expectConsistent(f: Fixture, store: DocumentStore): Promise<void> {
    const referenced: string[] = [];
    for (const doc of await store.listDocuments()) {
      for (const page of await store.getPages(doc.id)) {
        referenced.push(page.originalImagePath, page.processedImagePath, page.thumbnailPath);
      }
    }
    expect((await f.blobs.list()).sort()).toEqual(referenced.sort());
    const db = await openFastscanDb(f.dbName);
    expect(await db.count("journal")).toBe(0);
    db.close();
  }

  function crashed(f: Fixture, method: "put" | "delete", call: number, when: "before" | "after") {
    return createDocumentStore({
      dbName: f.dbName,
      blobs: crashingStore(f.blobs, method, call, when),
    });
  }

  // replacePage writes two files (processed, thumbnail) and deletes the two it replaces.
  describe.each([
    { step: "before the first new file", method: "put", call: 1, when: "before", committed: false },
    { step: "between the new files", method: "put", call: 1, when: "after", committed: false },
    {
      step: "after the new files, before the metadata",
      method: "put",
      call: 2,
      when: "after",
      committed: false,
    },
    {
      step: "after the metadata, before the old files go",
      method: "delete",
      call: 1,
      when: "before",
      committed: true,
    },
    { step: "while the old files go", method: "delete", call: 1, when: "after", committed: true },
    {
      step: "after the old files, before the entry goes",
      method: "delete",
      call: 2,
      when: "after",
      committed: true,
    },
  ] as const)("replacePage interrupted $step", ({ method, call, when, committed }) => {
    it(committed ? "rolls forward at start-up" : "rolls back at start-up", async () => {
      const f = await fixture();
      const [target] = f.pages;
      void crashed(f, method, call, when).updatePage(target!.id, {
        ...update("new"),
        rotation: "half",
      });
      // Let the crashed session run until it hangs.
      await new Promise((resolve) => setTimeout(resolve, 50));

      const store = await restart(f);
      const page = (await store.getPages(f.docId))[0]!;
      if (committed) {
        expect(page.rotation).toBe("half");
        expect(await (await store.readBlob(page.processedImagePath)).text()).toBe("processed-new");
        expect(await (await store.readBlob(page.thumbnailPath)).text()).toBe("thumbnail-new");
      } else {
        expect(page).toEqual(target);
        expect(await (await store.readBlob(page.processedImagePath)).text()).toBe("processed-0");
      }
      await expectConsistent(f, store);
    });
  });

  // deletePage writes nothing and deletes the three files of the page.
  describe.each([
    { step: "after the metadata, before the files go", call: 1, when: "before" },
    { step: "while the files go", call: 2, when: "after" },
    { step: "after the files, before the entry goes", call: 3, when: "after" },
  ] as const)("deletePage interrupted $step", ({ call, when }) => {
    it("rolls forward at start-up", async () => {
      const f = await fixture();
      const [gone, kept] = f.pages;
      void crashed(f, "delete", call, when).deletePage(gone!.id);
      await new Promise((resolve) => setTimeout(resolve, 50));

      const store = await restart(f);
      expect(await pageOrder(store, f.docId)).toEqual({
        ids: [kept!.id],
        positions: [0],
        pageIds: [kept!.id],
      });
      await expectConsistent(f, store);
    });
  });

  // deleteDocument deletes the six files of its two pages.
  describe.each([
    { step: "after the metadata, before the files go", call: 1, when: "before" },
    { step: "while the files go", call: 3, when: "after" },
    { step: "after the files, before the entry goes", call: 6, when: "after" },
  ] as const)("deleteDocument interrupted $step", ({ call, when }) => {
    it("rolls forward at start-up", async () => {
      const f = await fixture();
      void crashed(f, "delete", call, when).deleteDocument(f.docId);
      await new Promise((resolve) => setTimeout(resolve, 50));

      const store = await restart(f);
      expect(await store.getDocument(f.docId)).toBeUndefined();
      expect(await store.getPages(f.docId)).toEqual([]);
      await expectConsistent(f, store);
    });
  });

  // Delete operations write no files, so a crash before their metadata commits
  // leaves only the stored entry. This is the persisted format of section 13.2.
  it.each(["deletePage", "deleteDocument"] as const)(
    "rolls back a %s entry whose metadata did not commit",
    async (kind) => {
      const f = await fixture();
      const files = f.pages.flatMap((p) => [
        p.originalImagePath,
        p.processedImagePath,
        p.thumbnailPath,
      ]);
      const db = await openFastscanDb(f.dbName);
      await db.add("journal", {
        id: "interrupted",
        kind,
        createdAt: new Date().toISOString(),
        writes: [],
        deletes: files,
        committed: false,
        metadata: kind === "deletePage" ? { pageId: f.pages[0]!.id } : { documentId: f.docId },
      } as JournalEntry);
      db.close();

      const store = await restart(f);
      expect((await pageOrder(store, f.docId)).ids).toEqual(f.pages.map((p) => p.id));
      await expectConsistent(f, store);
    },
  );

  it("rolls back a failed replace at once and keeps the old files", async () => {
    const f = await fixture();
    const [target] = f.pages;
    const failing: BlobStore = {
      put: () => Promise.reject(new Error("disk full")),
      get: (path) => f.blobs.get(path),
      delete: (path) => f.blobs.delete(path),
      deletePrefix: (prefix) => f.blobs.deletePrefix(prefix),
      list: () => f.blobs.list(),
    };
    const store = createDocumentStore({ dbName: f.dbName, blobs: failing });
    await expect(store.updatePage(target!.id, update("new"))).rejects.toThrow(/disk full/);
    expect((await store.getPages(f.docId))[0]).toEqual(target);
    await expectConsistent(f, store);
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

  it("adds folders, tags and the journal to a version 2 database", async () => {
    const name = `fastscan-migration-${crypto.randomUUID()}`;
    const request = indexedDB.open(name, 2);
    request.onupgradeneeded = () => {
      const db = request.result;
      db.createObjectStore("documents", { keyPath: "id" }).createIndex("updatedAt", "updatedAt");
      db.createObjectStore("pages", { keyPath: "id" }).createIndex("documentId", "documentId");
      db.createObjectStore("blobs");
      const stamp = new Date("2026-05-01T00:00:00.000Z");
      const base = { title: "Old", pageIds: [], createdAt: stamp, updatedAt: stamp };
      const documents = request.transaction!.objectStore("documents");
      documents.add({ ...base, id: "no-tags" });
      documents.add({ ...base, id: "bad-tags", tags: ["work", 7, null], folderId: 3 });
      documents.add({ ...base, id: "tagged", tags: ["tax"] });
    };
    const legacy = await new Promise<IDBDatabase>((resolve, reject) => {
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
    legacy.close();

    const store = createDocumentStore({
      dbName: name,
      blobs: new IdbBlobStore(openFastscanDb(name)),
    });
    expect((await store.getDocument("no-tags"))?.tags).toEqual([]);
    const bad = await store.getDocument("bad-tags");
    expect(bad?.tags).toEqual(["work"]);
    expect(bad && "folderId" in bad).toBe(false);
    expect(await store.listTags()).toEqual(["tax", "work"]);
    expect(await store.listFolders()).toEqual([]);
  });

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
