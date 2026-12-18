// OCR Web Worker: loads the OCR WASM module and the verified models lazily, and exposes OcrApi
// with Comlink. It is separate from the scanner worker, so recognition never blocks scanning.

import * as Comlink from "comlink";
import initOcr, { OcrEngine } from "$ocrwasm/scanner_ocr_wasm.js";
import type { OcrApi } from "../lib/contracts";
import type { OcrLanguage, OcrResult } from "../lib/types";
import { loadModels } from "../ocr/models";
import { modelStore } from "../ocr/store";

let engine: Promise<OcrEngine> | undefined;

/** Comlink keeps `name` and `message`; a plain Error keeps the stack out of the message. */
function toError(err: unknown): Error {
  if (err instanceof Error) return err;
  return new Error(typeof err === "string" ? err : String(err));
}

function getEngine(): Promise<OcrEngine> {
  engine ??= (async () => {
    await initOcr();
    const models = await loadModels(modelStore);
    return new OcrEngine(models.detection, models.recognition, models.dictionary);
  })().catch((err: unknown) => {
    engine = undefined;
    throw toError(err);
  });
  return engine;
}

const api: OcrApi = {
  async init() {
    await getEngine();
    return { engineVersion: OcrEngine.engineVersion };
  },
  async recognize(page: Uint8Array, languages: OcrLanguage[]) {
    const ocr = await getEngine();
    try {
      return ocr.recognize(page, { languages }) as OcrResult;
    } catch (err) {
      throw toError(err);
    }
  },
};

Comlink.expose(api);
