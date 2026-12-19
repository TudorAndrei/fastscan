// Photos that the OS gives to the app: the Web Share Target and file handlers.

import { SHARE_CACHE, SHARE_RECEIVED_HEADER, isShareExpired } from "./share-cache";

const SHARE_PARAM = "share-target";

/**
 * Returns the photos of a share that the service worker kept and that the user did not confirm
 * or cancel yet, or an empty list. The photos stay in the cache until `discardSharedFiles`.
 * Deletes a share older than the age limit. Removes the share parameter from the address.
 */
export async function pendingSharedFiles(now = Date.now()): Promise<File[]> {
  const url = new URL(location.href);
  if (url.searchParams.has(SHARE_PARAM)) {
    url.searchParams.delete(SHARE_PARAM);
    history.replaceState(history.state, "", url);
  }

  // caches.open would make an empty cache, so check first.
  if (!("caches" in globalThis) || !(await caches.has(SHARE_CACHE))) return [];
  const cache = await caches.open(SHARE_CACHE);
  const files: File[] = [];
  for (const request of await cache.keys()) {
    const response = await cache.match(request);
    if (!response) continue;
    if (isShareExpired(Number(response.headers.get(SHARE_RECEIVED_HEADER)), now)) {
      await discardSharedFiles();
      return [];
    }
    const name = decodeURIComponent(response.headers.get("x-file-name") ?? "shared-photo");
    const blob = await response.blob();
    files.push(new File([blob], name, { type: blob.type }));
  }
  if (files.length === 0) await discardSharedFiles();
  return files;
}

/** Deletes the pending share: after the user confirms or cancels it. */
export async function discardSharedFiles(): Promise<void> {
  await caches.delete(SHARE_CACHE);
}

interface LaunchParams {
  readonly files: readonly FileSystemFileHandle[];
}

interface LaunchQueue {
  setConsumer(consumer: (params: LaunchParams) => void): void;
}

/** Calls `consume` with the photos that the app opened through its file handlers. */
export function onLaunchFiles(consume: (files: File[]) => void): void {
  const queue = (window as { launchQueue?: LaunchQueue }).launchQueue;
  queue?.setConsumer((params) => {
    if (params.files.length === 0) return;
    void Promise.all(params.files.map((handle) => handle.getFile())).then(consume);
  });
}
