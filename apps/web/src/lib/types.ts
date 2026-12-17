// Shared data shapes. Engine types mirror the serde output of the Rust crates
// (camelCase fields, `type`-tagged enums). Keep them in sync with crates/*.

export interface Point {
  x: number;
  y: number;
}

/** Document corners, clockwise from the top-left, in source-image pixels. */
export interface Quadrilateral {
  topLeft: Point;
  topRight: Point;
  bottomRight: Point;
  bottomLeft: Point;
}

export interface DocumentCandidate {
  corners: Quadrilateral;
  confidence: number;
  areaRatio: number;
  geometryScore: number;
}

export type QualityIssue = "blurry" | "glare" | "tooDark" | "tooBright";

export interface ScanQuality {
  sharpness: number;
  glareRatio: number;
  brightness: number;
  issues: QualityIssue[];
}

export type CaptureDecision =
  | { type: "searching" }
  | { type: "blocked"; issue: QualityIssue }
  | { type: "holdSteady"; progress: number }
  | { type: "capture" }
  | { type: "coolingDown" };

/** Result of one live-frame analysis; corners are in analysis-frame pixels. */
export interface FrameAnalysis {
  candidates: DocumentCandidate[];
  /** Best candidate after temporal smoothing, or null. */
  corners: Quadrilateral | null;
  quality: ScanQuality;
  decision: CaptureDecision;
}

export type EnhanceMode = "original" | "auto" | "grayscale" | "blackAndWhite";

export interface EnhancementOptions {
  mode: EnhanceMode;
  /** -1..1 */
  brightness: number;
  /** -1..1 */
  contrast: number;
  /** 0..2 */
  sharpen: number;
}

export type Rotation = "none" | "clockwise90" | "half" | "counterClockwise90";

export type PageAspect =
  | { type: "auto" }
  | { type: "a4" }
  | { type: "a3" }
  | { type: "usLetter" }
  | { type: "usLegal" }
  | { type: "businessCard" }
  | { type: "custom"; width: number; height: number };

export type PdfPageSize =
  | { type: "fitImage" }
  | { type: "a4" }
  | { type: "a3" }
  | { type: "usLetter" }
  | { type: "usLegal" }
  | { type: "custom"; widthPt: number; heightPt: number };

export interface PdfOptions {
  pageSize: PdfPageSize;
  marginPt: number;
  dpi: number;
  compression: { type: "jpeg"; quality: number } | { type: "lossless" };
  title: string | null;
  author: string | null;
}

/** Options for turning a loaded photo into a page. */
export interface PageProcessOptions {
  /** Corners in photo pixels; null runs detection. */
  corners: Quadrilateral | null;
  aspect: PageAspect;
  rotation: Rotation;
  enhancement: EnhancementOptions;
  /** JPEG quality of the processed image, 1..100. */
  jpegQuality: number;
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
  engineVersion: string;
}

// ---- OCR (spec section 8); mirrors the serde output of crates/scanner-ocr ----

export type OcrLanguage = "english" | "romanian" | "german" | "french" | "spanish" | "italian";

/** Axis-aligned box in processed-page pixels. */
export interface BoundingBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface TextWord {
  text: string;
  bounds: BoundingBox;
  /** 0..1, or null when the engine reports none. */
  confidence: number | null;
}

export interface TextLine {
  /** Words separated by spaces. */
  text: string;
  bounds: BoundingBox;
  words: TextWord[];
}

export interface TextBlock {
  /** Lines separated by "\n". */
  text: string;
  bounds: BoundingBox;
  lines: TextLine[];
}

/** Recognized text of one page, in reading order. */
export interface OcrResult {
  /** Blocks separated by blank lines. */
  text: string;
  blocks: TextBlock[];
  language: OcrLanguage | null;
  /** Mean confidence 0..1, or null. */
  confidence: number | null;
}

// ---- Persistence model (spec section 13.1) ----

/** Kinds of document that classification can assign. */
export type DocumentType =
  | "receipt"
  | "invoice"
  | "contract"
  | "businessCard"
  | "book"
  | "handwrittenNote"
  | "other";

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
  /** Set by document classification (planned). */
  documentType?: DocumentType;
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
  engineVersion: string;
}

/** A reprocessed page: the original stays, everything else is replaced. */
export type PageUpdate = Omit<NewPage, "original">;

export interface StorageEstimate {
  usage: number;
  quota: number;
  persisted: boolean;
}
