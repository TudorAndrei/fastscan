/** Cache where the service worker keeps photos from the Web Share Target (src/sw.ts). */
export const SHARE_CACHE = "fastscan-share-target";
/** Response header of each cached photo: the time the service worker received the share. */
export const SHARE_RECEIVED_HEADER = "x-received-at";

/** The formats that the scanner engine decodes, as in the manifest's `share_target`. */
const SHARED_TYPES: readonly string[] = ["image/jpeg", "image/png", "image/webp"];
/** Most photos that one share imports. */
export const MAX_SHARED_FILES = 50;
/** Largest shared photo, as for a page image in a backup (spec section 13.3). */
export const MAX_SHARED_BYTES = 64 * 1024 ** 2;
/** Largest total size of the photos of one share. */
export const MAX_SHARE_TOTAL_BYTES = 512 * 1024 ** 2;
/** A share that the user did not confirm or cancel within this time is deleted. */
export const MAX_SHARE_AGE_MS = 60 * 60 * 1000;

/**
 * The shared values that the app can import: photos of a supported type and size, at most
 * MAX_SHARED_FILES and MAX_SHARE_TOTAL_BYTES in total, in their order. Any page can send a form
 * to the share target, so the limits bound what such a form can store until the user answers.
 */
export function acceptedSharedFiles(values: readonly unknown[]): File[] {
  const accepted: File[] = [];
  let total = 0;
  for (const value of values) {
    if (accepted.length === MAX_SHARED_FILES) break;
    if (
      !(value instanceof File) ||
      !SHARED_TYPES.includes(value.type) ||
      value.size === 0 ||
      value.size > MAX_SHARED_BYTES ||
      total + value.size > MAX_SHARE_TOTAL_BYTES
    ) {
      continue;
    }
    accepted.push(value);
    total += value.size;
  }
  return accepted;
}

/**
 * True when the service worker can keep a share with this `Request.referrer`. The OS sends a
 * share with no referrer; a page of another origin sends its own. A page can hide its referrer,
 * so this check does not replace the confirmation in the library.
 */
export function isShareReferrerAllowed(referrer: string, appOrigin: string): boolean {
  if (referrer === "") return true;
  try {
    return new URL(referrer).origin === appOrigin;
  } catch {
    return false;
  }
}

/** True when a share received at `receivedAt` (ms since the epoch) is too old, or has no valid time. */
export function isShareExpired(receivedAt: number, now: number): boolean {
  return !Number.isFinite(receivedAt) || now - receivedAt > MAX_SHARE_AGE_MS;
}
