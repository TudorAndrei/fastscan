// Synchronization engine (spec section 13.4).
//
// One run compares, for each document, three versions: the local one, the remote one and the
// base (the version both sides had after the last sync, kept in SyncState). Local changes are
// found by `updatedAt`, remote changes by the etag of the document's manifest.
//
// Safety rules:
// - The unit of change is one document. Its manifest is written last and read first.
// - Everything downloaded is untrusted: the engine builds a one-document backup archive from
//   the remote files and runs the backup validation (backup.ts) before it stores anything.
// - A change never silently overwrites another change: when both sides changed a document,
//   the local version is kept as a copy and the conflict is listed for the user.
// - A deletion never wins over a change.
// - The work list is derived from persisted state, so an interrupted run resumes: the next run
//   finds the same differences and skips files that it already uploaded.

import type { BackupInfo, FolderRecord } from "../lib/types";
import {
  BACKUP_FORMAT,
  BACKUP_LIMITS,
  BACKUP_VERSION,
  BackupError,
  FOLDERS,
  MANIFEST,
  parseFolders,
  parseManifest,
  readBackup,
  sha256,
  type Manifest,
  type ManifestFile,
} from "../storage/backup";
import { writeZip } from "../storage/zip";
import {
  FOLDERS_PATH,
  TOMBSTONE_RETENTION_MS,
  canonicalJson,
  documentOf,
  documentPrefix,
  manifestOf,
  manifestPath,
  parseTombstone,
  tombstoneOf,
  tombstoneJson,
  tombstonePath,
} from "./layout";
import {
  DEFAULT_RETRY,
  RemoteError,
  pool,
  withRetry,
  type RemoteEntry,
  type RemoteStore,
  type RetryOptions,
} from "./remote";
import type { LocalDocument, LocalReplica } from "./replica";
import type { DocumentBase, SyncConflict, SyncState } from "./state";

/** A tombstone file is small; a larger one is not valid. */
const TOMBSTONE_BYTES = 4096;
/** Most files in one document: the manifest, document.json and three files per page. */
const MAX_DOCUMENT_FILES = 2 + 3 * BACKUP_LIMITS.pagesPerDocument;

export interface SyncOptions {
  remote: RemoteStore;
  local: LocalReplica;
  state: SyncState;
  /** Versions written into the manifests. */
  info: BackupInfo;
  /** Documents synchronized at the same time. Default 3. */
  concurrency?: number;
  retry?: RetryOptions;
  now?: () => Date;
}

export interface SyncProblem {
  documentId: string;
  title: string;
  message: string;
}

export interface SyncReport {
  uploaded: number;
  downloaded: number;
  deletedHere: number;
  deletedRemotely: number;
  /** New conflicts in this run. */
  conflicts: number;
  /** Documents that the next run tries again. */
  problems: SyncProblem[];
}

/** The document changed while the engine worked on it; the next run tries again. */
export class SyncDeferred extends Error {
  constructor(message: string) {
    super(message);
    this.name = "SyncDeferred";
  }
}

type Action =
  | "none"
  | "push"
  | "pull"
  | "reconcile"
  | "deleteLocal"
  | "deleteRemote"
  | "keepLocal"
  | "restoreLocal"
  | "forget";

/** The three-way decision for one document. */
export function decide(
  local: LocalDocument | undefined,
  base: DocumentBase | undefined,
  remote: RemoteEntry | undefined,
): Action {
  const localChanged =
    local !== undefined &&
    (base === undefined || local.updatedAt.getTime() !== base.localUpdatedAt);
  const remoteChanged =
    remote !== undefined && (base === undefined || remote.etag !== base.manifestEtag);
  if (local && remote) {
    if (localChanged && remoteChanged) return "reconcile";
    if (localChanged) return "push";
    return remoteChanged ? "pull" : "none";
  }
  if (local) {
    if (base === undefined) return "push";
    // Deleted on another device. A deletion never wins over a change.
    return localChanged ? "keepLocal" : "deleteLocal";
  }
  if (remote) {
    if (base === undefined) return "pull";
    return remoteChanged ? "restoreLocal" : "deleteRemote";
  }
  return base ? "forget" : "none";
}

