/** Cache where the service worker keeps photos from the Web Share Target (src/sw.ts). */
export const SHARE_CACHE = "fastscan-share-target";

/** The formats that the scanner engine decodes, as in the manifest's `share_target`. */
const SHARED_TYPES: readonly string[] = ["image/jpeg", "image/png", "image/webp"];
/** Most photos that one share imports. */
export const MAX_SHARED_FILES = 50;
/** Largest shared photo, as for a page image in a backup (spec section 13.3). */
export const MAX_SHARED_BYTES = 64 * 1024 ** 2;

/**
 * The shared values that the app imports: photos of a supported type and size, at most
 * MAX_SHARED_FILES. Any page can send a form to the share target (a service worker cannot see
 * where a POST came from), so the limits bound what such a form can add.
 */
export function acceptedSharedFiles(values: readonly unknown[]): File[] {
  return values
    .filter(
      (value): value is File =>
        value instanceof File &&
        SHARED_TYPES.includes(value.type) &&
        value.size > 0 &&
        value.size <= MAX_SHARED_BYTES,
    )
    .slice(0, MAX_SHARED_FILES);
}
