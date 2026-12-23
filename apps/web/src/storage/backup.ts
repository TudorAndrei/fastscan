// Backup export and import (spec section 13.3).
//
// A backup is a stored ZIP archive (see zip.ts) with the extension `.fastscan.zip`:
//
//   manifest.json                                     format, versions, file list with SHA-256
//   folders.json                                      FolderRecord[]
//   documents/{document-id}/document.json             DocumentRecord
//   documents/{document-id}/pages/{page-id}/page.json PageRecord
//   documents/{document-id}/pages/{page-id}/original.jpg
//   documents/{document-id}/pages/{page-id}/processed.jpg
//
// An archive is untrusted input. Import checks the structure, the limits, every
// digest and every record before it changes stored data.

import { clampClahe } from "../lib/enhancement";
import { errorMessage } from "../lib/error";
import { parseEnhanceMode, parseOcrLanguage } from "../lib/preferences";
import { nameKey, normalizeTags, parseFolderName } from "../lib/organization";
import { ReceiptFormatError, parseDocumentType, parseReceipt } from "../lib/receipt";
import type {
  BackupImportOptions,
  BackupImportReport,
  BackupInfo,
  BoundingBox,
  Dewarp,
  DocumentRecord,
  EnhancementOptions,
  FolderRecord,
  OcrResult,
  PageRecord,
  PageAspect,
  Point,
  Quadrilateral,
  Rotation,
  TextBlock,
  TextLine,
  TextWord,
} from "../lib/types";
import { pageDir, pagePaths, type BlobStore } from "./blobs";
import type { FastscanDatabase } from "./db";
import { indexDocument, indexPage } from "./search";
import { ZipReader, writeZip, type ZipInput } from "./zip";

export const BACKUP_FORMAT = "fastscan-backup";
export const BACKUP_VERSION = 1;
export const BACKUP_EXTENSION = ".fastscan.zip";

/** Limits for archives on import. */
export const BACKUP_LIMITS = {
  archiveBytes: 2 * 1024 ** 3,
  entries: 50_000,
  directoryBytes: 16 * 1024 ** 2,
  jsonBytes: 1024 ** 2,
  imageBytes: 64 * 1024 ** 2,
  documents: 5_000,
  pagesPerDocument: 1_000,
  folders: 1_000,
  titleLength: 500,
  versionLength: 100,
  imageSide: 100_000,
} as const;

export const MANIFEST = "manifest.json";
export const FOLDERS = "folders.json";
const ID = "[A-Za-z0-9_-]{1,64}";
const DOCUMENT_JSON = new RegExp(`^documents/(${ID})/document\\.json$`);
const PAGE_FILE = new RegExp(
  `^documents/(${ID})/pages/(${ID})/(page\\.json|original\\.jpg|processed\\.jpg)$`,
);
export const ID_ONLY = new RegExp(`^${ID}$`);

export interface ManifestFile {
  path: string;
  size: number;
  sha256: string;
}

export interface Manifest {
  format: typeof BACKUP_FORMAT;
  version: typeof BACKUP_VERSION;
  createdAt: string;
  appVersion: string;
  engineVersion: string;
  files: ManifestFile[];
}

export interface BackupContext {
  db: FastscanDatabase;
  blobs: BlobStore;
}

export class BackupError extends Error {
  constructor(message: string) {
    super(`not a valid backup: ${message}`);
    this.name = "BackupError";
  }
}