/** Local changes that the next run uploads: changed or new documents and deletions. */
export async function pendingChanges(local: LocalReplica, state: SyncState): Promise<number> {
  const [documents, bases] = await Promise.all([local.listDocuments(), state.listBases()]);
  const byId = new Map(bases.map((base) => [base.id, base]));
  let count = 0;
  for (const document of documents) {
    const base = byId.get(document.id);
    if (base === undefined || base.localUpdatedAt !== document.updatedAt.getTime()) count += 1;
    byId.delete(document.id);
  }
  return count + byId.size;
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function readText(blob: Blob, limit: number, what: string): Promise<string> {
  if (blob.size > limit) throw new BackupError(`${what} is too large`);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(await blob.arrayBuffer());
  } catch {
    throw new BackupError(`${what} is not UTF-8 text`);
  }
}

function parseJson(text: string, what: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    throw new BackupError(`${what} is not valid JSON`);
  }
}

/** File digests, by path. */
function digests(files: readonly ManifestFile[]): Map<string, string> {
  return new Map(files.map((file) => [file.path, file.sha256]));
}

function sameFiles(a: readonly ManifestFile[], b: readonly ManifestFile[]): boolean {
  if (a.length !== b.length) return false;
  const other = digests(b);
  return a.every((file) => other.get(file.path) === file.sha256);
}

