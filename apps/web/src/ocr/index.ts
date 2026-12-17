// App-wide OCR: the background queue, wired to the store, the OCR worker and the settings.

import { settings } from "../lib/settings.svelte";
import type { PageRecord } from "../lib/types";
import { documentAnalyzer } from "../extract";
import { documentStore } from "../storage";
import { recognizePage } from "./client";
import { createOcrQueue } from "./queue";

export const ocrQueue = createOcrQueue({
  store: documentStore,
  recognize: recognizePage,
  languages: () => [settings.value.ocrLanguage],
  onError: (pageId, error) => {
    console.warn(`Text recognition failed for page ${pageId}:`, error);
  },
  onRecognized: (page) => {
    void documentAnalyzer.analyze(page.documentId);
  },
});

/** Queues text recognition of a saved page when OCR is on; otherwise drops stale jobs. */
export function recognizeLater(page: Pick<PageRecord, "id" | "documentId">): void {
  if (settings.value.ocrEnabled) ocrQueue.enqueue(page);
  else ocrQueue.forget(page.id);
}

/** Recognizes a page again at the user's request, also when automatic OCR is off. */
export function recognizeNow(page: Pick<PageRecord, "id" | "documentId">): void {
  ocrQueue.enqueue(page);
}