export async function sha256(data: Blob | Uint8Array): Promise<string> {
  const bytes = data instanceof Blob ? await data.arrayBuffer() : (data as Uint8Array<ArrayBuffer>);
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function json(value: unknown): Blob {
  return new Blob([JSON.stringify(value, null, 2)], { type: "application/json" });
}

// ---- Export ----

/** Builds the archive from all stored documents, pages and folders. */
export async function exportBackup({ db, blobs }: BackupContext, info: BackupInfo): Promise<Blob> {
  const tx = db.transaction(["documents", "pages", "folders"]);
  const [documents, pages, folders] = await Promise.all([
    tx.objectStore("documents").getAll(),
    tx.objectStore("pages").getAll(),
    tx.objectStore("folders").getAll(),
  ]);
  await tx.done;

  const byId = new Map(pages.map((page) => [page.id, page]));
  const files: ZipInput[] = [{ path: FOLDERS, data: json(folders) }];
  for (const document of documents) {
    const dir = `documents/${document.id}`;
    files.push({ path: `${dir}/document.json`, data: json(document) });
    for (const pageId of document.pageIds) {
      const page = byId.get(pageId);
      if (!page) continue;
      const pageDirPath = `${dir}/pages/${page.id}`;
      files.push(
        { path: `${pageDirPath}/page.json`, data: json(page) },
        { path: `${pageDirPath}/original.jpg`, data: await blobs.get(page.originalImagePath) },
        { path: `${pageDirPath}/processed.jpg`, data: await blobs.get(page.processedImagePath) },
      );
    }
  }

  const listed: ManifestFile[] = [];
  for (const file of files) {
    listed.push({ path: file.path, size: file.data.size, sha256: await sha256(file.data) });
  }
  const created = new Date();
  const manifest: Manifest = {
    format: BACKUP_FORMAT,
    version: BACKUP_VERSION,
    createdAt: created.toISOString(),
    appVersion: info.appVersion,
    engineVersion: info.engineVersion,
    files: listed,
  };
  return writeZip([{ path: MANIFEST, data: json(manifest) }, ...files], created);
}

// ---- Parsing untrusted JSON ----

type Raw = Record<string, unknown>;

function object(value: unknown, what: string): Raw {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new BackupError(`${what} is not an object`);
  }
  return value as Raw;
}

function array(value: unknown, what: string): unknown[] {
  if (!Array.isArray(value)) throw new BackupError(`${what} is not a list`);
  return value;
}

function string(value: unknown, what: string, maxLength: number): string {
  if (typeof value !== "string" || value.length > maxLength)
    throw new BackupError(`${what} is not valid`);
  return value;
}

function id(value: unknown, what: string): string {
  if (typeof value !== "string" || !ID_ONLY.test(value))
    throw new BackupError(`${what} is not a valid id`);
  return value;
}

function date(value: unknown, what: string): Date {
  const parsed = typeof value === "string" ? new Date(value) : new Date(Number.NaN);
  if (Number.isNaN(parsed.getTime())) throw new BackupError(`${what} is not an ISO 8601 date`);
  return parsed;
}

