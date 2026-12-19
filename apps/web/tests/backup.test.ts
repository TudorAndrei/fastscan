import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import { insetGrid } from "./uvdoc-grid";
import type { DocumentStore } from "../src/lib/contracts";
import type { BackupImportOptions, NewPage, OcrResult, ReceiptData } from "../src/lib/types";
import { IdbBlobStore, createDocumentStore, openFastscanDb, type BlobStore } from "../src/storage";
import { ZipReader, writeZip } from "../src/storage/zip";

function setup(): { store: DocumentStore; blobs: BlobStore } {
  const dbName = `fastscan-backup-${crypto.randomUUID()}`;
  const blobs = new IdbBlobStore(openFastscanDb(dbName));
  return { store: createDocumentStore({ dbName, blobs }), blobs };
}

const info = { appVersion: "test-app", engineVersion: "test-engine" };

function options(onConflict: BackupImportOptions["onConflict"]): BackupImportOptions {
  return {
    onConflict,
    makeThumbnail: async (processed) => new Blob([`thumb:${await processed.text()}`]),
  };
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
    rotation: "clockwise90",
    enhancement: { mode: "grayscale", brightness: 0.1, contrast: 0, sharpen: 1 },
    engineVersion: "test",
  };
}

/**
 * A page that also stores a page size, curved page correction and local contrast, so the
 * round trip covers them.
 */
function tunedPage(tag: string): NewPage {
  const page = newPage(tag);
  return {
    ...page,
    aspect: { type: "custom", width: 1, height: 1.414 },
    dewarp: "on",
    enhancement: { ...page.enhancement, clahe: { tileGrid: 4, clipLimit: 3 } },
  };
}

const PAGE_TEXT: OcrResult = {
  text: "Știință",
  blocks: [
    {
      text: "Știință",
      bounds: { x: 1, y: 2, width: 8, height: 3 },
      lines: [
        {
          text: "Știință",
          bounds: { x: 1, y: 2, width: 8, height: 3 },
          words: [
            { text: "Știință", bounds: { x: 1, y: 2, width: 8, height: 3 }, confidence: 0.9 },
          ],
        },
      ],
    },
  ],
  language: "romanian",
  confidence: 0.9,
};

const RECEIPT: ReceiptData = {
  merchant: {
    value: "MEGA IMAGE SRL",
    confidence: 0.8,
    sources: [{ page: 0, bounds: { x: 1, y: 2, width: 8, height: 3 } }],
  },
  taxId: null,
  date: { value: "2026-12-18", confidence: 0.9, sources: [] },
  time: { value: "14:05", confidence: 1, sources: [] },
  currency: { value: "RON", confidence: 1, sources: [] },
  subtotal: null,
  total: { value: "15.49", confidence: 1, sources: [] },
  taxes: [
    {
      label: "A",
      rate: { value: "19", confidence: 1, sources: [] },
      amount: { value: "1.44", confidence: 1, sources: [] },
    },
  ],
  paymentMethod: { value: "card", confidence: 1, sources: [] },
  items: [
    {
      description: { value: "PAINE", confidence: 0.95, sources: [] },
      quantity: { value: "2", confidence: 0.95, sources: [] },
      unitPrice: { value: "4.50", confidence: 0.95, sources: [] },
      amount: { value: "9.00", confidence: 0.95, sources: [] },
    },
  ],
};

/** A store with one foldered, tagged and classified receipt of two pages, and its backup. */
async function source() {
  const { store, blobs } = setup();
  const folder = await store.createFolder("Taxes");
  const doc = await store.createDocument("Receipt");
  await store.addPage(doc.id, newPage("0"));
  const tuned = await store.addPage(doc.id, tunedPage("1"));
  await store.setPageOcr(tuned.id, PAGE_TEXT, tuned.processedImagePath);
  await store.moveToFolder(doc.id, folder.id);
  await store.setTags(doc.id, ["2026", "tax"]);
  await store.applyAnalysis(doc.id, {
    classification: { documentType: "receipt", confidence: 0.82, signals: [] },
    receipt: RECEIPT,
  });
  return {
    store,
    blobs,
    folder,
    doc: (await store.getDocument(doc.id))!,
    archive: await store.exportBackup(info),
  };
}

async function snapshot(store: DocumentStore) {
  const documents = await store.listDocuments();
  const pages = [];
  for (const doc of documents) {
    for (const page of await store.getPages(doc.id)) {
      pages.push({
        page,
        original: await (await store.readBlob(page.originalImagePath)).text(),
        processed: await (await store.readBlob(page.processedImagePath)).text(),
        thumbnail: await (await store.readBlob(page.thumbnailPath)).text(),
      });
    }
  }
  return { documents, pages, folders: await store.listFolders() };
}

