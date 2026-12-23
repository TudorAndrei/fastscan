/** Wraps JPEG bytes from the engine. */
export function jpegBlob(bytes: Uint8Array): Blob {
  return new Blob([bytes as Uint8Array<ArrayBuffer>], { type: "image/jpeg" });
}
