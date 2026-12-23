// The caller terminates this worker after one page to release WASM linear memory.
import init, { predictUvdoc } from "$ocrwasm/scanner_ocr_wasm.js";
import { errorMessage } from "../lib/error";
import { modelStore } from "../ocr/store";
import { loadUvdoc } from "../uvdoc/model";

self.onmessage = async ({ data }: MessageEvent<Float32Array>) => {
  try {
    const [weights] = await Promise.all([loadUvdoc(modelStore), init()]);
    const grid = predictUvdoc(weights, data);
    self.postMessage({ grid }, { transfer: [grid.buffer] });
  } catch (cause) {
    self.postMessage({ error: errorMessage(cause) });
  }
};
