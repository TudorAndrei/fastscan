import {
  downloadModels,
  modelPath,
  modelsPresent,
  sha256Hex,
  ModelIntegrityError,
  type DownloadOptions,
} from "../ocr/models";
import type { BlobStore } from "../storage/blobs";

// A build without generated assets can still use the original local export.
const originalHash = "d4e9d2544a6d04e8a0734aa519367f99d740366c1bdbc5be3a8e9faac01086f6";
export const UVDOC_BYTES = 31_601_376;
const model = { file: "uvdoc.onnx", size: UVDOC_BYTES, sha256: __UVDOC_HASH__ ?? originalHash };
export const UVDOC_PATH = modelPath(model);

export function uvdocPresent(store: BlobStore): Promise<boolean> {
  return modelsPresent(store, [model]);
}

export function downloadUvdoc(options: Omit<DownloadOptions, "entries">): Promise<void> {
  return downloadModels({ ...options, entries: [model] });
}

export async function loadUvdoc(store: BlobStore): Promise<Uint8Array<ArrayBuffer>> {
  const file = await store.get(UVDOC_PATH);
  if (file.size !== model.size) {
    await store.delete(UVDOC_PATH);
    throw new ModelIntegrityError(model.file, "size");
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  const digest = await sha256Hex(bytes);
  // Accept the original local export as well as this build's verified download.
  if (digest !== model.sha256 && digest !== originalHash) {
    await store.delete(UVDOC_PATH);
    throw new ModelIntegrityError(model.file, "digest");
  }
  return bytes;
}