function finite(value: unknown, what: string): number {
  if (typeof value !== "number" || !Number.isFinite(value))
    throw new BackupError(`${what} is not a number`);
  return value;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

function side(value: unknown, what: string): number {
  const n = finite(value, what);
  if (!Number.isInteger(n) || n < 1 || n > BACKUP_LIMITS.imageSide)
    throw new BackupError(`${what} is not valid`);
  return n;
}

const ROTATIONS: readonly Rotation[] = ["none", "clockwise90", "half", "counterClockwise90"];

function point(value: unknown, what: string): Point {
  const raw = object(value, what);
  return { x: finite(raw.x, `${what}.x`), y: finite(raw.y, `${what}.y`) };
}

function quadrilateral(value: unknown): Quadrilateral {
  const raw = object(value, "page corners");
  return {
    topLeft: point(raw.topLeft, "topLeft"),
    topRight: point(raw.topRight, "topRight"),
    bottomRight: point(raw.bottomRight, "bottomRight"),
    bottomLeft: point(raw.bottomLeft, "bottomLeft"),
  };
}

function enhancement(value: unknown): EnhancementOptions {
  const raw = object(value, "page enhancement");
  const mode = parseEnhanceMode(raw.mode);
  if (!mode) throw new BackupError("page enhancement mode is not valid");
  const options: EnhancementOptions = {
    mode,
    brightness: clamp(finite(raw.brightness, "brightness"), -1, 1),
    contrast: clamp(finite(raw.contrast, "contrast"), -1, 1),
    sharpen: clamp(finite(raw.sharpen, "sharpen"), 0, 2),
  };
  if (raw.clahe !== undefined && raw.clahe !== null) {
    const clahe = object(raw.clahe, "page local contrast");
    const params = clampClahe({
      tileGrid: finite(clahe.tileGrid, "local contrast tile grid"),
      clipLimit: finite(clahe.clipLimit, "local contrast clip limit"),
    });
    if (params) options.clahe = params;
  }
  return options;
}

// The page JSON is at most BACKUP_LIMITS.jsonBytes, which also bounds the OCR text and box counts.
function bounds(value: unknown, what: string): BoundingBox {
  const raw = object(value, what);
  const n = (v: unknown, part: string) => {
    const x = finite(v, `${what} ${part}`);
    if (x < 0 || x > BACKUP_LIMITS.imageSide) throw new BackupError(`${what} ${part} is not valid`);
    return x;
  };
  return {
    x: n(raw.x, "x"),
    y: n(raw.y, "y"),
    width: n(raw.width, "width"),
    height: n(raw.height, "height"),
  };
}

function confidence(value: unknown): number | null {
  if (value === null) return null;
  const c = finite(value, "text confidence");
  if (c < 0 || c > 1) throw new BackupError("text confidence is not valid");
  return c;
}

function ocr(value: unknown): OcrResult {
  const raw = object(value, "page text");
  const limit = BACKUP_LIMITS.jsonBytes;
  const word = (item: unknown): TextWord => {
    const w = object(item, "word");
    return {
      text: string(w.text, "word", limit),
      bounds: bounds(w.bounds, "word box"),
      confidence: confidence(w.confidence),
    };
  };
  const line = (item: unknown): TextLine => {
    const l = object(item, "text line");
    return {
      text: string(l.text, "text line", limit),
      bounds: bounds(l.bounds, "text line box"),
      words: array(l.words, "words").map(word),
    };
  };
  const block = (item: unknown): TextBlock => {
    const b = object(item, "text block");
    return {
      text: string(b.text, "text block", limit),
      bounds: bounds(b.bounds, "text block box"),
      lines: array(b.lines, "text lines").map(line),
    };
  };
  let language = null;
  if (raw.language !== null) {
    language = parseOcrLanguage(raw.language) ?? null;
    if (language === null) throw new BackupError("page text language is not valid");
  }
  return {
    text: string(raw.text, "page text", limit),
    blocks: array(raw.blocks, "text blocks").map(block),
    language,
    confidence: confidence(raw.confidence),
  };
}

const DEWARPS = ["off", "auto", "on"] as const;

function dewarp(value: unknown): Dewarp {
  if (value !== null && typeof value === "object") {
    const grid = array(object(value, "page correction").uvdoc, "UVDoc grid");
    if (grid.length !== 2 * 45 * 31) throw new BackupError("UVDoc grid size is not valid");
    const uvdoc = grid.map((v) => Math.fround(finite(v, "UVDoc coordinate")));
    if (uvdoc.some((v) => Math.abs(v) > Math.fround(1.2))) {
      throw new BackupError("UVDoc coordinate is outside the permitted range");
    }
    // Require a positive Jacobian at each corner of each bilinear cell.
    // These are the same four triangle tests as scanner-geometry's check_grid.
    const plane = 45 * 31;
    const minArea = (0.05 * 4) / (30 * 44);
    const cross = (a: number, b: number, c: number) =>
      (uvdoc[b]! - uvdoc[a]!) * (uvdoc[c + plane]! - uvdoc[a + plane]!) -
      (uvdoc[b + plane]! - uvdoc[a + plane]!) * (uvdoc[c]! - uvdoc[a]!);
    for (let y = 0; y < 44; y++) {
      for (let x = 0; x < 30; x++) {
        const a = 31 * y + x;
        const b = a + 1,
          c = a + 32,
          d = a + 31;
        if (Math.min(cross(a, b, d), cross(b, c, a), cross(c, d, b), cross(d, a, c)) < minArea)
          throw new BackupError("UVDoc grid is folded or collapsed");
      }
    }
    return { uvdoc };
  }
  const found = DEWARPS.find((candidate) => candidate === value);
  if (!found) throw new BackupError("curved page setting is not valid");
  return found;
}

const FIXED_ASPECTS = ["auto", "a4", "a3", "usLetter", "usLegal", "businessCard"] as const;

function aspect(value: unknown): PageAspect {
  const raw = object(value, "page size");
  const fixed = FIXED_ASPECTS.find((candidate) => candidate === raw.type);
  if (fixed) return { type: fixed };
  if (raw.type !== "custom") throw new BackupError("page size is not valid");
  return { type: "custom", width: ratio(raw.width, "width"), height: ratio(raw.height, "height") };
}

/** A custom page size side: any positive number, because only the ratio matters. */
function ratio(value: unknown, what: string): number {
  const n = finite(value, `page size ${what}`);
  if (n <= 0 || n > BACKUP_LIMITS.imageSide)
    throw new BackupError(`page size ${what} is not valid`);
  return n;
}

export function parseManifest(value: unknown): Manifest {
  const raw = object(value, "manifest");
  if (raw.format !== BACKUP_FORMAT) throw new BackupError("this is not a fastscan backup");
  if (raw.version !== BACKUP_VERSION) {
    throw new BackupError(`backup format version ${String(raw.version)} is not supported`);
  }
  const files = array(raw.files, "manifest files").map((item, index): ManifestFile => {
    const file = object(item, `manifest file ${index}`);
    const size = finite(file.size, "file size");
    const digest = string(file.sha256, "file digest", 64);
    if (!Number.isInteger(size) || size < 0 || !/^[0-9a-f]{64}$/.test(digest)) {
      throw new BackupError(`manifest file ${index} is not valid`);
    }
    return { path: string(file.path, "file path", 512), size, sha256: digest };
  });
  date(raw.createdAt, "backup date");
  return {
    format: BACKUP_FORMAT,
    version: BACKUP_VERSION,
    createdAt: string(raw.createdAt, "backup date", 64),
    appVersion: string(raw.appVersion, "app version", BACKUP_LIMITS.versionLength),
    engineVersion: string(raw.engineVersion, "engine version", BACKUP_LIMITS.versionLength),
    files,
  };
}

export function parseFolders(value: unknown): FolderRecord[] {
  const list = array(value, "folders");
  if (list.length > BACKUP_LIMITS.folders) throw new BackupError("too many folders");
  return list.map((item) => {
    const raw = object(item, "folder");
    let name: string;
    try {
      name = parseFolderName(string(raw.name, "folder name", 1000));
    } catch {
      throw new BackupError("a folder has no name");
    }
    return { id: id(raw.id, "folder id"), name, createdAt: date(raw.createdAt, "folder date") };
  });
}

function parseDocument(value: unknown, expectedId: string): DocumentRecord {
  const raw = object(value, "document");
  if (id(raw.id, "document id") !== expectedId)
    throw new BackupError("a document id does not match its folder");
  const title = string(raw.title, "document title", BACKUP_LIMITS.titleLength).trim();
  const pageIds = array(raw.pageIds, "page ids").map((pageId) => id(pageId, "page id"));
  if (pageIds.length > BACKUP_LIMITS.pagesPerDocument)
    throw new BackupError("a document has too many pages");
  if (new Set(pageIds).size !== pageIds.length)
    throw new BackupError("a document lists a page twice");
  const record: DocumentRecord = {
    id: expectedId,
    title: title === "" ? "Untitled" : title,
    createdAt: date(raw.createdAt, "document creation date"),
    updatedAt: date(raw.updatedAt, "document change date"),
    pageIds,
    tags: normalizeTags(array(raw.tags ?? [], "tags")),
  };
  if (raw.folderId !== undefined) record.folderId = id(raw.folderId, "folder id");
  const type = parseDocumentType(raw.documentType);
  if (type) {
    record.documentType = type;
    record.documentTypeSource = raw.documentTypeSource === "user" ? "user" : "auto";
    if (record.documentTypeSource === "auto" && raw.documentTypeConfidence !== undefined) {
      record.documentTypeConfidence = clamp(
        finite(raw.documentTypeConfidence, "type confidence"),
        0,
        1,
      );
    }
  }
  if (raw.receipt !== undefined) {
    try {
      record.receipt = parseReceipt(raw.receipt);
    } catch (error) {
      if (error instanceof ReceiptFormatError) throw new BackupError(error.message);
      throw error;
    }
    record.receiptSource = raw.receiptSource === "user" ? "user" : "auto";
  }
  return record;
}

/** Page fields without storage paths; import sets the paths. */
export type PageData = Omit<
  PageRecord,
  "originalImagePath" | "processedImagePath" | "thumbnailPath"
>;

function parsePage(value: unknown, documentId: string, pageId: string, position: number): PageData {
  const raw = object(value, "page");
  if (id(raw.id, "page id") !== pageId || raw.documentId !== documentId) {
    throw new BackupError("a page id does not match its folder");
  }
  const rotation = ROTATIONS.find((candidate) => candidate === raw.rotation);
  if (!rotation) throw new BackupError("page rotation is not valid");
  return {
    id: pageId,
    documentId,
    position,
    width: side(raw.width, "page width"),
    height: side(raw.height, "page height"),
    corners: quadrilateral(raw.corners),
    rotation,
    enhancement: enhancement(raw.enhancement),
    ...(raw.aspect === undefined ? {} : { aspect: aspect(raw.aspect) }),
    ...(raw.dewarp === undefined ? {} : { dewarp: dewarp(raw.dewarp) }),
    ...(raw.ocr === undefined ? {} : { ocr: ocr(raw.ocr) }),
    engineVersion: string(raw.engineVersion, "engine version", BACKUP_LIMITS.versionLength),
  };
}

// ---- Import ----

export interface PlannedPage {
  data: PageData;
  original: Blob;
  processed: Blob;
}

export interface PlannedDocument {
  record: DocumentRecord;
  pages: PlannedPage[];
}

async function readJson(zip: ZipReader, path: string): Promise<unknown> {
  const entry = zip.entries.get(path);
  if (!entry) throw new BackupError(`${path} is missing`);
  if (entry.size > BACKUP_LIMITS.jsonBytes) throw new BackupError(`${path} is too large`);
  try {
    return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(await zip.readBytes(path)));
  } catch (error) {
    if (error instanceof Error && error.name === "ZipError") throw error;
    throw new BackupError(`${path} is not valid JSON`);
  }
}

