import "fake-indexeddb/auto";
import { openDB } from "idb";
import { describe, expect, it } from "vitest";
import type { DocumentStore } from "../src/lib/contracts";
import type { DocumentRecord, NewPage, OcrResult, PageRecord } from "../src/lib/types";
import { IdbBlobStore, createDocumentStore, openFastscanDb } from "../src/storage";

function setup(dbName = `fastscan-search-${crypto.randomUUID()}`): {
  store: DocumentStore;
  dbName: string;
} {
  const blobs = new IdbBlobStore(openFastscanDb(dbName));
  return { store: createDocumentStore({ dbName, blobs }), dbName };
}

function newPage(tag: string): NewPage {
  return {
    original: new Blob([`original-${tag}`]),
    processed: new Blob([`processed-${tag}`]),
    thumbnail: new Blob([`thumbnail-${tag}`]),
    width: 100,
    height: 100,
    corners: {
      topLeft: { x: 0, y: 0 },
      topRight: { x: 100, y: 0 },
      bottomRight: { x: 100, y: 100 },
      bottomLeft: { x: 0, y: 100 },
    },
    rotation: "none",
    enhancement: { mode: "auto", brightness: 0, contrast: 0, sharpen: 0 },
    engineVersion: "test",
  };
}

function ocr(text: string): OcrResult {
  return { text, blocks: [], language: "romanian", confidence: 0.9 };
}

async function pageWithText(store: DocumentStore, documentId: string, text: string) {
  const page = await store.addPage(documentId, newPage(text));
  expect(await store.setPageOcr(page.id, ocr(text), page.processedImagePath)).toBe(true);
  return page;
}

const titles = (hits: { document: DocumentRecord }[]) => hits.map((hit) => hit.document.title);

describe("full-text search", () => {
  it("finds recognized text without regard to case or diacritics, with page hits and snippets", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Diploma");
    await store.addPage(doc.id, newPage("blank"));
    const second = await pageWithText(store, doc.id, "Facultatea de Științe Exacte");

    const [hit, ...rest] = await store.search("STIINTE");
    expect(rest).toEqual([]);
    expect(hit?.document.id).toBe(doc.id);
    expect(hit?.title).toBeUndefined();
    expect(hit?.pages).toEqual([
      {
        pageId: second.id,
        position: 1,
        snippet: { before: "Facultatea de ", match: "Științe", after: " Exacte" },
      },
    ]);
  });

  it("matches word prefixes in titles and tags", async () => {
    const { store } = setup();
    const lease = await store.createDocument("Contract închiriere");
    await store.setTags(lease.id, ["Locuință"]);
    await store.createDocument("Receipt");

    const [byTitle] = await store.search("inchir");
    expect(byTitle?.title).toEqual({ before: "Contract ", match: "închiriere", after: "" });
    const [byTag] = await store.search("locuinta");
    expect(byTag?.document.id).toBe(lease.id);
    expect(byTag?.tags).toEqual(["Locuință"]);
    expect(await store.search("ceipt receipt")).toHaveLength(0);
  });

  it("needs every query word somewhere in the document", async () => {
    const { store } = setup();
    const both = await store.createDocument("Invoice");
    await pageWithText(store, both.id, "Total de plată 120 lei");
    const one = await store.createDocument("Other invoice");
    await pageWithText(store, one.id, "Total 99 EUR");

    expect(titles(await store.search("invoice lei"))).toEqual(["Invoice"]);
    expect(titles(await store.search("total"))).toHaveLength(2);
    expect(await store.search("  ,.  ")).toEqual([]);
  });

  it("lists documents with a title match first", async () => {
    const { store } = setup();
    const text = await store.createDocument("Scan");
    await pageWithText(store, text.id, "Bank statement");
    await store.createDocument("Bank");

    expect(titles(await store.search("bank"))).toEqual(["Bank", "Scan"]);
  });

  it("follows renames, tag changes, page edits and deletes", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Alpha");
    const page = await pageWithText(store, doc.id, "carte funciară");
    const other = await pageWithText(store, doc.id, "extras carte");

    await store.renameDocument(doc.id, "Beta");
    expect(await store.search("alpha")).toEqual([]);
    expect(titles(await store.search("beta"))).toEqual(["Beta"]);

    await store.setTags(doc.id, ["casa"]);
    expect(titles(await store.search("casa"))).toEqual(["Beta"]);
    await store.setTags(doc.id, []);
    expect(await store.search("casa")).toEqual([]);

    // An edited page loses its text until it is recognized again.
    await store.updatePage(page.id, newPage("edited"));
    expect(await store.search("funciara")).toEqual([]);
    expect((await store.search("carte"))[0]?.pages.map((hit) => hit.pageId)).toEqual([other.id]);

    await store.deletePage(other.id);
    expect(await store.search("extras")).toEqual([]);

    await pageWithText(store, doc.id, "cadastru");
    await store.deleteDocument(doc.id);
    expect(await store.search("cadastru")).toEqual([]);
    expect(await store.search("beta")).toEqual([]);
  });

  it("indexes the recognized text of imported backups", async () => {
    const { store: source } = setup();
    const doc = await source.createDocument("Certificate");
    await pageWithText(source, doc.id, "Atestat de competență");
    const archive = await source.exportBackup({ appVersion: "test", engineVersion: "test" });

    const { store: target } = setup();
    await target.importBackup(archive, {
      onConflict: "skip",
      makeThumbnail: async (processed) => processed,
    });
    const [hit] = await target.search("competenta");
    expect(hit?.document.title).toBe("Certificate");
    expect(hit?.pages[0]?.snippet.match).toBe("competență");
  });

  it("rebuilds the index from the records", async () => {
    const { store, dbName } = setup();
    const doc = await store.createDocument("Passport");
    await pageWithText(store, doc.id, "Numele titularului");
    const db = await openFastscanDb(dbName);
    await db.clear("search");
    expect(await store.search("titular")).toEqual([]);

    expect(await store.rebuildSearchIndex()).toBe(2);
    expect(titles(await store.search("titular"))).toEqual(["Passport"]);
    db.close();
  });

  it("rebuilds the index when an entry has no record", async () => {
    const { store, dbName } = setup();
    const doc = await store.createDocument("Ghost");
    const db = await openFastscanDb(dbName);
    // A record removed without its entry, as by a bug or an external change.
    await db.delete("documents", doc.id);
    expect(await store.search("ghost")).toEqual([]);
    await expect.poll(() => db.count("search")).toBe(0);
    db.close();
  });
});

