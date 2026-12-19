// Module contracts between the worker, storage and UI layers.
// Implementations:
//   ScannerApi    -> src/workers/scanner.worker.ts (exposed with Comlink),
//                    client in src/scanner/client.ts: `export function scanner(): Remote<ScannerApi>`
//   OcrApi        -> src/workers/ocr.worker.ts (exposed with Comlink), client in src/ocr/client.ts
//   DocumentStore -> src/storage/index.ts: `export const documentStore: DocumentStore`

import type {
  BackupImportOptions,
  BackupImportReport,
  BackupInfo,
  Classification,
  DocumentRecord,
  DocumentType,
  FolderRecord,
  FrameAnalysis,
  LoadedPhoto,
  NewPage,
  OcrLanguage,
  OcrResult,
  PagePreview,
  PageProcessOptions,
  PageRenderOptions,
  PageRecord,
  PageUpdate,
  PdfOptions,
  PreviewOptions,
  ProcessedPage,
  Quadrilateral,
  ReceiptData,
  StorageEstimate,
  StorageHealth,
} from "./types";
import type { SearchHit } from "../storage/search";
import type { LocalReplica } from "../sync/replica";

/**
 * Name of the error for a WebAssembly trap, for example when the engine runs out of memory.
 * The module instance is not usable after a trap; the client starts a new worker.
 */
export const ENGINE_TRAP_ERROR = "EngineTrapError";

/** Live frame in RGBA, already downscaled for analysis (longest side <= 640). */
export interface LiveFrame {
  width: number;
  height: number;
  /** width * height * 4 bytes. Transfer the buffer. */
  rgba: Uint8Array;
  /** Monotonic time, e.g. performance.now(). */
  timestampMs: number;
}

/**
 * Scanner WASM build: SIMD128 with a pool of worker threads (needs cross-origin isolation),
 * SIMD128 on one thread, or neither for older browsers.
 */
export type EngineBuild = "threads" | "simd" | "baseline";

