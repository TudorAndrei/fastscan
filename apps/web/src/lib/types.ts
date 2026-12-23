// Shared data shapes. The engine types are generated from the Rust crates (`mise run build-wasm`).

import type {
  Dewarp as EngineDewarp,
  DewarpReport,
  DocumentCandidate,
  DocumentType,
  EnhancementOptions,
  OcrResult,
  PageAspect,
  Quadrilateral,
  ReceiptData,
  Rotation,
} from "$wasm/scanner_wasm.js";

export type {
  BoundingBox,
  CaptureDecision,
  ClaheParams,
  Classification,
  Currency,
  DewarpReport,
  DocumentCandidate,
  DocumentType,
  EnhanceMode,
  EnhancementOptions,
  Field as ExtractedField,
  FrameAnalysis,
  Language as OcrLanguage,
  LineItem,
  OcrResult,
  PageAspect,
  PaymentMethod,
  PdfConformance,
  PdfOptions,
  PdfPageSize,
  PdfPassword,
  Point,
  QualityIssue,
  Quadrilateral,
  ReceiptData,
  Rotation,
  ScanQuality,
  Signal as ClassificationSignal,
  Source as FieldSource,
  TaxLine,
  TextBlock,
  TextLine,
  TextWord,
} from "$wasm/scanner_wasm.js";

/**
 * The geometric modes mirror `Dewarp` in scanner-geometry. A UVDoc grid stores
 * normalized source coordinates for this crop, x then y, in two 45 by 31 planes.
 * This keeps export and editing independent of the model. Absent means "off".
 */
export type Dewarp = EngineDewarp | { uvdoc: number[] };

/** Options for turning a loaded photo into a page. */
export interface PageProcessOptions {
  /** Corners in photo pixels; null runs detection. */
  corners: Quadrilateral | null;
  aspect: PageAspect;
  /** Curved book page correction; absent means "off". */
  dewarp?: Dewarp;
  rotation: Rotation;
  enhancement: EnhancementOptions;
  /** JPEG quality of the processed image, 1..100. */
  jpegQuality: number;
}

/** Parameters that turn an original photo into a page; stored with each page. */
export interface PageRenderOptions {
  /** Corners in photo pixels. */
  corners: Quadrilateral;
  aspect: PageAspect;
  /** Curved book page correction; absent means "off". */
  dewarp?: Dewarp;
  rotation: Rotation;
  enhancement: EnhancementOptions;
}

/** Options for a fast, downscaled preview of a page. */
export interface PreviewOptions extends PageRenderOptions {
  /** Longest side of the photo copy the preview is made from, in pixels. */
  maxSide: number;
}

/** A downscaled page preview. */
export interface PagePreview {
  /** JPEG. */
  image: Uint8Array;
  width: number;
  height: number;
}

/** A decoded photo kept in worker memory until released. */
export interface LoadedPhoto {
  photoId: string;
  /** Size after EXIF orientation. */
  width: number;
  height: number;
  /** Ranked candidates in photo pixels; may be empty. */
  candidates: DocumentCandidate[];
}

export interface ProcessedPage {
  /** Processed page, JPEG. */
  processed: Uint8Array;
  /** Small preview (longest side 320 px), JPEG. */
  thumbnail: Uint8Array;
  width: number;
  height: number;
  /** Corners actually used, in photo pixels. */
  corners: Quadrilateral;
  rotation: Rotation;
  enhancement: EnhancementOptions;
  /** Whether the curved page correction ran. */
  dewarp: DewarpReport;
  engineVersion: string;
}

// ---- Persistence model (spec section 13.1) ----

/** Who set a derived value: classification or extraction ("auto"), or the user. */
export type ValueSource = "auto" | "user";

export interface DocumentRecord {
  id: string;
  title: string;
  createdAt: Date;
  /** Strictly increasing per change; the library sorts by it. */
  updatedAt: Date;
  /** Page ids in order. */
  pageIds: string[];
  tags: string[];
  folderId?: string;
  /** Set by classification after text recognition, or by the user. */
  documentType?: DocumentType;
  /** "user" when the user chose the type; classification then leaves it. */
  documentTypeSource?: ValueSource;
  /** Classification confidence, 0..1; absent when the user chose the type. */
  documentTypeConfidence?: number;
  /** Receipt fields read from the recognized text, or edited by the user. */
  receipt?: ReceiptData;
  /** "user" after the user edited the receipt; extraction then leaves it. */
  receiptSource?: ValueSource;
}

/** A folder in the library. A document is in at most one folder. */
export interface FolderRecord {
  id: string;
  name: string;
  createdAt: Date;
}

export interface PageRecord {
  id: string;
  documentId: string;
  position: number;
  originalImagePath: string;
  processedImagePath: string;
  thumbnailPath: string;
  width: number;
  height: number;
  corners: Quadrilateral;
  rotation: Rotation;
  enhancement: EnhancementOptions;
  /** Page size used to rectify; absent in pages stored before it was recorded. */
  aspect?: PageAspect;
  /** Curved book page correction the user chose; absent means "off". */
  dewarp?: Dewarp;
  /** Recognized text of the processed image; set after processing when OCR is on. */
  ocr?: OcrResult;
  engineVersion: string;
}

/** Everything needed to store a new page. */
export interface NewPage {
  original: Blob;
  processed: Blob;
  thumbnail: Blob;
  width: number;
  height: number;
  corners: Quadrilateral;
  rotation: Rotation;
  enhancement: EnhancementOptions;
  aspect?: PageAspect;
  dewarp?: Dewarp;
  engineVersion: string;
}

/** A reprocessed page: the original stays, everything else is replaced. */
export type PageUpdate = Omit<NewPage, "original">;

export interface StorageEstimate {
  usage: number;
  quota: number;
  persisted: boolean;
}

/** Result of comparing stored metadata with stored files (spec section 13.2). */
export type StorageHealth =
  | { state: "ok" }
  /** Pages refer to files that the browser deleted. */
  | { state: "filesMissing"; documents: { id: string; title: string }[]; missingFiles: number }
  /** The metadata is gone, but files of `documents` documents stay. */
  | { state: "metadataMissing"; documents: number; files: number };

// ---- Backups (spec section 13.3) ----

/** Versions written into a backup manifest. */
export interface BackupInfo {
  appVersion: string;
  engineVersion: string;
}

/** What an import does with a document whose id is already stored. */
export type BackupConflict = "skip" | "copy";

export interface BackupImportOptions {
  /** "skip" keeps the stored document; "copy" imports the backup's version with new ids. */
  onConflict: BackupConflict;
  /** Makes a page thumbnail from the processed JPEG; backups do not hold thumbnails. */
  makeThumbnail(processed: Blob): Promise<Blob>;
}

export interface BackupImportReport {
  imported: number;
  /** Imported with new ids because the id was in use. */
  copied: number;
  skipped: number;
  foldersCreated: number;
}
