// The model is a separate, optional user import. No image or model is uploaded.
import { sha256Hex } from "../ocr/models";
import type { BlobStore } from "../storage/blobs";

export const UVDOC_PATH = "models/uvdoc.onnx";
export const UVDOC_BYTES = 31_601_376;
export const UVDOC_SHA256 = "d4e9d2544a6d04e8a0734aa519367f99d740366c1bdbc5be3a8e9faac01086f6";

export async function uvdocPresent(store: BlobStore): Promise<boolean> {
  try {
    return (await store.get(UVDOC_PATH)).size === UVDOC_BYTES;
  } catch {
    return false;
  }
}

async function verified(file: Blob): Promise<Uint8Array<ArrayBuffer>> {
  if (file.size !== UVDOC_BYTES) throw new Error("Select the FastScan export of uvdoc.onnx.");
  const bytes = new Uint8Array(await file.arrayBuffer());
  if ((await sha256Hex(bytes)) !== UVDOC_SHA256) {
    throw new Error("The UVDoc model failed verification. Select a new copy of uvdoc.onnx.");
  }
  return bytes;
}

export async function installUvdoc(store: BlobStore, file: Blob): Promise<void> {
  const bytes = await verified(file);
  await store.put(UVDOC_PATH, new Blob([bytes]));
}

export async function loadUvdoc(store: BlobStore): Promise<Uint8Array<ArrayBuffer>> {
  const file = await store.get(UVDOC_PATH);
  try {
    return await verified(file);
  } catch (error) {
    await store.delete(UVDOC_PATH);
    throw error;
  }
}
