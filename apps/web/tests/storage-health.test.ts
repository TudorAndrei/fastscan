// Storage eviction and full storage (spec section 13.2).

import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { DocumentStore } from "../src/lib/contracts";
import { healthMessage } from "../src/lib/format";
import type { NewPage } from "../src/lib/types";
import {
  PartialImportError,
  StorageFullError,
  createDocumentStore,
  isQuotaExceeded,
  openFastscanDb,
  type BlobStore,
} from "../src/storage";

/** Files in memory, with an optional byte quota like a browser's storage quota. */
class MemoryBlobStore implements BlobStore {
  readonly files = new Map<string, Blob>();
  quota = Number.POSITIVE_INFINITY;

  private used(): number {
    let total = 0;
    for (const blob of this.files.values()) total += blob.size;
    return total;
  }

  async put(path: string, blob: Blob): Promise<void> {
    const replaced = this.files.get(path)?.size ?? 0;
    if (this.used() - replaced + blob.size > this.quota) {
      throw new DOMException("The quota has been exceeded.", "QuotaExceededError");
    }
    this.files.set(path, blob);
  }
  async get(path: string): Promise<Blob> {
    const blob = this.files.get(path);
    if (blob === undefined) throw new Error(`file not found: ${path}`);
    return blob;
  }
  async delete(path: string): Promise<void> {
    this.files.delete(path);
  }
  async deletePrefix(prefix: string): Promise<void> {
    for (const path of this.files.keys()) {
      if (path.startsWith(`${prefix}/`)) this.files.delete(path);
    }
  }
  async list(): Promise<string[]> {
    return [...this.files.keys()].filter((path) => path.startsWith("documents/"));
  }
}

function setup(blobs = new MemoryBlobStore()) {
  const dbName = `fastscan-health-${crypto.randomUUID()}`;
  return { dbName, blobs, store: createDocumentStore({ dbName, blobs }) };
}

function newPage(tag: string): NewPage {
  return {
    original: new Blob([`original-${tag}`]),
    processed: new Blob([`processed-${tag}`]),
    thumbnail: new Blob([`thumbnail-${tag}`]),
    width: 10,
    height: 20,
    corners: {
      topLeft: { x: 0, y: 0 },
      topRight: { x: 10, y: 0 },
      bottomRight: { x: 10, y: 20 },
      bottomLeft: { x: 0, y: 20 },
    },
    rotation: "none",
    enhancement: { mode: "auto", brightness: 0, contrast: 0, sharpen: 0 },
    engineVersion: "test",
  };
}

/** Stored files are exactly those that pages refer to, and the journal is empty. */
async function expectConsistent(
  store: DocumentStore,
  blobs: BlobStore,
  dbName: string,
): Promise<void> {
  const referenced: string[] = [];
  for (const document of await store.listDocuments()) {
    for (const page of await store.getPages(document.id)) {
      referenced.push(page.originalImagePath, page.processedImagePath, page.thumbnailPath);
    }
  }
  expect((await blobs.list()).sort()).toEqual(referenced.sort());
  const db = await openFastscanDb(dbName);
  expect(await db.count("journal")).toBe(0);
  db.close();
}

