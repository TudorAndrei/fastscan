import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import type { DocumentStore } from "../src/lib/contracts";
import type { NewPage } from "../src/lib/types";
import { IdbBlobStore, createDocumentStore, openFastscanDb } from "../src/storage";
import { pendingChanges, synchronize, type SyncReport } from "../src/sync/engine";
import { TOMBSTONE_RETENTION_MS, manifestPath, tombstonePath } from "../src/sync/layout";
import { RemoteError, type RetryOptions } from "../src/sync/remote";
import type { LocalReplica } from "../src/sync/replica";
import { memorySyncState, type SyncState } from "../src/sync/state";
import { MemoryRemote } from "./support/memory-remote";

interface Device {
  store: DocumentStore;
  local: LocalReplica;
  state: SyncState;
  sleeps: number[];
}

function device(): Device {
  const dbName = `fastscan-sync-${crypto.randomUUID()}`;
  const store = createDocumentStore({ dbName, blobs: new IdbBlobStore(openFastscanDb(dbName)) });
  const local = store.syncReplica(
    async (processed) => new Blob([`thumb:${await processed.text()}`]),
  );
  return { store, local, state: memorySyncState(), sleeps: [] };
}

function sync(remote: MemoryRemote, on: Device, now?: Date): Promise<SyncReport> {
  const retry: RetryOptions = {
    attempts: 3,
    baseDelayMs: 10,
    maxDelayMs: 100,
    sleep: async (ms) => void on.sleeps.push(ms),
  };
  return synchronize({
    remote,
    local: on.local,
    state: on.state,
    info: { appVersion: "test-app", engineVersion: "test-engine" },
    retry,
    ...(now ? { now: () => now } : {}),
  });
}

function newPage(tag: string): NewPage {
  return {
    original: new Blob([`original-${tag}`]),
    processed: new Blob([`processed-${tag}`]),
    thumbnail: new Blob([`thumbnail-${tag}`]),
    width: 10,
    height: 20,
    corners: {
      topLeft: { x: 0, y: 0 },
      topRight: { x: 10, y: 0 },
      bottomRight: { x: 10, y: 20 },
      bottomLeft: { x: 0, y: 20 },
    },
    rotation: "none",
    enhancement: { mode: "grayscale", brightness: 0, contrast: 0, sharpen: 1 },
    engineVersion: "test",
  };
}

async function scan(on: Device, title: string, pages = 1): Promise<string> {
  const document = await on.store.createDocument(title);
  for (let i = 0; i < pages; i++) await on.store.addPage(document.id, newPage(`${title}-${i}`));
  return document.id;
}

async function titles(on: Device): Promise<string[]> {
  return (await on.store.listDocuments()).map((document) => document.title).sort();
}

async function processedText(on: Device, documentId: string): Promise<string[]> {
  const pages = await on.store.getPages(documentId);
  return Promise.all(
    pages.map(async (page) => (await on.store.readBlob(page.processedImagePath)).text()),
  );
}

const clean = {
  uploaded: 0,
  downloaded: 0,
  deletedHere: 0,
  deletedRemotely: 0,
  conflicts: 0,
  problems: [],
};