/** API of the scanner Web Worker. All methods reject with Error(message) on failure. */
export interface ScannerApi {
  /** Loads the WASM build that the browser supports, once. Safe to call many times. */
  init(): Promise<{ engineVersion: string; engineBuild: EngineBuild; threads: number }>;
  analyzeFrame(frame: LiveFrame): Promise<FrameAnalysis>;
  /** Clears auto-capture and smoothing state. */
  resetCapture(): Promise<void>;
  /** Suppress a duplicate automatic capture after a manual photo. */
  markCaptured(timestampMs: number): Promise<void>;
  /** Decodes a JPEG/PNG/WebP photo (EXIF orientation applied) and runs detection. */
  loadPhoto(bytes: Uint8Array): Promise<LoadedPhoto>;
  /** Left and right outlines in the original photo, or null if the binding is unclear. */
  detectBook(photoId: string): Promise<[Quadrilateral, Quadrilateral] | null>;
  /** Sample only this page for local grid prediction. */
  uvdocInput(photoId: string, corners: Quadrilateral): Promise<Float32Array>;
  /** Rectifies, rotates and enhances a loaded photo. The photo stays loaded. */
  processPage(photoId: string, options: PageProcessOptions): Promise<ProcessedPage>;
  /** Makes a fast, downscaled preview of a loaded photo. The photo stays loaded. */
  previewPage(photoId: string, options: PreviewOptions): Promise<PagePreview>;
  /** Reprocesses an original photo at full resolution and returns the page as PNG. */
  renderPng(original: Uint8Array, options: PageRenderOptions): Promise<Uint8Array>;
  releasePhoto(photoId: string): Promise<void>;
  /** Builds a PDF from processed JPEG pages, in order. */
  generatePdf(pages: Uint8Array[], options: PdfOptions): Promise<Uint8Array>;
  /**
   * Builds a PDF with an invisible text layer. `ocr` has one entry per page: its OCR result
   * (boxes in processed-page pixels) or null for an image-only page.
   */
  generateSearchablePdf(
    pages: Uint8Array[],
    ocr: (OcrResult | null)[],
    options: PdfOptions,
  ): Promise<Uint8Array>;
  /** Names the document type from the recognized text of its pages, in order. */
  classifyDocument(
    ocr: OcrResult[],
    firstPage: { width: number; height: number } | null,
  ): Promise<Classification>;
  /** Reads receipt fields from the recognized text of a receipt's pages, in order. */
  extractReceipt(ocr: OcrResult[]): Promise<ReceiptData>;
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
  /** Uses the operation journal (spec section 13.2). */
  deleteDocument(id: string): Promise<void>;
  /**
   * Appends a page; writes blobs first, then metadata in one transaction.
   * Every write rejects with StorageFullError when the storage quota is used up, and leaves
   * the stored data as it was.
   */
  addPage(documentId: string, page: NewPage): Promise<PageRecord>;
  /** Commit the pages in order. A new document is created only if all pages succeed. */
  addPages(
    target: { documentId: string } | { title: string },
    pages: readonly [NewPage, ...NewPage[]],
  ): Promise<PageRecord[]>;
  /**
   * Replaces the processed image and parameters; keeps the original. Clears `ocr`.
   * The new files get new paths. Uses the operation journal.
   */
  updatePage(pageId: string, update: PageUpdate): Promise<PageRecord>;
  /**
   * Stores the recognized text of a page, if the page still has the processed image
   * `processedImagePath`. Returns false (and stores nothing) when the page is gone or changed.
   */
  setPageOcr(pageId: string, ocr: OcrResult, processedImagePath: string): Promise<boolean>;
  /**
   * Sets the type the user chose; classification no longer changes it. `null` clears the
   * type, so the next classification sets it again.
   */
  setDocumentType(documentId: string, type: DocumentType | null): Promise<void>;
  /**
   * Stores derived data after text recognition: the classified type (unless the user chose
   * one) and the extracted receipt (unless the user edited it; `null` removes an extracted
   * receipt). An absent field keeps the stored value. Does not change `updatedAt`. Returns the
   * stored document, or undefined if it is gone.
   */
  applyAnalysis(
    documentId: string,
    analysis: { classification?: Classification; receipt?: ReceiptData | null },
  ): Promise<DocumentRecord | undefined>;
  /** Stores receipt fields the user edited; `null` removes them. */
  setReceipt(documentId: string, receipt: ReceiptData | null): Promise<void>;
  /** Uses the operation journal. */
  deletePage(pageId: string): Promise<void>;
  /** Moves a page to `index` (0-based) within its document. */
  movePage(pageId: string, index: number): Promise<void>;
  /** Sorted by name. */
  listFolders(): Promise<FolderRecord[]>;
  /** Rejects an empty name or a name that another folder has (case does not matter). */
  createFolder(name: string): Promise<FolderRecord>;
  renameFolder(id: string, name: string): Promise<void>;
  /** Deletes the folder. Its documents stay and move out of the folder. */
  deleteFolder(id: string): Promise<void>;
  /** Puts a document in a folder, or in no folder with `null`. */
  moveToFolder(documentId: string, folderId: string | null): Promise<void>;
  /** Replaces the tags of a document. Returns the normalized tags. */
  setTags(documentId: string, tags: string[]): Promise<string[]>;
  /** Every tag in use, sorted. */
  listTags(): Promise<string[]>;
  /**
   * Full-text search of titles, tags and recognized page text. Every query word must start a
   * word of the document; case and diacritics do not matter ("stiinta" finds "Știință").
   */
  search(query: string): Promise<SearchHit[]>;
  /** Makes the search index again from the stored records. Returns the entry count. */
  rebuildSearchIndex(): Promise<number>;
  /** A `.fastscan.zip` archive of all documents, pages and folders (spec section 13.3). */
  exportBackup(info: BackupInfo): Promise<Blob>;
  /** Checks the whole archive first; changes stored data only when it is valid. */
  importBackup(archive: Blob, options: BackupImportOptions): Promise<BackupImportReport>;
  readBlob(path: string): Promise<Blob>;
  /** The store as seen by the sync engine (spec section 13.4). */
  syncReplica(makeThumbnail: (processed: Blob) => Promise<Blob>): LocalReplica;
  /** Deletes binaries no page references. Returns how many files were removed. */
  cleanupOrphans(): Promise<number>;
  /**
   * Finds data that the browser evicted: pages whose files are gone, or document files whose
   * metadata is gone (spec section 13.2). Changes nothing.
   */
  checkHealth(): Promise<StorageHealth>;
  estimate(): Promise<StorageEstimate>;
  /** Asks the browser not to evict storage. Returns the resulting state. */
  requestPersistence(): Promise<boolean>;
}
