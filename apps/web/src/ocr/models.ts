// OCR manifest and shared model download, storage and integrity checks.
// The files come from the app's own origin (`<base>models/<file>`), so the CSP needs no new
// connect-src host. A file is stored only when its size and SHA-256 digest match the manifest,
// and checked again before it is loaded; a file that does not match is deleted.

import manifestJson from "$models/manifest.json";
import type { BlobStore } from "../storage/blobs";

export type ModelFile = Pick<ModelEntry, "file" | "size" | "sha256">;

export type ModelRole = "detection" | "recognition" | "dictionary";

export interface ModelEntry {
  name: ModelRole;
  version: string;
  /** Plain file name, never a path. */
  file: string;
  /** Upstream URL; the app downloads from its own origin instead. */
  url: string;
  size: number;
  /** Lowercase hexadecimal SHA-256. */
  sha256: string;
}

const ROLES = ["detection", "recognition", "dictionary"] as const satisfies readonly ModelRole[];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseEntry(value: unknown): ModelEntry {
  if (!isRecord(value)) throw new Error("invalid model manifest entry");
  const { name, version, file, url, size, sha256 } = value;
  const role = ROLES.find((r) => r === name);
  if (
    role === undefined ||
    typeof version !== "string" ||
    typeof file !== "string" ||
    !/^[A-Za-z0-9_-][A-Za-z0-9._-]*$/.test(file) ||
    typeof url !== "string" ||
    typeof size !== "number" ||
    !Number.isSafeInteger(size) ||
    size <= 0 ||
    typeof sha256 !== "string" ||
    !/^[0-9a-f]{64}$/.test(sha256)
  ) {
    throw new Error(`invalid model manifest entry: ${String(file)}`);
  }
  return { name: role, version, file, url, size, sha256 };
}

/** Parses the manifest; every role must have exactly one file. */
export function parseManifest(json: unknown): ModelEntry[] {
  if (!isRecord(json) || json.version !== 1 || !Array.isArray(json.models)) {
    throw new Error("invalid model manifest");
  }
  const entries = json.models.map(parseEntry);
  for (const role of ROLES) {
    if (entries.filter((e) => e.name === role).length !== 1) {
      throw new Error(`the model manifest needs one ${role} file`);
    }
  }
  return entries;
}

/** The manifest that ships with this build (repository `models/manifest.json`). */
export const MODELS: readonly ModelEntry[] = parseManifest(manifestJson);

/** Total download size in bytes. */
export const MODELS_SIZE = MODELS.reduce((sum, entry) => sum + entry.size, 0);

/** Storage path of a model file. */
export function modelPath(entry: ModelFile): string {
  return `models/${entry.file}`;
}

/** A model file does not match the manifest. */
export class ModelIntegrityError extends Error {
  override readonly name = "ModelIntegrityError";

  constructor(
    readonly file: string,
    readonly reason: "size" | "digest",
  ) {
    super(
      reason === "size"
        ? `The model file ${file} has the wrong size.`
        : `The model file ${file} is damaged: its SHA-256 digest does not match.`,
    );
  }
}

export async function sha256Hex(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** Rejects with ModelIntegrityError when `bytes` does not match `entry`. */
export async function verifyModel(entry: ModelFile, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
  if (bytes.byteLength !== entry.size) throw new ModelIntegrityError(entry.file, "size");
  if ((await sha256Hex(bytes)) !== entry.sha256)
    throw new ModelIntegrityError(entry.file, "digest");
}

export function modelBaseUrl(): string {
  return new URL(`${import.meta.env.BASE_URL}models/`, location.href).href;
}

export interface DownloadOptions {
  store: BlobStore;
  /** Directory URL that holds the model files, ending in "/". */
  baseUrl: string;
  fetch?: typeof fetch;
  /** Bytes received so far across the selected files. */
  onProgress?: (received: number) => void;
  signal?: AbortSignal;
  entries?: readonly ModelFile[];
}

async function readBody(
  response: Response,
  expected: number,
  onChunk: (length: number) => void,
): Promise<Uint8Array<ArrayBuffer>> {
  if (!response.body) return new Uint8Array(await response.arrayBuffer());
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let length = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    length += value.byteLength;
    // Reject oversized downloads before allocating a buffer for the excess.
    if (length > expected) {
      await reader.cancel();
      return new Uint8Array(0);
    }
    chunks.push(value);
    onChunk(value.byteLength);
  }
  const bytes = new Uint8Array(length);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return bytes;
}

/**
 * Downloads every model file, verifies it and stores it. A file that does not match the
 * manifest is not stored, and any stored copy of it is deleted.
 */
export async function downloadModels(options: DownloadOptions): Promise<void> {
  const fetchFn = options.fetch ?? fetch;
  const entries = options.entries ?? MODELS;
  let received = 0;
  for (const entry of entries) {
    const response = await fetchFn(new URL(entry.file, options.baseUrl), {
      signal: options.signal ?? null,
      cache: "no-store",
    });
    if (!response.ok) {
      throw new Error(`Could not download ${entry.file} (HTTP ${response.status}).`);
    }
    const bytes = await readBody(response, entry.size, (n) => {
      received += n;
      options.onProgress?.(received);
    });
    try {
      await verifyModel(entry, bytes);
    } catch (error) {
      await options.store.delete(modelPath(entry));
      throw error;
    }
    options.signal?.throwIfAborted();
    await options.store.put(modelPath(entry), new Blob([bytes]));
  }
}

/** True when every model file is stored with the right size. Digests are checked on load. */
export async function modelsPresent(
  store: BlobStore,
  entries: readonly ModelFile[] = MODELS,
): Promise<boolean> {
  for (const entry of entries) {
    try {
      if ((await store.get(modelPath(entry))).size !== entry.size) return false;
    } catch {
      return false;
    }
  }
  return true;
}

export async function deleteModels(
  store: BlobStore,
  entries: readonly ModelFile[] = MODELS,
): Promise<void> {
  await Promise.all(entries.map((entry) => store.delete(modelPath(entry))));
}

export interface LoadedModels {
  detection: Uint8Array<ArrayBuffer>;
  recognition: Uint8Array<ArrayBuffer>;
  dictionary: string;
}

/**
 * Reads and verifies the stored model files. A file that does not match is deleted and the
 * call rejects with ModelIntegrityError; a missing file rejects with Error.
 */
export async function loadModels(
  store: BlobStore,
  entries: readonly ModelEntry[] = MODELS,
): Promise<LoadedModels> {
  const read = async (role: ModelRole): Promise<Uint8Array<ArrayBuffer>> => {
    const entry = entries.find((e) => e.name === role);
    if (!entry) throw new Error(`the model manifest has no ${role} file`);
    const bytes = new Uint8Array(await (await store.get(modelPath(entry))).arrayBuffer());
    try {
      await verifyModel(entry, bytes);
    } catch (error) {
      await store.delete(modelPath(entry));
      throw error;
    }
    return bytes;
  };
  const [detection, recognition, dictionary] = await Promise.all([
    read("detection"),
    read("recognition"),
    read("dictionary"),
  ]);
  return { detection, recognition, dictionary: new TextDecoder().decode(dictionary) };
}