describe("synchronization engine", () => {
  it("uploads a new document in the backup layout and another device downloads it", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const folder = await a.store.createFolder("Taxes");
    const id = await scan(a, "Receipt", 2);
    await a.store.moveToFolder(id, folder.id);
    await a.store.setTags(id, ["2026"]);

    expect(await pendingChanges(a.local, a.state)).toBe(1);
    expect(await sync(remote, a)).toMatchObject({ uploaded: 1, problems: [] });
    expect(await pendingChanges(a.local, a.state)).toBe(0);

    const pages = await a.store.getPages(id);
    const manifest = JSON.parse(await remote.text(manifestPath(id))) as {
      format: string;
      files: { path: string }[];
    };
    expect(manifest.format).toBe("fastscan-backup");
    expect(manifest.files.map((file) => file.path).sort()).toEqual(
      [
        `documents/${id}/document.json`,
        ...pages.flatMap((page) => [
          `documents/${id}/pages/${page.id}/page.json`,
          `documents/${id}/pages/${page.id}/original.jpg`,
          `documents/${id}/pages/${page.id}/processed.jpg`,
        ]),
      ].sort(),
    );
    expect(remote.files.has("folders.json")).toBe(true);

    expect(await sync(remote, b)).toMatchObject({ downloaded: 1, problems: [] });
    const copy = await b.store.getDocument(id);
    expect(copy).toMatchObject({ title: "Receipt", tags: ["2026"], folderId: folder.id });
    expect(await b.store.listFolders()).toMatchObject([{ id: folder.id, name: "Taxes" }]);
    expect(await processedText(b, id)).toEqual(["processed-Receipt-0", "processed-Receipt-1"]);
    // A second run finds nothing to do.
    expect(await sync(remote, b)).toEqual(clean);
  });

  it("sends only the changed files of an edited document", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Letter", 2);
    await sync(remote, a);
    await sync(remote, b);

    await a.store.renameDocument(id, "Letter to the bank");
    remote.calls.length = 0;
    expect(await sync(remote, a)).toMatchObject({ uploaded: 1, problems: [] });
    expect(remote.calls.filter((call) => call.op === "put").map((call) => call.path)).toEqual([
      `documents/${id}/document.json`,
      manifestPath(id),
    ]);

    remote.calls.length = 0;
    expect(await sync(remote, b)).toMatchObject({ downloaded: 1, problems: [] });
    expect((await b.store.getDocument(id))?.title).toBe("Letter to the bank");
    // Page images with the same digest come from local storage, not from the remote.
    expect(remote.calls.filter((call) => call.path.endsWith(".jpg"))).toEqual([]);
    expect(await processedText(b, id)).toEqual(["processed-Letter-0", "processed-Letter-1"]);
  });

  it("keeps both versions when two devices change the same document", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Contract");
    await sync(remote, a);
    await sync(remote, b);

    await a.store.renameDocument(id, "Contract (signed)");
    await b.store.renameDocument(id, "Contract (draft)");
    await sync(remote, a);
    const report = await sync(remote, b);

    expect(report).toMatchObject({ conflicts: 1, downloaded: 1, uploaded: 1, problems: [] });
    expect(await titles(b)).toEqual(["Contract (draft) (conflict copy)", "Contract (signed)"]);
    const [conflict] = await b.state.listConflicts();
    expect(conflict).toMatchObject({ kind: "edited", documentId: id, title: "Contract (draft)" });
    expect(await b.store.getDocument(conflict!.copyId!)).toBeDefined();

    await sync(remote, a);
    expect(await titles(a)).toEqual(await titles(b));
  });

  it("resumes an interrupted upload and never shows half a document to other devices", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Book", 3);

    let puts = 0;
    remote.fault = (op) =>
      op === "put" && ++puts === 5 ? new RemoteError("fatal", "connection closed") : undefined;
    const first = await sync(remote, a);
    expect(first.uploaded).toBe(0);
    expect(first.problems).toMatchObject([{ documentId: id, message: "connection closed" }]);
    expect(remote.files.has(manifestPath(id))).toBe(false);

    expect(await sync(remote, b)).toMatchObject({ downloaded: 0, problems: [] });
    expect(await b.store.listDocuments()).toEqual([]);

    remote.fault = undefined;
    remote.calls.length = 0;
    expect(await sync(remote, a)).toMatchObject({ uploaded: 1, problems: [] });
    // Four files were already there: 10 files and the manifest, minus 4.
    expect(remote.calls.filter((call) => call.op === "put")).toHaveLength(7);

    expect(await sync(remote, b)).toMatchObject({ downloaded: 1, problems: [] });
    expect(await processedText(b, id)).toEqual([
      "processed-Book-0",
      "processed-Book-1",
      "processed-Book-2",
    ]);
  });

  it("changes nothing on the device when a download is interrupted", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Invoice");
    await sync(remote, a);

    remote.fault = (op, path) =>
      op === "get" && path.endsWith("processed.jpg")
        ? new RemoteError("fatal", "reset")
        : undefined;
    const report = await sync(remote, b);
    expect(report.problems).toMatchObject([{ documentId: id }]);
    expect(await b.store.listDocuments()).toEqual([]);
    expect(await b.store.cleanupOrphans()).toBe(0);

    remote.fault = undefined;
    expect(await sync(remote, b)).toMatchObject({ downloaded: 1, problems: [] });
  });

  it("does not make a conflict copy after an interruption between storing and recording", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    await scan(a, "Notes");
    await sync(remote, a);

    // The document is stored, but the run stops before it records the base.
    const putBase = b.state.putBase;
    b.state.putBase = async () => {
      throw new Error("tab closed");
    };
    expect((await sync(remote, b)).problems).toHaveLength(1);
    b.state.putBase = putBase;

    expect(await sync(remote, b)).toMatchObject({ conflicts: 0, problems: [] });
    expect(await titles(b)).toEqual(["Notes"]);
    expect(await pendingChanges(b.local, b.state)).toBe(0);
  });

  it("retries transient errors with backoff", async () => {
    const remote = new MemoryRemote();
    const a = device();
    await scan(a, "Receipt");
    let failures = 0;
    remote.fault = (op) =>
      op === "put" && failures++ < 2 ? new RemoteError("transient", "HTTP 503") : undefined;
    expect(await sync(remote, a)).toMatchObject({ uploaded: 1, problems: [] });
    expect(a.sleeps).toHaveLength(2);
    expect(a.sleeps[1]).toBeGreaterThanOrEqual(a.sleeps[0]! / 2);
  });

  it("stops the run when the credentials are refused", async () => {
    const remote = new MemoryRemote();
    const a = device();
    await scan(a, "Receipt");
    remote.fault = (op) => (op === "put" ? new RemoteError("auth", "HTTP 401") : undefined);
    await expect(sync(remote, a)).rejects.toMatchObject({ kind: "auth" });
    expect(await a.state.getLastSync()).toBeUndefined();
  });

  it("deletes through a tombstone that expires after the retention period", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Old receipt");
    await sync(remote, a);
    await sync(remote, b);

    await a.store.deleteDocument(id);
    expect(await pendingChanges(a.local, a.state)).toBe(1);
    expect(await sync(remote, a)).toMatchObject({ deletedRemotely: 1, problems: [] });
    expect([...remote.files.keys()].filter((path) => path.startsWith("documents/"))).toEqual([]);
    expect(remote.files.has(tombstonePath(id))).toBe(true);

    expect(await sync(remote, b)).toMatchObject({ deletedHere: 1, problems: [] });
    expect(await b.store.listDocuments()).toEqual([]);

    await sync(remote, b, new Date(Date.now() + TOMBSTONE_RETENTION_MS / 2));
    expect(remote.files.has(tombstonePath(id))).toBe(true);
    await sync(remote, b, new Date(Date.now() + TOMBSTONE_RETENTION_MS + 60_000));
    expect(remote.files.has(tombstonePath(id))).toBe(false);
  });

  it("keeps a document that one device deleted and another changed", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Lease");
    await sync(remote, a);
    await sync(remote, b);

    await a.store.deleteDocument(id);
    await b.store.renameDocument(id, "Lease 2027");
    await sync(remote, a);
    const report = await sync(remote, b);

    expect(report).toMatchObject({ uploaded: 1, deletedHere: 0, conflicts: 1, problems: [] });
    expect((await b.state.listConflicts())[0]).toMatchObject({ kind: "deletedRemotely" });
    expect(remote.files.has(tombstonePath(id))).toBe(false);
    await sync(remote, a);
    expect(await titles(a)).toEqual(["Lease 2027"]);
  });

  it("restores a document that this device deleted while another device changed it", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Warranty");
    await sync(remote, a);
    await sync(remote, b);

    await b.store.renameDocument(id, "Warranty (TV)");
    await sync(remote, b);
    await a.store.deleteDocument(id);
    const report = await sync(remote, a);

    expect(report).toMatchObject({ downloaded: 1, deletedRemotely: 0, conflicts: 1, problems: [] });
    expect(await titles(a)).toEqual(["Warranty (TV)"]);
    expect((await a.state.listConflicts())[0]).toMatchObject({
      kind: "deletedLocally",
      documentId: id,
    });
  });

  it("rejects a remote document whose files do not match its manifest", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const id = await scan(a, "Passport");
    await sync(remote, a);
    const page = (await a.store.getPages(id))[0]!;
    await remote.write(`documents/${id}/pages/${page.id}/processed.jpg`, "processed-Passpor!");

    const report = await sync(remote, b);
    expect(report.downloaded).toBe(0);
    expect(report.problems[0]?.message).toMatch(/incomplete/);
    expect(await b.store.listDocuments()).toEqual([]);
  });

  it("never reads a file outside the document that a manifest lists", async () => {
    const remote = new MemoryRemote();
    const b = device();
    const id = "evil";
    await remote.write(
      manifestPath(id),
      JSON.stringify({
        format: "fastscan-backup",
        version: 1,
        createdAt: new Date().toISOString(),
        appVersion: "x",
        engineVersion: "x",
        files: [{ path: "documents/other/document.json", size: 2, sha256: "0".repeat(64) }],
      }),
    );
    const report = await sync(remote, b);
    expect(report.problems[0]?.message).toMatch(/outside the document/);
    expect(remote.calls.some((call) => call.path === "documents/other/document.json")).toBe(false);
    expect(await b.store.listDocuments()).toEqual([]);
  });

  it("merges folders and keeps renames and deletions", async () => {
    const remote = new MemoryRemote();
    const a = device();
    const b = device();
    const taxes = await a.store.createFolder("Taxes");
    const work = await a.store.createFolder("Work");
    await sync(remote, a);
    await sync(remote, b);

    await b.store.renameFolder(taxes.id, "Taxes 2026");
    await a.store.deleteFolder(work.id);
    await a.store.createFolder("Home");
    await sync(remote, a);
    await sync(remote, b);
    await sync(remote, a);

    const names = async (on: Device) => (await on.store.listFolders()).map((folder) => folder.name);
    expect(await names(a)).toEqual(["Home", "Taxes 2026"]);
    expect(await names(b)).toEqual(["Home", "Taxes 2026"]);
  });
});
