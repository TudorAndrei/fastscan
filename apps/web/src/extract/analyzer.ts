// Document analysis after text recognition: classification, then receipt extraction.

import type { DocumentStore } from "../lib/contracts";
import type { Classification, DocumentRecord, OcrResult, ReceiptData } from "../lib/types";

export interface AnalyzerDeps {
  store: Pick<DocumentStore, "getDocument" | "getPages" | "applyAnalysis">;
  classify(
    ocr: OcrResult[],
    firstPage: { width: number; height: number } | null,
  ): Promise<Classification>;
  extractReceipt(ocr: OcrResult[]): Promise<ReceiptData>;
  /** Called when an analysis fails. */
  onError?: (documentId: string, error: unknown) => void;
}

export interface DocumentAnalyzer {
  /**
   * Classifies the document from the recognized text of its pages and, for a receipt,
   * reads the receipt fields. A request while the document is analyzed runs once more after.
   */
  analyze(documentId: string): Promise<void>;
  /** Reads the receipt fields now, whatever the type; replaces fields that the user did not edit. */
  readReceipt(documentId: string): Promise<DocumentRecord | undefined>;
  /** Calls `listener` with each document that an analysis changed. Returns the unsubscribe function. */
  subscribe(listener: (document: DocumentRecord) => void): () => void;
  /** Resolves when no analysis runs. */
  idle(): Promise<void>;
}

export function createDocumentAnalyzer(deps: AnalyzerDeps): DocumentAnalyzer {
  const running = new Map<string, Promise<void>>();
  const again = new Set<string>();
  const listeners = new Set<(document: DocumentRecord) => void>();

  function publish(document: DocumentRecord | undefined): void {
    if (document) for (const listener of listeners) listener(document);
  }

  async function recognizedText(documentId: string) {
    const pages = await deps.store.getPages(documentId);
    const ocr = pages.flatMap((page) => (page.ocr ? [page.ocr] : []));
    const first = pages[0];
    const firstPage = first?.ocr ? { width: first.width, height: first.height } : null;
    return { ocr, firstPage };
  }

  async function run(documentId: string): Promise<void> {
    const { ocr, firstPage } = await recognizedText(documentId);
    if (ocr.length === 0) return;
    const classification = await deps.classify(ocr, firstPage);
    const document = await deps.store.getDocument(documentId);
    if (!document) return;
    const type =
      document.documentTypeSource === "user" ? document.documentType : classification.documentType;
    let receipt: ReceiptData | null | undefined;
    if (document.receiptSource !== "user") {
      receipt = type === "receipt" ? await deps.extractReceipt(ocr) : null;
    }
    publish(await deps.store.applyAnalysis(documentId, { classification, receipt }));
  }

  function analyze(documentId: string): Promise<void> {
    const current = running.get(documentId);
    if (current) {
      again.add(documentId);
      return current;
    }
    const job = (async () => {
      do {
        again.delete(documentId);
        try {
          await run(documentId);
        } catch (error) {
          deps.onError?.(documentId, error);
        }
      } while (again.has(documentId));
    })().finally(() => running.delete(documentId));
    running.set(documentId, job);
    return job;
  }

  return {
    analyze,
    async readReceipt(documentId) {
      const { ocr } = await recognizedText(documentId);
      if (ocr.length === 0) return deps.store.getDocument(documentId);
      const receipt = await deps.extractReceipt(ocr);
      const document = await deps.store.applyAnalysis(documentId, { receipt });
      publish(document);
      return document;
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    async idle() {
      while (running.size > 0) await Promise.all(running.values());
    },
  };
}