export async function synchronize(options: SyncOptions): Promise<SyncReport> {
  const { remote, local, state, info } = options;
  const retryOptions = options.retry ?? DEFAULT_RETRY;
  const now = options.now ?? (() => new Date());
  const retry = <T>(fn: () => Promise<T>) => withRetry(fn, retryOptions);
  const report: SyncReport = {
    uploaded: 0,
    downloaded: 0,
    deletedHere: 0,
    deletedRemotely: 0,
    conflicts: 0,
    problems: [],
  };

  // ---- Remote view, kept up to date with this run's own writes ----

  const entries = new Map<string, RemoteEntry>();
  for (const entry of await retry(() => remote.list())) entries.set(entry.path, entry);

  const manifests = () => {
    const map = new Map<string, RemoteEntry>();
    for (const [path, entry] of entries) {
      const id = manifestOf(path);
      if (id) map.set(id, entry);
    }
    return map;
  };

  const filesOf = (documentId: string) =>
    [...entries.values()].filter((entry) => entry.path.startsWith(documentPrefix(documentId)));

  async function put(path: string, data: Blob, ifMatch?: string | null): Promise<string> {
    const etag = await retry(() => remote.put(path, data, ifMatch));
    entries.set(path, { path, etag, size: data.size });
    return etag;
  }

  async function remove(path: string, ifMatch?: string): Promise<void> {
    await retry(() => remote.delete(path, ifMatch));
    entries.delete(path);
    await state.deleteFile(path);
  }

  // ---- Remote reads, all validated ----

  async function readManifest(documentId: string): Promise<{ manifest: Manifest; etag: string }> {
    const file = await retry(() => remote.get(manifestPath(documentId)));
    const text = await readText(file.data, BACKUP_LIMITS.jsonBytes, "the document manifest");
    const manifest = parseManifest(parseJson(text, "the document manifest"));
    if (manifest.files.length > MAX_DOCUMENT_FILES) {
      throw new BackupError("the document manifest lists too many files");
    }
    const prefix = documentPrefix(documentId);
    for (const listed of manifest.files) {
      // Never follow a path outside the document's own directory.
      if (!listed.path.startsWith(prefix) || documentOf(listed.path) !== documentId) {
        throw new BackupError(`${listed.path} is outside the document`);
      }
      if (listed.path === manifestPath(documentId)) {
        throw new BackupError("the manifest lists itself");
      }
    }
    return { manifest, etag: file.etag };
  }

  /** The local document's files with digests, or undefined when it no longer exists. */
  async function exportLocal(documentId: string) {
    const exported = await local.exportDocument(documentId);
    if (!exported) return undefined;
    const files = await Promise.all(
      exported.files.map(async (file) => ({
        ...file,
        sha256: await sha256(file.data),
      })),
    );
    return { record: exported.record, files };
  }

  // ---- Document actions ----

  async function push(documentId: string, ifMatch: string | null): Promise<void> {
    const exported = await exportLocal(documentId);
    if (!exported) throw new SyncDeferred("the document was deleted during synchronization");
    // A document that comes back after a deletion: first the tombstone goes, so that the
    // tombstone clean-up of another device does not delete the new files.
    if (entries.has(tombstonePath(documentId))) await remove(tombstonePath(documentId));
    for (const file of exported.files) {
      const known = await state.getFile(file.path);
      const current = entries.get(file.path);
      // Resume: this exact content is already at this path.
      if (known && current && known.sha256 === file.sha256 && known.etag === current.etag) continue;
      const etag = await put(file.path, file.data);
      await state.putFile({ path: file.path, sha256: file.sha256, etag });
    }
    const manifest: Manifest = {
      format: BACKUP_FORMAT,
      version: BACKUP_VERSION,
      createdAt: now().toISOString(),
      appVersion: info.appVersion,
      engineVersion: info.engineVersion,
      files: exported.files.map((file) => ({
        path: file.path,
        size: file.data.size,
        sha256: file.sha256,
      })),
    };
    let etag: string;
    try {
      // The commit point.
      etag = await put(manifestPath(documentId), canonicalJson(manifest), ifMatch);
    } catch (error) {
      if (error instanceof RemoteError && error.kind === "precondition") {
        throw new SyncDeferred("another device changed the document at the same time");
      }
      throw error;
    }
    await state.putBase({
      id: documentId,
      localUpdatedAt: exported.record.updatedAt.getTime(),
      manifestEtag: etag,
    });
    report.uploaded += 1;
    // Files of removed pages, and a tombstone from an earlier deletion.
    const listed = new Set([...manifest.files.map((file) => file.path), manifestPath(documentId)]);
    for (const entry of filesOf(documentId)) {
      if (!listed.has(entry.path)) await remove(entry.path);
    }
  }

  async function pull(
    documentId: string,
    expectedUpdatedAt: number | null,
    read?: { manifest: Manifest; etag: string },
  ): Promise<void> {
    const { manifest, etag } = read ?? (await readManifest(documentId));
    // Reuse local files with the same digest instead of downloading them again.
    const reuse = new Map<string, Blob>();
    if (expectedUpdatedAt !== null) {
      for (const file of (await exportLocal(documentId))?.files ?? []) {
        reuse.set(file.sha256, file.data);
      }
    }
    const files = [];
    for (const listed of manifest.files) {
      const limit = listed.path.endsWith(".json")
        ? BACKUP_LIMITS.jsonBytes
        : BACKUP_LIMITS.imageBytes;
      if (listed.size > limit) throw new BackupError(`${listed.path} is too large`);
      let data = reuse.get(listed.sha256);
      if (!data) {
        data = (await retry(() => remote.get(listed.path))).data;
        if (data.size !== listed.size) {
          throw new SyncDeferred(
            "the remote document is incomplete; another device may be writing it",
          );
        }
      }
      files.push({ path: listed.path, data });
    }
    // A one-document backup archive, checked like any backup before it is stored.
    const folders = canonicalJson(await local.listFolders());
    const archiveManifest: Manifest = {
      ...manifest,
      files: [
        ...manifest.files,
        { path: FOLDERS, size: folders.size, sha256: await sha256(folders) },
      ],
    };
    const archive = await writeZip([
      { path: MANIFEST, data: canonicalJson(archiveManifest) },
      { path: FOLDERS, data: folders },
      ...files,
    ]);
    let backup;
    try {
      backup = await readBackup(archive);
    } catch (error) {
      if (error instanceof BackupError && error.message.includes("digest mismatch")) {
        throw new SyncDeferred(
          "the remote document is incomplete; another device may be writing it",
        );
      }
      throw error;
    }
    const document = backup.documents[0];
    if (backup.documents.length !== 1 || !document || document.record.id !== documentId) {
      throw new BackupError("the remote document does not match its directory");
    }
    if (!(await local.applyDocument(document, expectedUpdatedAt))) {
      throw new SyncDeferred("the document changed on this device during synchronization");
    }
    await state.putBase({
      id: documentId,
      localUpdatedAt: document.record.updatedAt.getTime(),
      manifestEtag: etag,
    });
    for (const listed of manifest.files) {
      const entry = entries.get(listed.path);
      if (entry)
        await state.putFile({ path: listed.path, sha256: listed.sha256, etag: entry.etag });
    }
    report.downloaded += 1;
  }

  async function addConflict(conflict: Omit<SyncConflict, "id" | "detectedAt">): Promise<void> {
    await state.addConflict({
      ...conflict,
      id: crypto.randomUUID(),
      detectedAt: now().toISOString(),
    });
    report.conflicts += 1;
  }

  /** Both sides changed the document. */
  async function reconcile(document: LocalDocument): Promise<void> {
    const read = await readManifest(document.id);
    const exported = await exportLocal(document.id);
    if (!exported) throw new SyncDeferred("the document was deleted during synchronization");
    const localFiles = exported.files.map((file) => ({
      path: file.path,
      size: file.data.size,
      sha256: file.sha256,
    }));
    if (sameFiles(localFiles, read.manifest.files)) {
      // The same content on both sides, for example after an interrupted run.
      await state.putBase({
        id: document.id,
        localUpdatedAt: document.updatedAt.getTime(),
        manifestEtag: read.etag,
      });
      return;
    }
    const updatedAt = document.updatedAt.getTime();
    const earlier = (await state.listConflicts()).find(
      (conflict) =>
        conflict.kind === "edited" &&
        conflict.documentId === document.id &&
        conflict.remoteEtag === read.etag &&
        conflict.localUpdatedAt === updatedAt,
    );
    if (!earlier) {
      // Keep this device's version as a copy; the document id keeps the remote version.
      const copyId = await local.copyDocument(document.id, `${document.title} (conflict copy)`);
      await addConflict({
        kind: "edited",
        documentId: document.id,
        copyId,
        title: document.title,
        remoteEtag: read.etag,
        localUpdatedAt: updatedAt,
      });
    }
    await pull(document.id, updatedAt, read);
  }

  async function deleteRemote(documentId: string, base: DocumentBase): Promise<void> {
    await put(tombstonePath(documentId), tombstoneJson({ documentId, deletedAt: now() }));
    try {
      await remove(manifestPath(documentId), base.manifestEtag);
    } catch (error) {
      if (error instanceof RemoteError && error.kind === "precondition") {
        throw new SyncDeferred("another device changed the document; it is restored");
      }
      throw error;
    }
    await state.deleteBase(documentId);
    report.deletedRemotely += 1;
    for (const entry of filesOf(documentId)) await remove(entry.path);
  }

  async function run(
    documentId: string,
    document: LocalDocument | undefined,
    base: DocumentBase | undefined,
    manifest: RemoteEntry | undefined,
  ): Promise<void> {
    const action = decide(document, base, manifest);
    switch (action) {
      case "none":
        return;
      case "push":
        return push(documentId, base?.manifestEtag ?? (manifest ? manifest.etag : null));
      case "pull":
        return pull(documentId, document ? document.updatedAt.getTime() : null);
      case "reconcile":
        return reconcile(document!);
      case "deleteLocal":
        if (!(await local.deleteDocument(documentId, document!.updatedAt.getTime()))) {
          throw new SyncDeferred("the document changed on this device during synchronization");
        }
        await state.deleteBase(documentId);
        report.deletedHere += 1;
        return;
      case "keepLocal":
        await addConflict({
          kind: "deletedRemotely",
          documentId,
          title: document!.title,
          remoteEtag: "",
          localUpdatedAt: document!.updatedAt.getTime(),
        });
        return push(documentId, null);
      case "restoreLocal":
        await pull(documentId, null);
        await addConflict({
          kind: "deletedLocally",
          documentId,
          title:
            (await local.listDocuments()).find((d) => d.id === documentId)?.title ?? documentId,
          remoteEtag: manifest!.etag,
          localUpdatedAt: 0,
        });
        return;
      case "deleteRemote":
        return deleteRemote(documentId, base!);
      case "forget":
        await state.deleteBase(documentId);
        return;
    }
  }

  // ---- Folders: a three-way merge of folders.json ----

  async function syncFolders(): Promise<void> {
    const entry = entries.get(FOLDERS_PATH);
    const base = (await state.getFolders()) ?? { etag: null, folders: {} };
    let remoteFolders: FolderRecord[] = [];
    let etag: string | null = null;
    if (entry) {
      const file = await retry(() => remote.get(FOLDERS_PATH));
      remoteFolders = parseFolders(
        parseJson(
          await readText(file.data, BACKUP_LIMITS.jsonBytes, "folders.json"),
          "folders.json",
        ),
      );
      etag = file.etag;
    }
    const localFolders = await local.listFolders();
    const localById = new Map(localFolders.map((folder) => [folder.id, folder]));
    const remoteIds = new Set(remoteFolders.map((folder) => folder.id));
    const merged = new Map<string, FolderRecord>();
    for (const folder of remoteFolders) {
      const mine = localById.get(folder.id);
      if (mine) {
        // A local rename since the last sync wins; otherwise the remote name.
        const name = mine.name !== base.folders[folder.id] ? mine.name : folder.name;
        merged.set(folder.id, { ...folder, name });
        if (name !== mine.name) await local.putFolder({ ...mine, name });
      } else if (!(folder.id in base.folders)) {
        merged.set(folder.id, folder);
        await local.putFolder(folder);
      }
      // Otherwise this device deleted it.
    }
    for (const folder of localFolders) {
      if (remoteIds.has(folder.id)) continue;
      if (folder.id in base.folders) await local.deleteFolder(folder.id);
      else merged.set(folder.id, folder);
    }
    const list = [...merged.values()].sort((a, b) => a.id.localeCompare(b.id));
    const changed =
      list.length !== remoteFolders.length ||
      list.some((folder) => {
        const other = remoteFolders.find((r) => r.id === folder.id);
        return other === undefined || other.name !== folder.name;
      });
    if (changed) {
      try {
        etag = await put(FOLDERS_PATH, canonicalJson(list), etag);
      } catch (error) {
        if (error instanceof RemoteError && error.kind === "precondition") return;
        throw error;
      }
    }
    await state.putFolders({
      etag,
      folders: Object.fromEntries(list.map((folder) => [folder.id, folder.name])),
    });
  }

  // ---- Tombstones: finish interrupted deletions and expire old tombstones ----

  async function cleanTombstones(): Promise<void> {
    const live = manifests();
    for (const [path, entry] of Array.from(entries)) {
      const documentId = tombstoneOf(path);
      if (!documentId || live.has(documentId)) continue;
      let deletedAt: number | undefined;
      const known = await state.getFile(path);
      if (known && known.etag === entry.etag && known.deletedAt !== undefined) {
        deletedAt = known.deletedAt;
      } else {
        const file = await retry(() => remote.get(path));
        const text = file.data.size <= TOMBSTONE_BYTES ? await file.data.text() : "";
        deletedAt = parseTombstone(text, documentId)?.deletedAt.getTime();
        if (deletedAt !== undefined) {
          await state.putFile({ path, sha256: "", etag: file.etag, deletedAt });
        }
      }
      // Files that an interrupted deletion left behind.
      // Only the version seen in the listing: a device that restores the document may write now.
      for (const leftover of filesOf(documentId)) {
        await remove(leftover.path, leftover.etag).catch((error: unknown) => {
          if (!(error instanceof RemoteError && error.kind === "precondition")) throw error;
        });
      }
      if (deletedAt === undefined || now().getTime() - deletedAt > TOMBSTONE_RETENTION_MS) {
        await remove(path);
      }
    }
  }

  // ---- The run ----

  try {
    await syncFolders();
  } catch (error) {
    if (error instanceof RemoteError && error.kind === "auth") throw error;
    report.problems.push({ documentId: "", title: "Folders", message: message(error) });
  }

  const conflictsBefore = report.conflicts;
  const done = new Set<string>();
  for (let pass = 0; pass < 2; pass++) {
    const [documents, bases] = await Promise.all([local.listDocuments(), state.listBases()]);
    const localById = new Map(documents.map((document) => [document.id, document]));
    const baseById = new Map(bases.map((base) => [base.id, base]));
    const remoteById = manifests();
    const ids = [...new Set([...localById.keys(), ...baseById.keys(), ...remoteById.keys()])];
    const work = ids.filter(
      (id) =>
        !done.has(id) && decide(localById.get(id), baseById.get(id), remoteById.get(id)) !== "none",
    );
    for (const id of work) done.add(id);
    const results = await pool(work, options.concurrency ?? 3, (id) =>
      run(id, localById.get(id), baseById.get(id), remoteById.get(id)),
    );
    for (const [index, result] of results.entries()) {
      if (result.status === "fulfilled") continue;
      const error: unknown = result.reason;
      if (error instanceof RemoteError && error.kind === "auth") throw error;
      const id = work[index]!;
      report.problems.push({
        documentId: id,
        title: localById.get(id)?.title ?? id,
        message: message(error),
      });
    }
    // A conflict made a local copy; the second pass uploads it.
    if (report.conflicts === conflictsBefore) break;
  }

  try {
    await cleanTombstones();
  } catch (error) {
    if (error instanceof RemoteError && error.kind === "auth") throw error;
    report.problems.push({ documentId: "", title: "Deleted documents", message: message(error) });
  }

  await state.setLastSync(now());
  return report;
}
