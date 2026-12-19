import "fake-indexeddb/auto";
import { expect, it } from "vitest";
import { IdbBlobStore, openFastscanDb } from "../src/storage";
import {
  UVDOC_BYTES,
  UVDOC_PATH,
  downloadUvdoc,
  loadUvdoc,
  uvdocPresent,
} from "../src/uvdoc/model";

it("rejects a damaged UVDoc file before installation and after storage", async () => {
  const store = new IdbBlobStore(openFastscanDb(crypto.randomUUID()));
  const damaged = new Blob([new Uint8Array(UVDOC_BYTES)]);
  await expect(
    downloadUvdoc({
      store,
      baseUrl: "https://app.test/scanner/models/",
      fetch: async (url) => {
        expect(String(url)).toBe("https://app.test/scanner/models/uvdoc.onnx");
        return new Response(damaged);
      },
    }),
  ).rejects.toMatchObject({ reason: "digest" });
  expect(await uvdocPresent(store)).toBe(false);
  await store.put(UVDOC_PATH, damaged);
  await expect(loadUvdoc(store)).rejects.toMatchObject({ reason: "digest" });
  expect(await uvdocPresent(store)).toBe(false);
});
