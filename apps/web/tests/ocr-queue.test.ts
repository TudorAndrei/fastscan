import { describe, expect, it } from "vitest";
import type { OcrResult, PageRecord } from "../src/lib/types";
import { createOcrQueue, type OcrQueueDeps } from "../src/ocr/queue";

function page(id: string): PageRecord {
  return {
    id,
    documentId: "doc",
    position: 0,
    originalImagePath: `documents/doc/pages/${id}/original.jpg`,
    processedImagePath: `documents/doc/pages/${id}/processed.jpg`,
    thumbnailPath: `documents/doc/pages/${id}/thumbnail.jpg`,
    width: 10,
    height: 10,
    corners: {
      topLeft: { x: 0, y: 0 },
      topRight: { x: 10, y: 0 },
      bottomRight: { x: 10, y: 10 },
      bottomLeft: { x: 0, y: 10 },
    },
    rotation: "none",
    enhancement: { mode: "auto", brightness: 0, contrast: 0, sharpen: 0 },
    engineVersion: "test",
  };
}

function result(text: string): OcrResult {
  return { text, blocks: [], language: null, confidence: null };
}

/** Recognition that waits until the test releases it, and honours the abort signal. */
function controlledRecognizer() {
  const pending: { text: string; release: () => void }[] = [];
  const recognize: OcrQueueDeps["recognize"] = (bytes, _languages, signal) =>
    new Promise((resolve, reject) => {
      const text = new TextDecoder().decode(bytes);
      signal.addEventListener("abort", () => reject(new DOMException("cancelled", "AbortError")));
      pending.push({ text, release: () => resolve(result(text)) });
    });
  return { recognize, pending };
}

function setup() {
  const pages = new Map([["p1", page("p1")]]);
  const stored: { pageId: string; text: string }[] = [];
  const errors: unknown[] = [];
  const recognized: string[] = [];
  let version = 0;
  const recognizer = controlledRecognizer();
  const queue = createOcrQueue({
    store: {
      async getPages() {
        return [...pages.values()];
      },
      async readBlob() {
        return new Blob([`v${++version}`]);
      },
      async setPageOcr(pageId, ocr) {
        stored.push({ pageId, text: ocr.text });
        return true;
      },
    },
    recognize: recognizer.recognize,
    languages: () => ["romanian"],
    onError: (_id, error) => errors.push(error),
    onRecognized: (p) => recognized.push(`${p.documentId}/${p.id}`),
  });
  return { queue, stored, errors, recognizer, recognized };
}

async function until(condition: () => boolean): Promise<void> {
  for (let i = 0; i < 100 && !condition(); i++) await new Promise((r) => setTimeout(r, 0));
  expect(condition()).toBe(true);
}

describe("OCR queue", () => {
  it("stores the recognized text of a queued page and reports it for analysis", async () => {
    const { queue, stored, recognizer, recognized } = setup();
    queue.enqueue(page("p1"));
    await until(() => recognizer.pending.length === 1);
    recognizer.pending[0]!.release();
    await queue.idle();
    expect(stored).toEqual([{ pageId: "p1", text: "v1" }]);
    expect(recognized).toEqual(["doc/p1"]);
  });

  it("cancels a running job when the page is queued again and keeps only the new text", async () => {
    const { queue, stored, errors, recognizer } = setup();
    queue.enqueue(page("p1"));
    await until(() => recognizer.pending.length === 1);
    queue.enqueue(page("p1"));
    await until(() => recognizer.pending.length === 2);
    recognizer.pending[1]!.release();
    await queue.idle();
    expect(stored).toEqual([{ pageId: "p1", text: "v2" }]);
    expect(errors).toEqual([]);
  });

  it("stores nothing for a forgotten page", async () => {
    const { queue, stored, recognizer, recognized } = setup();
    queue.enqueue(page("p1"));
    await until(() => recognizer.pending.length === 1);
    queue.forget("p1");
    await queue.idle();
    expect(stored).toEqual([]);
    expect(recognized).toEqual([]);
  });

  it("reports each job state to subscribers: queued, running, then done", async () => {
    const { queue, recognizer } = setup();
    const seen: (string | undefined)[] = [];
    const unsubscribe = queue.subscribe((pageId) => seen.push(queue.status(pageId)?.state));
    queue.enqueue(page("p1"));
    await until(() => recognizer.pending.length === 1);
    expect(queue.status("p1")).toEqual({ state: "running" });
    recognizer.pending[0]!.release();
    await queue.idle();
    expect(queue.status("p1")).toBeUndefined();
    expect(seen).toEqual(["queued", "running", undefined]);
    unsubscribe();
  });

  it("keeps a failure until the page is queued again", async () => {
    const pages = new Map([["p1", page("p1")]]);
    let fail = true;
    const queue = createOcrQueue({
      store: {
        async getPages() {
          return [...pages.values()];
        },
        async readBlob() {
          return new Blob(["page"]);
        },
        async setPageOcr() {
          return true;
        },
      },
      recognize: async () => {
        if (fail) throw new Error("The OCR model file is damaged.");
        return result("ok");
      },
      languages: () => ["english"],
    });
    queue.enqueue(page("p1"));
    await queue.idle();
    expect(queue.status("p1")).toEqual({
      state: "failed",
      message: "The OCR model file is damaged.",
    });

    fail = false;
    queue.enqueue(page("p1"));
    expect(queue.status("p1")?.state).not.toBe("failed");
    await queue.idle();
    expect(queue.status("p1")).toBeUndefined();
  });
});