/** Rewrites an archive. `change` gets the entries by path, without the stored manifest checks. */
async function rebuild(
  archive: Blob,
  change: (files: Map<string, Blob>) => void | Promise<void>,
): Promise<Blob> {
  const zip = await ZipReader.open(archive, { maxEntries: 1000, maxDirectoryBytes: 1 << 20 });
  const files = new Map<string, Blob>();
  for (const path of zip.entries.keys()) files.set(path, await zip.read(path));
  await change(files);
  return writeZip([...files].map(([path, data]) => ({ path, data })));
}

async function editManifest(
  archive: Blob,
  edit: (manifest: Record<string, unknown>) => void,
): Promise<Blob> {
  return rebuild(archive, async (files) => {
    const manifest = JSON.parse(await files.get("manifest.json")!.text()) as Record<
      string,
      unknown
    >;
    edit(manifest);
    files.set("manifest.json", new Blob([JSON.stringify(manifest)]));
  });
}

/** Stores `data` at `path` and lists it in the manifest with a correct size and digest. */
async function setListed(files: Map<string, Blob>, path: string, data: Blob): Promise<void> {
  files.set(path, data);
  const manifest = JSON.parse(await files.get("manifest.json")!.text());
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", await data.arrayBuffer()));
  const listed = {
    path,
    size: data.size,
    sha256: Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join(""),
  };
  manifest.files = [...manifest.files.filter((f: { path: string }) => f.path !== path), listed];
  files.set("manifest.json", new Blob([JSON.stringify(manifest)]));
}

