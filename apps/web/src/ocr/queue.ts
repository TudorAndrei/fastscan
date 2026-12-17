// Background text recognition of stored pages, one page at a time.

import type { DocumentStore } from "../lib/contracts";
import type { OcrLanguage, OcrResult, PageRecord } from "../lib/types";

export interface OcrQueueDeps {
  store: Pick<DocumentStore, "getPages" | "readBlob" | "setPageOcr">;
  recognize: (
    page: Uint8Array,
    languages: OcrLanguage[],
    signal: AbortSignal,
  ) => Promise<OcrResult>;
  languages: () => OcrLanguage[];
  /** Called when a job fails for another reason than cancellation. */
  onError?: (pageId: string, error: unknown) => void;
  /** Called after the text of a page is stored. */
  onRecognized?: (page: Pick<PageRecord, "id" | "documentId">) => void;
}

export interface OcrQueue {
  /** Recognizes the page's current processed image; replaces a queued or running job for it. */
  enqueue(page: Pick<PageRecord, "id" | "documentId">): void;
  /** Drops the page's queued job and cancels it if it runs. */
  forget(pageId: string): void;
  /** Resolves when no job is queued or running. */
  idle(): Promise<void>;
}

function isAbort(error: unknown): boolean {
  return error instanceof DOMException && error.name === "AbortError";
}

export function createOcrQueue(deps: OcrQueueDeps): OcrQueue {
  const queue: Pick<PageRecord, "id" | "documentId">[] = [];
  let running: { pageId: string; controller: AbortController } | undefined;
  let pump: Promise<void> | undefined;

  function drop(pageId: string): void {
    for (let i = queue.length - 1; i >= 0; i--) {
      if (queue[i]?.id === pageId) queue.splice(i, 1);
    }
    if (running?.pageId === pageId) running.controller.abort();
  }

  async function run(job: Pick<PageRecord, "id" | "documentId">, signal: AbortSignal) {
    const page = (await deps.store.getPages(job.documentId)).find((p) => p.id === job.id);
    if (!page || signal.aborted) return;
    const blob = await deps.store.readBlob(page.processedImagePath);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    const result = await deps.recognize(bytes, deps.languages(), signal);
    // A replaced or deleted page keeps nothing: the path check rejects a stale result.
    if (signal.aborted) return;
    if (await deps.store.setPageOcr(page.id, result, page.processedImagePath)) {
      deps.onRecognized?.({ id: page.id, documentId: page.documentId });
    }
  }

  async function work(): Promise<void> {
    for (let job = queue.shift(); job; job = queue.shift()) {
      const controller = new AbortController();
      running = { pageId: job.id, controller };
      try {
        await run(job, controller.signal);
      } catch (error) {
        if (!isAbort(error)) deps.onError?.(job.id, error);
      } finally {
        running = undefined;
      }
    }
  }

  function start(): void {
    pump ??= work().finally(() => {
      pump = undefined;
    });
  }

  return {
    enqueue(page) {
      drop(page.id);
      queue.push({ id: page.id, documentId: page.documentId });
      start();
    },
    forget(pageId) {
      drop(pageId);
    },
    async idle() {
      while (pump) await pump;
    },
  };
}
