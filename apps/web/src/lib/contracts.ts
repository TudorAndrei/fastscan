// Module contracts between the worker, storage and UI layers.
// Implementations:
//   ScannerApi    -> src/workers/scanner.worker.ts (exposed with Comlink),
//                    client in src/scanner/client.ts: `export function scanner(): Remote<ScannerApi>`
//   DocumentStore -> src/storage/index.ts: `export const documentStore: DocumentStore`

import type {
  DocumentRecord,
  FrameAnalysis,
  LoadedPhoto,
  NewPage,
  PagePreview,
  PageProcessOptions,
  PageRenderOptions,
  PageRecord,
  PageUpdate,
  PdfOptions,
  PreviewOptions,
  ProcessedPage,
  StorageEstimate,
} from "./types";

/** Live frame in RGBA, already downscaled for analysis (longest side <= 640). */
export interface LiveFrame {
  width: number;
  height: number;
  /** width * height * 4 bytes. Transfer the buffer. */
  rgba: Uint8Array;
  /** Monotonic time, e.g. performance.now(). */
  timestampMs: number;
}

/** API of the scanner Web Worker. All methods reject with Error(message) on failure. */
export interface ScannerApi {
  /** Loads the WASM module once. Safe to call many times. */
  init(): Promise<{ engineVersion: string }>;
  analyzeFrame(frame: LiveFrame): Promise<FrameAnalysis>;
  /** Clears auto-capture and smoothing state. */
  resetCapture(): Promise<void>;
  /** Decodes a JPEG/PNG/WebP photo (EXIF orientation applied) and runs detection. */
  loadPhoto(bytes: Uint8Array): Promise<LoadedPhoto>;
  /** Rectifies, rotates and enhances a loaded photo. The photo stays loaded. */
  processPage(photoId: string, options: PageProcessOptions): Promise<ProcessedPage>;
  /** Makes a fast, downscaled preview of a loaded photo. The photo stays loaded. */
  previewPage(photoId: string, options: PreviewOptions): Promise<PagePreview>;
  /** Reprocesses an original photo at full resolution and returns the page as PNG. */
  renderPng(original: Uint8Array, options: PageRenderOptions): Promise<Uint8Array>;
  releasePhoto(photoId: string): Promise<void>;
  /** Builds a PDF from processed JPEG pages, in order. */
  generatePdf(pages: Uint8Array[], options: PdfOptions): Promise<Uint8Array>;
}

/** Local document storage: metadata in IndexedDB, binaries in OPFS (IndexedDB fallback). */
export interface DocumentStore {
  /** Most recently updated first. */
  listDocuments(): Promise<DocumentRecord[]>;
  getDocument(id: string): Promise<DocumentRecord | undefined>;
  /** Pages ordered by position. */
  getPages(documentId: string): Promise<PageRecord[]>;
  createDocument(title: string): Promise<DocumentRecord>;
  renameDocument(id: string, title: string): Promise<void>;
  deleteDocument(id: string): Promise<void>;
  /** Appends a page; writes blobs first, then metadata in one transaction. */
  addPage(documentId: string, page: NewPage): Promise<PageRecord>;
  /** Replaces the processed image and parameters; keeps the original. */
  updatePage(pageId: string, update: PageUpdate): Promise<PageRecord>;
  deletePage(pageId: string): Promise<void>;
  /** Moves a page to `index` (0-based) within its document. */
  movePage(pageId: string, index: number): Promise<void>;
  readBlob(path: string): Promise<Blob>;
  /** Deletes binaries no page references. Returns how many files were removed. */
  cleanupOrphans(): Promise<number>;
  estimate(): Promise<StorageEstimate>;
  /** Asks the browser not to evict storage. Returns the resulting state. */
  requestPersistence(): Promise<boolean>;
}
