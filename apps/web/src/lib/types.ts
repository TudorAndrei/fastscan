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
  /** Smoothed outline. Null for full-frame capture and when no outline is visible. */
  corners: Quadrilateral | null;
  quality: ScanQuality;
  decision: CaptureDecision;
}

export type EnhanceMode = "original" | "auto" | "grayscale" | "blackAndWhite";

/** CLAHE local-contrast parameters; matches `ClaheParams` in scanner-enhance. */
export interface ClaheParams {
  /** Tiles along each side, 1..64 (default 8). */
  tileGrid: number;
  /** Histogram clip limit as a multiple of the mean bin height, >= 1 (default 2). */
  clipLimit: number;
}

export interface EnhancementOptions {
  mode: EnhanceMode;
  /** -1..1 */
  brightness: number;
  /** -1..1 */
  contrast: number;
  /** 0..2 */
  sharpen: number;
  /** Local contrast (CLAHE); null or absent turns it off. */
  clahe?: ClaheParams | null;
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

/** `pdfA2b` writes PDF/A-2b for archiving; it cannot have a password. */
export type PdfConformance = { type: "standard" } | { type: "pdfA2b" };

/** Passwords for AES-256 encryption; `owner` defaults to `user`. */
export interface PdfPassword {
  user: string;
  owner: string | null;
}

export interface PdfOptions {
  pageSize: PdfPageSize;
  marginPt: number;
  dpi: number;
  compression: { type: "jpeg"; quality: number } | { type: "lossless" };
  title: string | null;
  author: string | null;
  conformance: PdfConformance;
  password: PdfPassword | null;
}

/**
 * The geometric modes mirror `Dewarp` in scanner-geometry. A UVDoc grid stores
 * normalized source coordinates for this crop, x then y, in two 45 by 31 planes.
 * This keeps export and editing independent of the model. Absent means "off".
 */
export type Dewarp = "off" | "auto" | "on" | { uvdoc: number[] };

/** What the curved page correction did; mirrors `DewarpReport` in scanner-geometry. */
export interface DewarpReport {
  /** True when the page was corrected, false when the plain perspective correction ran. */
  applied: boolean;
  /** Largest bend of the top or bottom page edge, as a fraction of the page height. */
  curvature: number;
}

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

// ---- Classification and receipt extraction; mirrors crates/scanner-extract ----

/** Who set a derived value: classification or extraction ("auto"), or the user. */
export type ValueSource = "auto" | "user";

/** One cue that classification matched. */
export interface ClassificationSignal {
  cue: string;
  documentType: DocumentType;
  weight: number;
}

export interface Classification {
  documentType: DocumentType;
  /** 0..1 */
  confidence: number;
  signals: ClassificationSignal[];
}

/** Where an extracted value was read: a word box on a page (page index from 0). */
export interface FieldSource {
  page: number;
  bounds: BoundingBox;
}

/** An extracted value. A value the user typed has confidence 1 and no sources. */
export interface ExtractedField<T> {
  value: T;
  /** 0..1 */
  confidence: number;
  sources: FieldSource[];
}

export type Currency = "RON" | "EUR" | "USD" | "GBP" | "CHF";
export type PaymentMethod = "cash" | "card";

export interface TaxLine {
  /** Tax class letter, e.g. "A". */
  label: string | null;
  /** Rate in percent, as a decimal string ("19", "5.5"). */
  rate: ExtractedField<string> | null;
  /** Decimal string with two decimals ("1.44"). */
  amount: ExtractedField<string>;
}

export interface LineItem {
  description: ExtractedField<string>;
  /** Decimal string ("2", "0.345"). */
  quantity: ExtractedField<string> | null;
  unitPrice: ExtractedField<string> | null;
  /** Negative for a discount. */
  amount: ExtractedField<string>;
}

/** Receipt fields. Amounts are exact decimal strings, dates yyyy-mm-dd, times hh:mm[:ss]. */
export interface ReceiptData {
  merchant: ExtractedField<string> | null;
  taxId: ExtractedField<string> | null;
  date: ExtractedField<string> | null;
  time: ExtractedField<string> | null;
  currency: ExtractedField<Currency> | null;
  subtotal: ExtractedField<string> | null;
  total: ExtractedField<string> | null;
  taxes: TaxLine[];
  paymentMethod: ExtractedField<PaymentMethod> | null;
  items: LineItem[];
}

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