/** Reads and checks the whole archive. Changes nothing. */
export async function readBackup(
  archive: Blob,
): Promise<{ folders: FolderRecord[]; documents: PlannedDocument[] }> {
  if (archive.size > BACKUP_LIMITS.archiveBytes)
    throw new BackupError("the file is larger than 2 GB");
  const zip = await ZipReader.open(archive, {
    maxEntries: BACKUP_LIMITS.entries,
    maxDirectoryBytes: BACKUP_LIMITS.directoryBytes,
  });
  const manifest = parseManifest(await readJson(zip, MANIFEST));

  // The archive holds exactly the manifest and the files it lists.
  const listed = new Map(manifest.files.map((file) => [file.path, file]));
  if (listed.size !== manifest.files.length)
    throw new BackupError("the manifest lists a file twice");
  if (listed.has(MANIFEST)) throw new BackupError("the manifest lists itself");
  for (const path of zip.entries.keys()) {
    if (path !== MANIFEST && !listed.has(path))
      throw new BackupError(`${path} is not in the manifest`);
  }

  const documentIds: string[] = [];
  const pageFiles = new Map<string, Set<string>>();
  for (const file of manifest.files) {
    const entry = zip.entries.get(file.path);
    if (!entry) throw new BackupError(`${file.path} is missing`);
    if (entry.size !== file.size) throw new BackupError(`${file.path} has the wrong size`);
    const document = DOCUMENT_JSON.exec(file.path);
    const page = PAGE_FILE.exec(file.path);
    if (document) {
      documentIds.push(document[1]!);
    } else if (page) {
      const limit = page[3] === "page.json" ? BACKUP_LIMITS.jsonBytes : BACKUP_LIMITS.imageBytes;
      if (file.size > limit) throw new BackupError(`${file.path} is too large`);
      const key = `${page[1]}/${page[2]}`;
      const names = pageFiles.get(key) ?? new Set<string>();
      names.add(page[3]!);
      pageFiles.set(key, names);
    } else if (file.path !== FOLDERS) {
      throw new BackupError(`${file.path} is not a backup file`);
    }
  }
  if (documentIds.length > BACKUP_LIMITS.documents) throw new BackupError("too many documents");

  // Every digest before any record is used.
  for (const file of manifest.files) {
    if ((await sha256(await zip.read(file.path))) !== file.sha256) {
      throw new BackupError(`${file.path} is damaged (digest mismatch)`);
    }
  }

  const folders = zip.entries.has(FOLDERS) ? parseFolders(await readJson(zip, FOLDERS)) : [];
  const folderIds = new Set(folders.map((folder) => folder.id));
  if (folderIds.size !== folders.length) throw new BackupError("two folders have the same id");

  const documents: PlannedDocument[] = [];
  const seenPages = new Set<string>();
  for (const documentId of documentIds) {
    const record = parseDocument(
      await readJson(zip, `documents/${documentId}/document.json`),
      documentId,
    );
    if (record.folderId !== undefined && !folderIds.has(record.folderId)) delete record.folderId;
    const pages: PlannedPage[] = [];
    for (const [position, pageId] of record.pageIds.entries()) {
      if (seenPages.has(pageId)) throw new BackupError("two documents share a page");
      seenPages.add(pageId);
      const names = pageFiles.get(`${documentId}/${pageId}`);
      if (!names || names.size !== 3) throw new BackupError(`page ${pageId} is incomplete`);
      pageFiles.delete(`${documentId}/${pageId}`);
      const dir = `documents/${documentId}/pages/${pageId}`;
      pages.push({
        data: parsePage(await readJson(zip, `${dir}/page.json`), documentId, pageId, position),
        original: await zip.read(`${dir}/original.jpg`),
        processed: await zip.read(`${dir}/processed.jpg`),
      });
    }
    documents.push({ record, pages });
  }
  if (pageFiles.size > 0) throw new BackupError("the archive has pages that no document lists");
  return { folders, documents };
}