describe("backup", () => {
  it("restores UVDoc coordinates without the model", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Book");
    const dewarp = { uvdoc: insetGrid() };
    await store.addPage(doc.id, { ...newPage("page"), dewarp });
    const target = setup();
    await target.store.importBackup(await store.exportBackup(info), options("skip"));
    expect((await target.store.getPages(doc.id))[0]?.dewarp).toEqual(dewarp);
  });

  it("round-trips documents, pages, folders and tags", async () => {
    const { store, folder, doc, archive } = await source();
    const target = setup();

    const report = await target.store.importBackup(archive, options("skip"));
    expect(report).toEqual({ imported: 1, copied: 0, skipped: 0, foldersCreated: 1 });

    const before = await snapshot(store);
    const after = await snapshot(target.store);
    expect(after.folders).toEqual([folder]);
    expect(after.documents).toEqual([doc]);
    expect(after.pages.map(({ thumbnail: _t, ...rest }) => rest)).toEqual(
      before.pages.map(({ thumbnail: _t, ...rest }) => rest),
    );
    // Thumbnails are made again from the processed image.
    expect(after.pages.map((p) => p.thumbnail)).toEqual(["thumb:processed-0", "thumb:processed-1"]);
  });

  it("keeps the document type and the receipt fields", async () => {
    const { archive } = await source();
    const target = setup();
    await target.store.importBackup(archive, options("skip"));
    const [doc] = await target.store.listDocuments();
    expect(doc).toMatchObject({
      documentType: "receipt",
      documentTypeSource: "auto",
      documentTypeConfidence: 0.82,
      receiptSource: "auto",
    });
    expect(doc?.receipt).toEqual(RECEIPT);
  });

  it("writes a manifest with versions and a SHA-256 digest for every file", async () => {
    const { archive } = await source();
    const zip = await ZipReader.open(archive, { maxEntries: 1000, maxDirectoryBytes: 1 << 20 });
    const manifest = JSON.parse(new TextDecoder().decode(await zip.readBytes("manifest.json")));
    expect(manifest).toMatchObject({ format: "fastscan-backup", version: 1, ...info });
    const listed = (manifest.files as { path: string; size: number; sha256: string }[]).map(
      (f) => f.path,
    );
    expect(listed.sort()).toEqual(
      [...zip.entries.keys()].filter((p) => p !== "manifest.json").sort(),
    );
    expect(listed.some((p) => p.endsWith("thumbnail.jpg"))).toBe(false);
  });

  it("skips a document whose id is already stored", async () => {
    const { store, archive } = await source();
    const before = await snapshot(store);
    expect(await store.importBackup(archive, options("skip"))).toEqual({
      imported: 0,
      copied: 0,
      skipped: 1,
      foldersCreated: 0,
    });
    expect(await snapshot(store)).toEqual(before);
  });

  it("imports a copy with new ids into the same folder when asked", async () => {
    const { store, folder, doc, archive } = await source();
    expect(await store.importBackup(archive, options("copy"))).toEqual({
      imported: 0,
      copied: 1,
      skipped: 0,
      foldersCreated: 0,
    });
    const documents = await store.listDocuments();
    expect(documents).toHaveLength(2);
    const copy = documents.find((d) => d.id !== doc.id)!;
    expect(copy).toMatchObject({ title: "Receipt", tags: ["2026", "tax"], folderId: folder.id });
    expect(copy.pageIds).toHaveLength(2);
    expect(copy.pageIds.some((id) => doc.pageIds.includes(id))).toBe(false);
    const pages = await store.getPages(copy.id);
    expect(await (await store.readBlob(pages[1]!.processedImagePath)).text()).toBe("processed-1");
  });

  it("merges a folder with a stored folder of the same name", async () => {
    const { archive } = await source();
    const { store } = setup();
    const existing = await store.createFolder("taxes");
    expect((await store.importBackup(archive, options("skip"))).foldersCreated).toBe(0);
    expect((await store.listDocuments())[0]?.folderId).toBe(existing.id);
  });

  describe("rejects an untrusted archive before it changes stored data", () => {
    const cases: [string, (archive: Blob) => Promise<Blob>, RegExp][] = [
      [
        "a file that is not a ZIP archive",
        async () => new Blob(["not a zip archive at all, sorry"]),
        /end of central directory/,
      ],
      [
        "a changed image",
        (a) =>
          rebuild(a, (files) => {
            const path = [...files.keys()].find((p) => p.endsWith("processed.jpg"))!;
            files.set(path, new Blob(["processed-X"]));
          }),
        /digest mismatch/,
      ],
      [
        "a file that the manifest does not list",
        (a) => rebuild(a, (f) => void f.set("extra.txt", new Blob(["x"]))),
        /not in the manifest/,
      ],
      [
        "a path outside the backup layout",
        (a) =>
          rebuild(a, (files) => setListed(files, "documents/../escape.json", new Blob(["{}"]))),
        /not a backup file/,
      ],
      [
        "a newer format version",
        (a) => editManifest(a, (m) => void (m.version = 2)),
        /version 2 is not supported/,
      ],
      [
        "another format",
        (a) => editManifest(a, (m) => void (m.format = "other")),
        /not a fastscan backup/,
      ],
      [
        "a document record that is not valid",
        (a) =>
          rebuild(a, async (files) => {
            const path = [...files.keys()].find((p) => p.endsWith("document.json"))!;
            await setListed(files, path, new Blob([JSON.stringify({ id: "x" })]));
          }),
        /document id does not match/,
      ],
      [
        "a folded UVDoc grid",
        (a) =>
          rebuild(a, async (files) => {
            const path = [...files.keys()].find((p) => p.endsWith("page.json"))!;
            const page = JSON.parse(await files.get(path)!.text());
            const uvdoc = insetGrid();
            uvdoc[0] = 0.9;
            await setListed(
              files,
              path,
              new Blob([JSON.stringify({ ...page, dewarp: { uvdoc } })]),
            );
          }),
        /UVDoc grid is folded/,
      ],
      [
        "a page with an unknown curved page setting",
        (a) =>
          rebuild(a, async (files) => {
            const path = [...files.keys()].find((p) => p.endsWith("page.json"))!;
            const page = JSON.parse(await files.get(path)!.text()) as Record<string, unknown>;
            await setListed(files, path, new Blob([JSON.stringify({ ...page, dewarp: "maybe" })]));
          }),
        /curved page setting is not valid/,
      ],
      [
        "a receipt amount that is not a decimal number",
        (a) =>
          rebuild(a, async (files) => {
            const path = [...files.keys()].find((p) => p.endsWith("document.json"))!;
            const doc = JSON.parse(await files.get(path)!.text());
            doc.receipt.total.value = "=HYPERLINK(1)";
            await setListed(files, path, new Blob([JSON.stringify(doc)]));
          }),
        /receipt total is not valid/,
      ],
    ];

    it.each(cases)("%s", async (_name, tamper, error) => {
      const { archive } = await source();
      const { store, blobs } = setup();
      await expect(store.importBackup(await tamper(archive), options("copy"))).rejects.toThrow(
        error,
      );
      expect(await store.listDocuments()).toEqual([]);
      expect(await store.listFolders()).toEqual([]);
      expect(await blobs.list()).toEqual([]);
    });
  });
});