describe("full storage", () => {
  it("recognizes the quota errors of each browser", () => {
    expect(isQuotaExceeded(new DOMException("full", "QuotaExceededError"))).toBe(true);
    expect(isQuotaExceeded({ name: "NS_ERROR_DOM_QUOTA_REACHED" })).toBe(true);
    expect(isQuotaExceeded({ name: "Error", code: 22 })).toBe(true);
    expect(isQuotaExceeded(new Error("disk full"))).toBe(false);
    expect(isQuotaExceeded(null)).toBe(false);
  });

  it("saves nothing of a new page when the files do not fit", async () => {
    const { store, blobs, dbName } = setup();
    const document = await store.createDocument("Doc");
    await store.addPage(document.id, newPage("0"));
    blobs.quota = 60;

    const failed = store.addPage(document.id, newPage("1"));
    await expect(failed).rejects.toBeInstanceOf(StorageFullError);
    await expect(failed).rejects.toThrow(/storage on this device is full/);
    expect((await store.getDocument(document.id))?.pageIds).toHaveLength(1);
    await expectConsistent(store, blobs, dbName);
  });

  it("rolls back a reprocessed page through the journal and keeps the old files", async () => {
    const { store, blobs, dbName } = setup();
    const document = await store.createDocument("Doc");
    const page = await store.addPage(document.id, newPage("0"));
    blobs.quota = 70;

    await expect(
      store.updatePage(page.id, { ...newPage("a-longer-revision"), rotation: "half" }),
    ).rejects.toBeInstanceOf(StorageFullError);
    expect(await store.getPages(document.id)).toEqual([page]);
    expect(await (await store.readBlob(page.processedImagePath)).text()).toBe("processed-0");
    await expectConsistent(store, blobs, dbName);
  });

  it("keeps the documents that a backup restored before the storage was full", async () => {
    const source = setup();
    for (const title of ["First", "Second"]) {
      const document = await source.store.createDocument(title);
      await source.store.addPage(document.id, newPage(title));
    }
    const archive = await source.store.exportBackup({ appVersion: "a", engineVersion: "e" });

    const { store, blobs, dbName } = setup();
    // Room for the three files of one page, not of two.
    blobs.quota = 80;
    const failed = store.importBackup(archive, {
      onConflict: "copy",
      makeThumbnail: async (processed) => processed,
    });
    await expect(failed).rejects.toBeInstanceOf(PartialImportError);
    await expect(failed).rejects.toMatchObject({ restored: 1 });
    expect(await store.listDocuments()).toHaveLength(1);
    await expectConsistent(store, blobs, dbName);
  });
});

describe("storage eviction", () => {
  it("finds nothing wrong in complete storage", async () => {
    const { store } = setup();
    expect(await store.checkHealth()).toEqual({ state: "ok" });
    const document = await store.createDocument("Doc");
    await store.addPage(document.id, newPage("0"));
    expect(await store.checkHealth()).toEqual({ state: "ok" });
  });

  it("names the documents whose files the browser deleted", async () => {
    const { store, blobs } = setup();
    const kept = await store.createDocument("Kept");
    await store.addPage(kept.id, newPage("k"));
    const damaged = await store.createDocument("Tax receipt");
    const page = await store.addPage(damaged.id, newPage("d"));
    blobs.files.delete(page.processedImagePath);

    const health = await store.checkHealth();
    expect(health).toEqual({
      state: "filesMissing",
      documents: [{ id: damaged.id, title: "Tax receipt" }],
      missingFiles: 1,
    });
    expect(healthMessage(health)).toBe(
      "The browser deleted files of 1 document. To get them back, restore a backup in Settings.",
    );
  });

  it("finds every document when the browser deleted all files and kept the metadata", async () => {
    const { store, blobs } = setup();
    for (const title of ["A", "B"]) {
      const document = await store.createDocument(title);
      await store.addPage(document.id, newPage(title));
    }
    blobs.files.clear();

    const health = await store.checkHealth();
    expect(health).toMatchObject({ state: "filesMissing", missingFiles: 6 });
    expect(health.state === "filesMissing" && health.documents.map((d) => d.title).sort()).toEqual([
      "A",
      "B",
    ]);
  });

  it("finds files whose metadata the browser deleted", async () => {
    const before = setup();
    const document = await before.store.createDocument("Doc");
    await before.store.addPage(document.id, newPage("0"));

    // IndexedDB is gone; the same files are still in OPFS.
    const after = setup(before.blobs);
    const health = await after.store.checkHealth();
    expect(health).toEqual({ state: "metadataMissing", documents: 1, files: 3 });
    expect(healthMessage(health)).toMatch(/deleted the list of your documents/);
    // The check changes nothing.
    expect(await after.blobs.list()).toHaveLength(3);
  });
});
