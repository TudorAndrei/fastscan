// Scanner Web Worker: loads the WASM engine lazily and exposes ScannerApi with Comlink.

import * as Comlink from "comlink";
import initWasm, * as wasm from "$wasm/scanner_wasm.js";
import type { LiveFrame, ScannerApi } from "../lib/contracts";
import type {
  PageProcessOptions,
  PageRenderOptions,
  PdfOptions,
  PreviewOptions,
} from "../lib/types";
import { ScannerCore } from "./engine";

let core: Promise<ScannerCore> | undefined;

function getCore(): Promise<ScannerCore> {
  core ??= initWasm().then(
    () => new ScannerCore(wasm),
    (err: unknown) => {
      core = undefined;
      throw new Error(
        `failed to load scanner engine: ${err instanceof Error ? err.message : String(err)}`,
      );
    },
  );
  return core;
}

const api: ScannerApi = {
  async init() {
    const c = await getCore();
    return { engineVersion: c.engineVersion };
  },
  async analyzeFrame(frame: LiveFrame) {
    return (await getCore()).analyzeFrame(frame);
  },
  async resetCapture() {
    (await getCore()).resetCapture();
  },
  async loadPhoto(bytes: Uint8Array) {
    return (await getCore()).loadPhoto(bytes);
  },
  async processPage(photoId: string, options: PageProcessOptions) {
    const page = (await getCore()).processPage(photoId, options);
    return Comlink.transfer(page, [page.processed.buffer, page.thumbnail.buffer]);
  },
  async previewPage(photoId: string, options: PreviewOptions) {
    const preview = (await getCore()).previewPage(photoId, options);
    return Comlink.transfer(preview, [preview.image.buffer]);
  },
  async renderPng(original: Uint8Array, options: PageRenderOptions) {
    const png = (await getCore()).renderPng(original, options);
    return Comlink.transfer(png, [png.buffer]);
  },
  async releasePhoto(photoId: string) {
    (await getCore()).releasePhoto(photoId);
  },
  async generatePdf(pages: Uint8Array[], options: PdfOptions) {
    const pdf = (await getCore()).generatePdf(pages, options);
    return Comlink.transfer(pdf, [pdf.buffer]);
  },
};

Comlink.expose(api);
