import { describe, expect, it } from "vitest";
import {
  MODELS,
  ModelIntegrityError,
  downloadModels,
  loadModels,
  modelPath,
  modelsPresent,
  parseManifest,
  sha256Hex,
  verifyModel,
  type ModelEntry,
} from "../src/ocr/models";
import type { BlobStore } from "../src/storage";

/** In-memory BlobStore. */
function memoryStore(): BlobStore & { files: Map<string, Blob> } {
  const files = new Map<string, Blob>();
  return {
    files,
    async put(path, blob) {
      files.set(path, blob);
    },
    async get(path) {
      const blob = files.get(path);
      if (!blob) throw new Error(`file not found: ${path}`);
      return blob;
    },
    async delete(path) {
      files.delete(path);
    },
    async deletePrefix(prefix) {
      for (const key of files.keys()) if (key.startsWith(`${prefix}/`)) files.delete(key);
    },
    async list() {
      return [...files.keys()];
    },
  };
}

const encoder = new TextEncoder();

async function entry(name: ModelEntry["name"], content: string): Promise<ModelEntry> {
  const bytes = encoder.encode(content);
  return {
    name,
    version: "1",
    file: `${name}.bin`,
    url: `https://example.invalid/${name}.bin`,
    size: bytes.byteLength,
    sha256: await sha256Hex(bytes),
  };
}

async function testModels(): Promise<{ entries: ModelEntry[]; content: Map<string, string> }> {
  const content = new Map([
    ["detection.bin", "det"],
    ["recognition.bin", "rec"],
    ["dictionary.bin", "a\nb\n"],
  ]);
  const entries = await Promise.all([
    entry("detection", "det"),
    entry("recognition", "rec"),
    entry("dictionary", "a\nb\n"),
  ]);
  return { entries, content };
}

/** A fetch that serves `files` by name from https://app.test/models/. */
function server(files: Map<string, string>): typeof fetch {
  return (async (input: RequestInfo | URL) => {
    const name = String(input).replace("https://app.test/models/", "");
    const body = files.get(name);
    return body === undefined
      ? new Response("missing", { status: 404 })
      : new Response(encoder.encode(body));
  }) as typeof fetch;
}

const baseUrl = "https://app.test/models/";

describe("model manifest", () => {
  it("lists a detection, a recognition and a dictionary file", () => {
    expect(MODELS.map((m) => m.name).sort()).toEqual(["detection", "dictionary", "recognition"]);
  });

  it("rejects file names that are paths and missing roles", async () => {
    const valid = (await testModels()).entries;
    expect(() => parseManifest({ version: 1, models: valid })).not.toThrow();
    const bad = valid.map((e, i) => (i === 0 ? { ...e, file: "../x.onnx" } : e));
    expect(() => parseManifest({ version: 1, models: bad })).toThrow(/invalid/);
    expect(() => parseManifest({ version: 1, models: valid.slice(1) })).toThrow(/detection/);
  });
});

describe("model verification", () => {
  it("accepts a file with the manifest size and digest", async () => {
    const e = await entry("detection", "det");
    await expect(verifyModel(e, encoder.encode("det"))).resolves.toBeUndefined();
  });

  it("rejects a wrong size and a wrong digest", async () => {
    const e = await entry("detection", "det");
    await expect(verifyModel(e, encoder.encode("detx"))).rejects.toMatchObject({
      name: "ModelIntegrityError",
      reason: "size",
    });
    await expect(verifyModel(e, encoder.encode("dex"))).rejects.toMatchObject({
      name: "ModelIntegrityError",
      reason: "digest",
    });
  });
});

describe("downloadModels", () => {
  it("stores every verified file and reports progress", async () => {
    const { entries, content } = await testModels();
    const store = memoryStore();
    const progress: number[] = [];
    await downloadModels({
      store,
      baseUrl,
      entries,
      fetch: server(content),
      onProgress: (n) => progress.push(n),
    });
    expect(await modelsPresent(store, entries)).toBe(true);
    expect(progress.at(-1)).toBe(entries.reduce((sum, e) => sum + e.size, 0));
    const models = await loadModels(store, entries);
    expect(models.dictionary).toBe("a\nb\n");
  });

  it("does not install a model after cancellation during the last chunk", async () => {
    const { entries, content } = await testModels();
    const store = memoryStore();
    const controller = new AbortController();
    await expect(
      downloadModels({
        store,
        baseUrl,
        entries: [entries[0]!],
        fetch: server(content),
        signal: controller.signal,
        onProgress: () => controller.abort(),
      }),
    ).rejects.toMatchObject({ name: "AbortError" });
    expect(store.files.size).toBe(0);
  });

  it("does not store a file with a wrong digest and deletes an old copy", async () => {
    const { entries, content } = await testModels();
    const store = memoryStore();
    const detection = entries[0]!;
    await store.put(modelPath(detection), new Blob(["old"]));
    content.set("detection.bin", "dex");

    const download = downloadModels({ store, baseUrl, entries, fetch: server(content) });
    await expect(download).rejects.toBeInstanceOf(ModelIntegrityError);
    expect(store.files.has(modelPath(detection))).toBe(false);
    expect(await modelsPresent(store, entries)).toBe(false);
  });
});

describe("loadModels", () => {
  it("deletes a stored file that no longer matches and refuses to load it", async () => {
    const { entries, content } = await testModels();
    const store = memoryStore();
    await downloadModels({ store, baseUrl, entries, fetch: server(content) });
    const recognition = entries[1]!;
    await store.put(modelPath(recognition), new Blob(["rex"]));

    await expect(loadModels(store, entries)).rejects.toMatchObject({
      name: "ModelIntegrityError",
      file: "recognition.bin",
    });
    expect(store.files.has(modelPath(recognition))).toBe(false);
  });
});