describe("search index migration", () => {
  it("indexes the text of pages stored before version 4", async () => {
    const dbName = `fastscan-search-v3-${crypto.randomUUID()}`;
    const v3 = await openDB(dbName, 3, {
      upgrade(db) {
        const documents = db.createObjectStore("documents", { keyPath: "id" });
        documents.createIndex("updatedAt", "updatedAt");
        documents.createIndex("folderId", "folderId");
        documents.createIndex("tags", "tags", { multiEntry: true });
        db.createObjectStore("pages", { keyPath: "id" }).createIndex("documentId", "documentId");
        db.createObjectStore("blobs");
        db.createObjectStore("folders", { keyPath: "id" });
        db.createObjectStore("journal", { keyPath: "id" });
      },
    });
    const document: DocumentRecord = {
      id: "doc",
      title: "Old scan",
      createdAt: new Date(0),
      updatedAt: new Date(0),
      pageIds: ["page"],
      tags: ["arhivă"],
    };
    const { original: _o, processed: _p, thumbnail: _t, ...fields } = newPage("old");
    const page: PageRecord = {
      ...fields,
      id: "page",
      documentId: "doc",
      position: 0,
      originalImagePath: "documents/doc/pages/page/original.jpg",
      processedImagePath: "documents/doc/pages/page/processed.jpg",
      thumbnailPath: "documents/doc/pages/page/thumbnail.jpg",
      ocr: ocr("Hotărâre judecătorească"),
    };
    await v3.put("documents", document);
    await v3.put("pages", page);
    v3.close();

    const { store } = setup(dbName);
    expect(titles(await store.search("hotarare"))).toEqual(["Old scan"]);
    expect(titles(await store.search("arhiva"))).toEqual(["Old scan"]);
  });
});

describe("search performance", () => {
  it("searches 1,000 recognized pages quickly", async () => {
    const { store } = setup();
    const vocabulary = Array.from({ length: 5000 }, (_, i) => `cuvânt${i.toString(36)}`);
    let seed = 1;
    const random = () => {
      seed = (seed * 48271) % 2147483647;
      return seed / 2147483647;
    };
    const indexStart = performance.now();
    for (let d = 0; d < 50; d++) {
      const doc = await store.createDocument(`Document ${d}`);
      for (let p = 0; p < 20; p++) {
        const words = Array.from(
          { length: 250 },
          () => vocabulary[Math.floor(random() * vocabulary.length)],
        );
        if (d === 42 && p === 7) words.push("Știință");
        await pageWithText(store, doc.id, words.join(" "));
      }
    }
    const indexMs = performance.now() - indexStart;

    const searchStart = performance.now();
    const hits = await store.search("stiinta");
    const rareMs = performance.now() - searchStart;
    const commonStart = performance.now();
    await store.search("cuvânt1");
    const commonMs = performance.now() - commonStart;
    const rebuildStart = performance.now();
    await store.rebuildSearchIndex();
    const rebuildMs = performance.now() - rebuildStart;

    console.info(
      `search of 1,000 pages (fake-indexeddb): store + index ${indexMs.toFixed(0)} ms, ` +
        `rare word ${rareMs.toFixed(1)} ms, common prefix ${commonMs.toFixed(1)} ms, ` +
        `rebuild ${rebuildMs.toFixed(0)} ms`,
    );
    expect(titles(hits)).toEqual(["Document 42"]);
    expect(hits[0]?.pages.map((hit) => hit.position)).toEqual([7]);
    expect(rareMs).toBeLessThan(250);
  }, 120_000);

  it("keeps the index current for documents that sync copies and deletes", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Diploma");
    await pageWithText(store, doc.id, "Facultatea de Științe Exacte");
    const replica = store.syncReplica(async (processed) => processed);

    const copyId = await replica.copyDocument(doc.id, "Diploma (conflict copy)");
    expect((await store.search("stiinte")).map((hit) => hit.document.id).sort()).toEqual(
      [doc.id, copyId].sort(),
    );

    const copy = await store.getDocument(copyId);
    expect(await replica.deleteDocument(copyId, copy!.updatedAt.getTime())).toBe(true);
    expect((await store.search("stiinte")).map((hit) => hit.document.id)).toEqual([doc.id]);
  });
});
