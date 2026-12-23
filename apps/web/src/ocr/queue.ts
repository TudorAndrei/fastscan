// Background text recognition of stored pages, one page at a time.

import type { DocumentStore } from "../lib/contracts";
import { errorMessage } from "../lib/error";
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

/** State of a page's job; undefined when the page has no job and its last job did not fail. */
export type OcrJobState =
  | { state: "queued" }
  | { state: "running" }
  | { state: "failed"; message: string };

export interface OcrQueue {
  /** State of the page's job. */
  status(pageId: string): OcrJobState | undefined;
  /** Calls `listener` with the page id when a job of that page changes state. Returns unsubscribe. */
  subscribe(listener: (pageId: string) => void): () => void;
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
  const failures = new Map<string, string>();
  const listeners = new Set<(pageId: string) => void>();

  function notify(pageId: string): void {
    for (const listener of listeners) listener(pageId);
  }

  function drop(pageId: string): void {
    for (let i = queue.length - 1; i >= 0; i--) {
      if (queue[i]?.id === pageId) queue.splice(i, 1);
    }
    if (running?.pageId === pageId) running.controller.abort();
    failures.delete(pageId);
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
      notify(job.id);
      try {
        await run(job, controller.signal);
      } catch (error) {
        if (!isAbort(error)) {
          failures.set(job.id, errorMessage(error));
          deps.onError?.(job.id, error);
        }
      } finally {
        running = undefined;
        notify(job.id);
      }
    }
  }

  function start(): void {
    pump ??= work().finally(() => {
      pump = undefined;
    });
  }

  return {
    status(pageId) {
      if (running?.pageId === pageId) return { state: "running" };
      if (queue.some((job) => job.id === pageId)) return { state: "queued" };
      const message = failures.get(pageId);
      return message === undefined ? undefined : { state: "failed", message };
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    enqueue(page) {
      drop(page.id);
      queue.push({ id: page.id, documentId: page.documentId });
      notify(page.id);
      start();
    },
    forget(pageId) {
      drop(pageId);
      notify(pageId);
    },
    async idle() {
      while (pump) await pump;
    },
  };
}
