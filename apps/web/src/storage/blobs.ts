import type { FastscanDatabase } from "./db";

/** Binary storage addressed by relative paths such as `documents/a/pages/b/original.jpg`. */
export interface BlobStore {
  /** Creates or replaces the file at `path`. */
  put(path: string, blob: Blob): Promise<void>;
  /** Rejects with Error when the file does not exist. */
  get(path: string): Promise<Blob>;
  /** Removes one file. Missing files are ignored. */
  delete(path: string): Promise<void>;
  /** Removes every file under the directory `prefix` (without trailing slash). */
  deletePrefix(prefix: string): Promise<void>;
  /** All stored document file paths (under `documents/`). */
  list(): Promise<string[]>;
}

const DOCUMENTS_DIR = "documents";

export function pageDir(documentId: string, pageId: string): string {
  return `${DOCUMENTS_DIR}/${documentId}/pages/${pageId}`;
}

export function documentDir(documentId: string): string {
  return `${DOCUMENTS_DIR}/${documentId}`;
}

export function pagePaths(documentId: string, pageId: string) {
  const dir = pageDir(documentId, pageId);
  return {
    original: `${dir}/original.jpg`,
    processed: `${dir}/processed.jpg`,
    thumbnail: `${dir}/thumbnail.jpg`,
  };
}

/** Paths for a new revision of a page's files. */
export function revisionPaths(documentId: string, pageId: string, revision: string) {
  const dir = pageDir(documentId, pageId);
  return {
    original: `${dir}/original-${revision}.jpg`,
    processed: `${dir}/processed-${revision}.jpg`,
    thumbnail: `${dir}/thumbnail-${revision}.jpg`,
  };
}

function splitPath(path: string): string[] {
  const parts = path.split("/");
  if (parts.length === 0 || parts.some((part) => part === "" || part === "." || part === "..")) {
    throw new Error(`invalid storage path: "${path}"`);
  }
  return parts;
}

function isNotFound(error: unknown): boolean {
  return error instanceof DOMException && error.name === "NotFoundError";
}

/** Origin Private File System storage. */
export class OpfsBlobStore implements BlobStore {
  constructor(private readonly root: FileSystemDirectoryHandle) {}

  private async dir(parts: string[], create: boolean): Promise<FileSystemDirectoryHandle> {
    let dir = this.root;
    for (const part of parts) {
      dir = await dir.getDirectoryHandle(part, { create });
    }
    return dir;
  }

  private async parentOf(path: string, create: boolean) {
    const parts = splitPath(path);
    const name = parts.pop();
    if (name === undefined) throw new Error(`invalid storage path: "${path}"`);
    return { parent: await this.dir(parts, create), name };
  }

  async put(path: string, blob: Blob): Promise<void> {
    const { parent, name } = await this.parentOf(path, true);
    const file = await parent.getFileHandle(name, { create: true });
    const writable = await file.createWritable();
    try {
      await writable.write(blob);
      await writable.close();
    } catch (error) {
      await writable.abort().catch(() => undefined);
      throw error;
    }
  }

  async get(path: string): Promise<Blob> {
    try {
      const { parent, name } = await this.parentOf(path, false);
      const file = await parent.getFileHandle(name);
      return await file.getFile();
    } catch (error) {
      if (isNotFound(error)) throw new Error(`file not found: ${path}`);
      throw error;
    }
  }

  async delete(path: string): Promise<void> {
    try {
      const { parent, name } = await this.parentOf(path, false);
      await parent.removeEntry(name);
    } catch (error) {
      if (!isNotFound(error)) throw error;
    }
  }

  async deletePrefix(prefix: string): Promise<void> {
    try {
      const { parent, name } = await this.parentOf(prefix, false);
      await parent.removeEntry(name, { recursive: true });
    } catch (error) {
      if (!isNotFound(error)) throw error;
    }
  }

  async list(): Promise<string[]> {
    const paths: string[] = [];
    const walk = async (dir: FileSystemDirectoryHandle, prefix: string): Promise<void> => {
      for await (const [name, handle] of dir.entries()) {
        const path = prefix === "" ? name : `${prefix}/${name}`;
        if (handle.kind === "directory") await walk(handle, path);
        else paths.push(path);
      }
    };
    try {
      await walk(await this.dir([DOCUMENTS_DIR], false), DOCUMENTS_DIR);
    } catch (error) {
      if (!isNotFound(error)) throw error;
    }
    return paths;
  }
}

/** Fallback storage in the IndexedDB `blobs` object store. */
export class IdbBlobStore implements BlobStore {
  constructor(private readonly db: Promise<FastscanDatabase>) {}

  async put(path: string, blob: Blob): Promise<void> {
    splitPath(path);
    await (await this.db).put("blobs", blob, path);
  }

  async get(path: string): Promise<Blob> {
    const blob = await (await this.db).get("blobs", path);
    if (blob === undefined) throw new Error(`file not found: ${path}`);
    return blob;
  }

  async delete(path: string): Promise<void> {
    await (await this.db).delete("blobs", path);
  }

  async deletePrefix(prefix: string): Promise<void> {
    splitPath(prefix);
    // "0" is the code point after "/", so this range covers every `${prefix}/...` key.
    await (
      await this.db
    ).delete("blobs", IDBKeyRange.bound(`${prefix}/`, `${prefix}0`, false, true));
  }

  async list(): Promise<string[]> {
    // Only document files, as in OpfsBlobStore: model files are not orphans.
    return (await this.db).getAllKeys(
      "blobs",
      IDBKeyRange.bound(`${DOCUMENTS_DIR}/`, `${DOCUMENTS_DIR}0`, false, true),
    );
  }
}

function supportsOpfsWrites(): boolean {
  return (
    typeof navigator !== "undefined" &&
    typeof navigator.storage?.getDirectory === "function" &&
    typeof FileSystemFileHandle !== "undefined" &&
    typeof FileSystemFileHandle.prototype.createWritable === "function"
  );
}

/** Picks OPFS when it can write files, else the IndexedDB fallback. */
export async function detectBlobStore(db: Promise<FastscanDatabase>): Promise<BlobStore> {
  if (supportsOpfsWrites()) {
    try {
      return new OpfsBlobStore(await navigator.storage.getDirectory());
    } catch {
      // Some browsers reject OPFS in private mode; use IndexedDB instead.
    }
  }
  return new IdbBlobStore(db);
}

/** Resolves the backing store once, on first use. */
export class LazyBlobStore implements BlobStore {
  private store: Promise<BlobStore> | undefined;

  constructor(private readonly resolve: () => Promise<BlobStore>) {}

  private backing(): Promise<BlobStore> {
    this.store ??= this.resolve();
    return this.store;
  }

  async put(path: string, blob: Blob): Promise<void> {
    return (await this.backing()).put(path, blob);
  }
  async get(path: string): Promise<Blob> {
    return (await this.backing()).get(path);
  }
  async delete(path: string): Promise<void> {
    return (await this.backing()).delete(path);
  }
  async deletePrefix(prefix: string): Promise<void> {
    return (await this.backing()).deletePrefix(prefix);
  }
  async list(): Promise<string[]> {
    return (await this.backing()).list();
  }
}
