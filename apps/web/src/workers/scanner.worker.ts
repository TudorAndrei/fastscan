// Scanner Web Worker: loads the WASM engine lazily and exposes ScannerApi with Comlink.

import * as Comlink from "comlink";
import initWasm, * as wasm from "$wasm/scanner_wasm.js";
// Both builds share the JS glue (build-wasm checks this); only the module differs.
import baselineUrl from "$wasm/scanner_wasm_bg.wasm?url";
import simdUrl from "$wasm/scanner_wasm_simd_bg.wasm?url";
import type { LiveFrame, ScannerApi } from "../lib/contracts";
import type {
  OcrResult,
  PageProcessOptions,
  PageRenderOptions,
  PdfOptions,
  PreviewOptions,
} from "../lib/types";
import { selectEngineBuild } from "./capabilities";
import { ScannerCore } from "./engine";

const engineBuild = selectEngineBuild();
let core: Promise<ScannerCore> | undefined;

function getCore(): Promise<ScannerCore> {
  const module_or_path = engineBuild === "simd" ? simdUrl : baselineUrl;
  core ??= initWasm({ module_or_path }).then(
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
    return { engineVersion: c.engineVersion, engineBuild };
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
  async generateSearchablePdf(pages: Uint8Array[], ocr: (OcrResult | null)[], options: PdfOptions) {
    const pdf = (await getCore()).generateSearchablePdf(pages, ocr, options);
    return Comlink.transfer(pdf, [pdf.buffer]);
  },
  async classifyDocument(ocr: OcrResult[], firstPage: { width: number; height: number } | null) {
    return (await getCore()).classifyDocument(ocr, firstPage);
  },
  async extractReceipt(ocr: OcrResult[]) {
    return (await getCore()).extractReceipt(ocr);
  },
};

Comlink.expose(api);