export interface ImportContext extends BackupContext {
  /** Paths written but not yet committed; orphan cleanup must not delete them. */
  pending: Set<string>;
}

/** Imports a backup archive. Each document is one atomic step: files first, metadata last. */
export async function importBackup(
  { db, blobs, pending }: ImportContext,
  archive: Blob,
  options: BackupImportOptions,
): Promise<BackupImportReport> {
  const backup = await readBackup(archive);
  const report: BackupImportReport = { imported: 0, copied: 0, skipped: 0, foldersCreated: 0 };

  // Folders merge: same id, else same name, else a new folder.
  const stored = await db.getAll("folders");
  const storedIds = new Set(stored.map((folder) => folder.id));
  const byName = new Map(stored.map((folder) => [nameKey(folder.name), folder.id]));
  const folderMap = new Map<string, string>();
  const newFolders: FolderRecord[] = [];
  for (const folder of backup.folders) {
    const existing = storedIds.has(folder.id) ? folder.id : byName.get(nameKey(folder.name));
    if (existing !== undefined) {
      folderMap.set(folder.id, existing);
    } else {
      newFolders.push(folder);
      folderMap.set(folder.id, folder.id);
      byName.set(nameKey(folder.name), folder.id);
    }
  }
  if (newFolders.length > 0) {
    const tx = db.transaction("folders", "readwrite");
    await Promise.all([...newFolders.map((folder) => tx.store.add(folder)), tx.done]);
    report.foldersCreated = newFolders.length;
  }

  for (const { record, pages } of backup.documents) {
    const inUse =
      (await db.getKey("documents", record.id)) !== undefined ||
      (await Promise.all(pages.map((page) => db.getKey("pages", page.data.id)))).some(
        (key) => key !== undefined,
      );
    if (inUse && options.onConflict === "skip") {
      report.skipped += 1;
      continue;
    }
    const documentId = inUse ? crypto.randomUUID() : record.id;
    const pageIds = pages.map((page) => (inUse ? crypto.randomUUID() : page.data.id));

    const files: [string, Blob][] = [];
    const pageRecords: PageRecord[] = [];
    for (const [index, page] of pages.entries()) {
      const pageId = pageIds[index]!;
      const paths = pagePaths(documentId, pageId);
      const thumbnail = await options.makeThumbnail(page.processed).catch(() => page.processed);
      files.push(
        [paths.original, page.original],
        [paths.processed, page.processed],
        [paths.thumbnail, thumbnail],
      );
      pageRecords.push({
        ...page.data,
        id: pageId,
        documentId,
        originalImagePath: paths.original,
        processedImagePath: paths.processed,
        thumbnailPath: paths.thumbnail,
      });
    }
    const folderId = record.folderId === undefined ? undefined : folderMap.get(record.folderId);
    const { folderId: _folderId, ...rest } = record;
    const document: DocumentRecord = {
      ...rest,
      id: documentId,
      pageIds,
      ...(folderId === undefined ? {} : { folderId }),
    };

    for (const [path] of files) pending.add(path);
    try {
      for (const [path, blob] of files) await blobs.put(path, blob);
      const tx = db.transaction(["documents", "pages", "search"], "readwrite");
      const search = tx.objectStore("search");
      await Promise.all([
        tx.objectStore("documents").add(document),
        indexDocument(search, document),
        ...pageRecords.flatMap((page) => [
          tx.objectStore("pages").add(page),
          indexPage(search, page),
        ]),
        tx.done,
      ]);
    } catch (error) {
      await Promise.allSettled(
        pageRecords.map((page) => blobs.deletePrefix(pageDir(documentId, page.id))),
      );
      const restored = report.imported + report.copied;
      throw restored === 0 ? error : new PartialImportError(restored, error);
    } finally {
      for (const [path] of files) pending.delete(path);
    }
    if (inUse) report.copied += 1;
    else report.imported += 1;
  }
  return report;
}

/**
 * A write failed after some documents were restored, for example because the storage is full.
 * The restored documents stay; the failed document and the rest were not written.
 */
export class PartialImportError extends Error {
  override readonly name = "PartialImportError";

  constructor(
    readonly restored: number,
    cause: unknown,
  ) {
    const reason = errorMessage(cause);
    super(
      `${restored} ${restored === 1 ? "document was" : "documents were"} restored before the import stopped. ${reason}`,
      { cause },
    );
  }
}

/** File name for a new backup, e.g. "fastscan-backup-2026-12-18.fastscan.zip". */
export function backupFileName(date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `fastscan-backup-${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}${BACKUP_EXTENSION}`;
}
