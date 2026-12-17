import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { NewPage, OcrResult } from "../src/lib/types";
import { IdbBlobStore, createDocumentStore, openFastscanDb } from "../src/storage";

function setup() {
  const dbName = `fastscan-ocr-test-${crypto.randomUUID()}`;
  const blobs = new IdbBlobStore(openFastscanDb(dbName));
  return { store: createDocumentStore({ dbName, blobs }), blobs };
}

const page: NewPage = {
  original: new Blob(["original"]),
  processed: new Blob(["processed"]),
  thumbnail: new Blob(["thumbnail"]),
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

const ocr: OcrResult = {
  text: "Știință",
  blocks: [
    {
      text: "Știință",
      bounds: { x: 1, y: 2, width: 3, height: 4 },
      lines: [
        {
          text: "Știință",
          bounds: { x: 1, y: 2, width: 3, height: 4 },
          words: [
            { text: "Știință", bounds: { x: 1, y: 2, width: 3, height: 4 }, confidence: 0.9 },
          ],
        },
      ],
    },
  ],
  language: null,
  confidence: 0.9,
};

describe("page OCR results", () => {
  it("stores the text of the current processed image without reordering the library", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const record = await store.addPage(doc.id, page);
    const before = (await store.getDocument(doc.id))?.updatedAt.getTime();

    expect(await store.setPageOcr(record.id, ocr, record.processedImagePath)).toBe(true);
    const [stored] = await store.getPages(doc.id);
    expect(stored?.ocr).toEqual(ocr);
    expect((await store.getDocument(doc.id))?.updatedAt.getTime()).toBe(before);
  });

  it("refuses a result for another image and for a deleted page", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const record = await store.addPage(doc.id, page);
    expect(await store.setPageOcr(record.id, ocr, "documents/other/processed.jpg")).toBe(false);
    await store.deletePage(record.id);
    expect(await store.setPageOcr(record.id, ocr, record.processedImagePath)).toBe(false);
  });

  it("clears the text when the page is processed again", async () => {
    const { store } = setup();
    const doc = await store.createDocument("Doc");
    const record = await store.addPage(doc.id, page);
    await store.setPageOcr(record.id, ocr, record.processedImagePath);
    const { original: _original, ...update } = page;
    const updated = await store.updatePage(record.id, update);
    expect(updated.ocr).toBeUndefined();
    expect((await store.getPages(doc.id))[0]?.ocr).toBeUndefined();
  });
});

describe("IndexedDB blob fallback", () => {
  it("lists only document files, so clean-up keeps the OCR models", async () => {
    const { store, blobs } = setup();
    await blobs.put("models/PP-OCRv5_mobile_det.onnx", new Blob(["model"]));
    expect(await store.cleanupOrphans()).toBe(0);
    expect(await (await blobs.get("models/PP-OCRv5_mobile_det.onnx")).text()).toBe("model");
  });
});
