import "fake-indexeddb/auto";
import { describe, expect, it, vi } from "vitest";
import { createDocumentAnalyzer } from "../src/extract/analyzer";
import type {
  Classification,
  DocumentType,
  NewPage,
  OcrResult,
  ReceiptData,
} from "../src/lib/types";
import { emptyReceipt, userField } from "../src/lib/receipt";
import { IdbBlobStore, createDocumentStore, openFastscanDb } from "../src/storage";

function setup(type: DocumentType = "receipt") {
  const dbName = `fastscan-analysis-${crypto.randomUUID()}`;
  const store = createDocumentStore({ dbName, blobs: new IdbBlobStore(openFastscanDb(dbName)) });
  const classify = vi.fn(async (): Promise<Classification> => ({
    documentType: type,
    confidence: 0.8,
    signals: [],
  }));
  const extracted: ReceiptData = { ...emptyReceipt(), total: userField("4.50") };
  const extractReceipt = vi.fn(async (): Promise<ReceiptData> => extracted);
  const analyzer = createDocumentAnalyzer({ store, classify, extractReceipt });
  return { store, analyzer, classify, extractReceipt, extracted };
}

const page: NewPage = {
  original: new Blob(["o"]),
  processed: new Blob(["p"]),
  thumbnail: new Blob(["t"]),
  width: 400,
  height: 1400,
  corners: {
    topLeft: { x: 0, y: 0 },
    topRight: { x: 400, y: 0 },
    bottomRight: { x: 400, y: 1400 },
    bottomLeft: { x: 0, y: 1400 },
  },
  rotation: "none",
  enhancement: { mode: "auto", brightness: 0, contrast: 0, sharpen: 0 },
  engineVersion: "test",
};

const text: OcrResult = { text: "TOTAL 4,50", blocks: [], language: null, confidence: 0.9 };

async function recognizedDocument(store: ReturnType<typeof setup>["store"]) {
  const doc = await store.createDocument("Scan");
  const stored = await store.addPage(doc.id, page);
  await store.setPageOcr(stored.id, text, stored.processedImagePath);
  return doc;
}

describe("document analysis after text recognition", () => {
  it("sets the type and the receipt fields without reordering the library", async () => {
    const { store, analyzer, classify, extracted } = setup();
    const doc = await recognizedDocument(store);
    const before = (await store.getDocument(doc.id))!.updatedAt.getTime();
    const changed = vi.fn();
    analyzer.subscribe(changed);

    await analyzer.analyze(doc.id);

    expect(classify).toHaveBeenCalledWith([text], { width: 400, height: 1400 });
    const stored = await store.getDocument(doc.id);
    expect(stored).toMatchObject({
      documentType: "receipt",
      documentTypeSource: "auto",
      documentTypeConfidence: 0.8,
      receipt: extracted,
      receiptSource: "auto",
    });
    expect(stored!.updatedAt.getTime()).toBe(before);
    expect(changed).toHaveBeenCalledWith(stored);
  });

  it("does nothing before any page has text", async () => {
    const { store, analyzer, classify } = setup();
    const doc = await store.createDocument("Scan");
    await store.addPage(doc.id, page);
    await analyzer.analyze(doc.id);
    expect(classify).not.toHaveBeenCalled();
    expect((await store.getDocument(doc.id))?.documentType).toBeUndefined();
  });

  it("keeps a type that the user chose", async () => {
    const { store, analyzer, extractReceipt } = setup("receipt");
    const doc = await recognizedDocument(store);
    await store.setDocumentType(doc.id, "invoice");
    await analyzer.analyze(doc.id);
    const stored = await store.getDocument(doc.id);
    expect(stored).toMatchObject({ documentType: "invoice", documentTypeSource: "user" });
    expect(stored?.receipt).toBeUndefined();
    expect(extractReceipt).not.toHaveBeenCalled();
  });

  it("keeps receipt fields that the user edited", async () => {
    const { store, analyzer, extractReceipt } = setup();
    const doc = await recognizedDocument(store);
    const edited: ReceiptData = { ...emptyReceipt(), merchant: userField("Corner shop") };
    await store.setReceipt(doc.id, edited);
    await analyzer.analyze(doc.id);
    expect(extractReceipt).not.toHaveBeenCalled();
    expect(await store.getDocument(doc.id)).toMatchObject({
      receipt: edited,
      receiptSource: "user",
    });
  });

  it("removes extracted receipt fields when the document is no longer a receipt", async () => {
    const { store, analyzer, classify } = setup();
    const doc = await recognizedDocument(store);
    await analyzer.analyze(doc.id);
    classify.mockResolvedValue({ documentType: "contract", confidence: 0.7, signals: [] });
    await analyzer.analyze(doc.id);
    const stored = await store.getDocument(doc.id);
    expect(stored?.documentType).toBe("contract");
    expect(stored?.receipt).toBeUndefined();
    expect(stored?.receiptSource).toBeUndefined();
  });

  it("runs once more when asked during an analysis, never in parallel", async () => {
    const { store, analyzer, classify } = setup();
    const doc = await recognizedDocument(store);
    let active = 0;
    let most = 0;
    classify.mockImplementation(async () => {
      active += 1;
      most = Math.max(most, active);
      await new Promise((resolve) => setTimeout(resolve, 5));
      active -= 1;
      return { documentType: "receipt", confidence: 0.8, signals: [] };
    });
    void analyzer.analyze(doc.id);
    void analyzer.analyze(doc.id);
    void analyzer.analyze(doc.id);
    await analyzer.idle();
    expect(classify).toHaveBeenCalledTimes(2);
    expect(most).toBe(1);
  });

  it("reads the receipt fields on request after the user marks a document as a receipt", async () => {
    const { store, analyzer, extracted } = setup("other");
    const doc = await recognizedDocument(store);
    await analyzer.analyze(doc.id);
    expect((await store.getDocument(doc.id))?.receipt).toBeUndefined();
    await store.setDocumentType(doc.id, "receipt");
    const stored = await analyzer.readReceipt(doc.id);
    expect(stored).toMatchObject({
      documentType: "receipt",
      receipt: extracted,
      receiptSource: "auto",
    });
  });
});
