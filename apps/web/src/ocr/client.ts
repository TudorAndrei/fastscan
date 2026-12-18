// Main-thread client for the OCR Web Worker.

import * as Comlink from "comlink";
import type { Remote } from "comlink";
import type { OcrApi } from "../lib/contracts";
import type { OcrLanguage, OcrResult } from "../lib/types";

let worker: Worker | undefined;
let remote: Remote<OcrApi> | undefined;

/** Returns the OCR worker, starting it on first use. */
export function ocrWorker(): Remote<OcrApi> {
  if (!remote) {
    worker = new Worker(new URL("../workers/ocr.worker.ts", import.meta.url), {
      type: "module",
      name: "ocr",
    });
    remote = Comlink.wrap<OcrApi>(worker);
  }
  return remote;
}

/** Stops the worker and any running job. The next call starts a new worker. */
export function terminateOcr(): void {
  remote?.[Comlink.releaseProxy]();
  worker?.terminate();
  remote = undefined;
  worker = undefined;
}

function abortError(): DOMException {
  return new DOMException("Text recognition was cancelled.", "AbortError");
}

/**
 * Recognizes the text of an encoded page; `page` is transferred to the worker. Aborting
 * `signal` cancels the job: the worker cannot read messages during the synchronous WASM
 * call, so it is terminated.
 */
export function recognizePage(
  page: Uint8Array,
  languages: OcrLanguage[],
  signal?: AbortSignal,
): Promise<OcrResult> {
  if (signal?.aborted) return Promise.reject(abortError());
  const api = ocrWorker();
  return new Promise<OcrResult>((resolve, reject) => {
    const onAbort = (): void => {
      terminateOcr();
      reject(abortError());
    };
    signal?.addEventListener("abort", onAbort, { once: true });
    api
      .recognize(Comlink.transfer(page, [page.buffer]), languages)
      .then(resolve, reject)
      .finally(() => signal?.removeEventListener("abort", onAbort));
  });
}
