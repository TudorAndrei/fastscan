// Photos that the OS gives to the app: the Web Share Target and file handlers.

/** Must match SHARE_CACHE in public/share-target-sw.js. */
const SHARE_CACHE = "fastscan-share-target";
const SHARE_PARAM = "share-target";

/**
 * Returns the photos that the service worker kept from a share, and removes them.
 * Returns an empty list when the page did not open from a share.
 */
export async function takeSharedFiles(): Promise<File[]> {
  const url = new URL(location.href);
  if (!url.searchParams.has(SHARE_PARAM)) return [];
  url.searchParams.delete(SHARE_PARAM);
  history.replaceState(history.state, "", url);

  const cache = await caches.open(SHARE_CACHE);
  const requests = await cache.keys();
  const files: File[] = [];
  for (const request of requests) {
    const response = await cache.match(request);
    if (!response) continue;
    const name = decodeURIComponent(response.headers.get("x-file-name") ?? "shared-photo");
    const blob = await response.blob();
    files.push(new File([blob], name, { type: blob.type }));
  }
  await caches.delete(SHARE_CACHE);
  return files;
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
