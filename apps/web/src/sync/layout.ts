// Remote layout for synchronization (spec section 13.4).
//
// The remote folder uses the backup layout (section 13.3), with one manifest per document
// instead of one per archive, so each document is one atomic unit of change:
//
//   folders.json                                        FolderRecord[]
//   documents/{document-id}/manifest.json               backup manifest of this document's files
//   documents/{document-id}/document.json               DocumentRecord
//   documents/{document-id}/pages/{page-id}/page.json   PageRecord
//   documents/{document-id}/pages/{page-id}/original.jpg
//   documents/{document-id}/pages/{page-id}/processed.jpg
//   tombstones/{document-id}.json                       deletion record
//
// The manifest is the commit point: a device writes it last, and a reader trusts only the files
// that it lists with matching SHA-256 digests.

import { ID_ONLY } from "../storage/backup";
import type { DocumentRecord, PageRecord } from "../lib/types";

export const FOLDERS_PATH = "folders.json";
export const TOMBSTONE_FORMAT = "fastscan-tombstone";
export const TOMBSTONE_VERSION = 1;
/** A tombstone stays this long; then any device deletes it. */
export const TOMBSTONE_RETENTION_MS = 90 * 24 * 60 * 60 * 1000;

const ID = "[A-Za-z0-9_-]{1,64}";
const DOCUMENT_FILE = new RegExp(`^documents/(${ID})/(.+)$`);
const MANIFEST_FILE = new RegExp(`^documents/(${ID})/manifest\\.json$`);
const TOMBSTONE_FILE = new RegExp(`^tombstones/(${ID})\\.json$`);

export function documentPrefix(documentId: string): string {
  return `documents/${documentId}/`;
}

export function manifestPath(documentId: string): string {
  return `documents/${documentId}/manifest.json`;
}

export function tombstonePath(documentId: string): string {
  return `tombstones/${documentId}.json`;
}

/** The document id of a remote path under `documents/`, or undefined. */
export function documentOf(path: string): string | undefined {
  return DOCUMENT_FILE.exec(path)?.[1];
}

export function manifestOf(path: string): string | undefined {
  return MANIFEST_FILE.exec(path)?.[1];
}

export function tombstoneOf(path: string): string | undefined {
  return TOMBSTONE_FILE.exec(path)?.[1];
}

export function isId(value: string): boolean {
  return ID_ONLY.test(value);
}

function canonical(value: unknown): unknown {
  if (value instanceof Date) return value.toISOString();
  if (Array.isArray(value)) return value.map(canonical);
  if (typeof value === "object" && value !== null) {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(value).sort()) {
      const item = (value as Record<string, unknown>)[key];
      if (item !== undefined) out[key] = canonical(item);
    }
    return out;
  }
  return value;
}

/**
 * JSON with sorted keys and ISO 8601 dates. The same record always gives the same bytes,
 * so two devices that hold the same document compute the same digests.
 */
export function canonicalJson(value: unknown): Blob {
  return new Blob([JSON.stringify(canonical(value), null, 2)], { type: "application/json" });
}

/** The page record as stored remotely: storage paths point into the remote layout. */
export function remotePage(page: PageRecord): PageRecord {
  const dir = `documents/${page.documentId}/pages/${page.id}`;
  return {
    ...page,
    originalImagePath: `${dir}/original.jpg`,
    processedImagePath: `${dir}/processed.jpg`,
    thumbnailPath: `${dir}/thumbnail.jpg`,
  };
}

/** The files of one document in the remote layout, without the manifest. */
export async function documentFiles(
  document: DocumentRecord,
  pages: PageRecord[],
  read: (path: string) => Promise<Blob>,
): Promise<{ path: string; data: Blob }[]> {
  const dir = `documents/${document.id}`;
  const files = [{ path: `${dir}/document.json`, data: canonicalJson(document) }];
  const byId = new Map(pages.map((page) => [page.id, page]));
  for (const pageId of document.pageIds) {
    const page = byId.get(pageId);
    if (!page) continue;
    const pageDir = `${dir}/pages/${page.id}`;
    files.push(
      { path: `${pageDir}/page.json`, data: canonicalJson(remotePage(page)) },
      { path: `${pageDir}/original.jpg`, data: await read(page.originalImagePath) },
      { path: `${pageDir}/processed.jpg`, data: await read(page.processedImagePath) },
    );
  }
  return files;
}

export interface Tombstone {
  documentId: string;
  deletedAt: Date;
}

export function tombstoneJson(tombstone: Tombstone): Blob {
  return canonicalJson({
    format: TOMBSTONE_FORMAT,
    version: TOMBSTONE_VERSION,
    documentId: tombstone.documentId,
    deletedAt: tombstone.deletedAt,
  });
}

/** Parses an untrusted tombstone; undefined when it is not valid. */
export function parseTombstone(text: string, documentId: string): Tombstone | undefined {
  try {
    const raw = JSON.parse(text) as Record<string, unknown>;
    if (raw.format !== TOMBSTONE_FORMAT || raw.version !== TOMBSTONE_VERSION) return undefined;
    if (raw.documentId !== documentId || typeof raw.deletedAt !== "string") return undefined;
    const deletedAt = new Date(raw.deletedAt);
    if (Number.isNaN(deletedAt.getTime())) return undefined;
    return { documentId, deletedAt };
  } catch {
    return undefined;
  }
}
