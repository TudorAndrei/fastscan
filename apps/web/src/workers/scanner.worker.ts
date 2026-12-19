// Scanner Web Worker: loads the WASM engine lazily and exposes ScannerApi with Comlink.

import * as Comlink from "comlink";
import initWasm, * as wasm from "$wasm/scanner_wasm.js";
// Both single-threaded builds share the JS glue (build-wasm checks this); only the module differs.
import baselineUrl from "$wasm/scanner_wasm_bg.wasm?url";
import simdUrl from "$wasm/scanner_wasm_simd_bg.wasm?url";
// The threaded build has its own glue (shared memory); it is imported only when used.
import threadsUrl from "$wasmthreads/scanner_wasm_bg.wasm?url";
import type { EngineBuild, LiveFrame, ScannerApi } from "../lib/contracts";
import type {
  OcrResult,
  PageProcessOptions,
  PageRenderOptions,
  PdfOptions,
  PreviewOptions,
} from "../lib/types";
import { selectEngineBuild } from "./capabilities";
import { ScannerCore, type WasmModule } from "./engine";

interface LoadedEngine {
  core: ScannerCore;
  build: EngineBuild;
  threads: number;
}

let engine: Promise<LoadedEngine> | undefined;

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Longest wait for the pool workers to start. They load the cached glue and module, so this
 * normally takes well under a second.
 */
const POOL_START_TIMEOUT_MS = 10_000;

/**
 * Rejects when the pool does not start in time. A pool worker that cannot load its script never
 * reports, and `initThreadPool` then never settles: Safari does not route the requests of the
 * pool workers (workers started by a worker) through the service worker, so offline they fail.
 */
function poolStarted(start: Promise<void>): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(
      () => reject(new Error(`the worker pool did not start in ${POOL_START_TIMEOUT_MS} ms`)),
      POOL_START_TIMEOUT_MS,
    );
  });
  return Promise.race([start, timeout]).finally(() => clearTimeout(timer));
}

/** Loads the threaded build and starts its worker pool. */
async function loadThreaded(threads: number): Promise<LoadedEngine> {
  const threaded = await import("$wasmthreads/scanner_wasm.js");
  await threaded.default({ module_or_path: threadsUrl });
  await poolStarted(threaded.initThreadPool(threads));
  // The same Rust source as the other builds, so the API is the same.
  const module: WasmModule = threaded;
  return { core: new ScannerCore(module), build: "threads", threads };
}

async function loadSingle(build: "simd" | "baseline"): Promise<LoadedEngine> {
  await initWasm({ module_or_path: build === "simd" ? simdUrl : baselineUrl });
  return { core: new ScannerCore(wasm), build, threads: 0 };
}

async function load(): Promise<LoadedEngine> {
  const choice = selectEngineBuild();
  if (choice.build !== "threads") return loadSingle(choice.build);
  try {
    return await loadThreaded(choice.threads);
  } catch (err) {
    // For example, the browser cannot reserve the shared memory or start the workers.
    console.warn(`threaded scanner engine failed, using SIMD: ${message(err)}`);
    return loadSingle("simd");
  }
}

function getEngine(): Promise<LoadedEngine> {
  engine ??= load().catch((err: unknown) => {
    engine = undefined;
    throw new Error(`failed to load scanner engine: ${message(err)}`);
  });
  return engine;
}

async function getCore(): Promise<ScannerCore> {
  return (await getEngine()).core;
}

const api: ScannerApi = {
  async init() {
    const { core, build, threads } = await getEngine();
    return { engineVersion: core.engineVersion, engineBuild: build, threads };
  },
  async analyzeFrame(frame: LiveFrame) {
    return (await getCore()).analyzeFrame(frame);
  },
  async markCaptured(timestampMs) {
    (await getCore()).markCaptured(timestampMs);
  },
  async resetCapture() {
    (await getCore()).resetCapture();
  },
  async loadPhoto(bytes: Uint8Array) {
    return (await getCore()).loadPhoto(bytes);
  },
  async uvdocInput(photoId, corners) {
    const input = (await getCore()).uvdocInput(photoId, corners);
    return Comlink.transfer(input, [input.buffer]);
  },
  async detectBook(photoId: string) {
    return (await getCore()).detectBook(photoId);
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
