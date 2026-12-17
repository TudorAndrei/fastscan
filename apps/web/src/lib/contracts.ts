// Module contracts between the worker, storage and UI layers.
// Implementations:
//   ScannerApi    -> src/workers/scanner.worker.ts (exposed with Comlink),
//                    client in src/scanner/client.ts: `export function scanner(): Remote<ScannerApi>`
//   OcrApi        -> src/workers/ocr.worker.ts (exposed with Comlink), client in src/ocr/client.ts
//   DocumentStore -> src/storage/index.ts: `export const documentStore: DocumentStore`

import type {
  DocumentRecord,
  FrameAnalysis,
  LoadedPhoto,
  NewPage,
  OcrLanguage,
  OcrResult,
  PageProcessOptions,
  PageRecord,
  PageUpdate,
  PdfOptions,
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
  releasePhoto(photoId: string): Promise<void>;
  /** Builds a PDF from processed JPEG pages, in order. */
  generatePdf(pages: Uint8Array[], options: PdfOptions): Promise<Uint8Array>;
}

/**
 * API of the OCR Web Worker. It is a separate worker from the scanner, so a long recognition
 * job does not block live detection. A running job is cancelled by terminating the worker.
 */
export interface OcrApi {
  /**
   * Loads the OCR module and the stored models, after it checks their size and SHA-256
   * digest. A model that does not match is deleted, and the call rejects with an error
   * named "ModelIntegrityError".
   */
  init(): Promise<{ engineVersion: string }>;
  /** Recognizes the text of an encoded page (JPEG); the buffer is transferred. */
  recognize(page: Uint8Array, languages: OcrLanguage[]): Promise<OcrResult>;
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
  /** Replaces the processed image and parameters; keeps the original. Clears `ocr`. */
  updatePage(pageId: string, update: PageUpdate): Promise<PageRecord>;
  /**
   * Stores the recognized text of a page, if the page still has the processed image
   * `processedImagePath`. Returns false (and stores nothing) when the page is gone or changed.
   */
  setPageOcr(pageId: string, ocr: OcrResult, processedImagePath: string): Promise<boolean>;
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
