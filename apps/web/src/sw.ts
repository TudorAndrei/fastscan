// The app's service worker (vite-plugin-pwa `injectManifest`).
// - Precaches the app shell and the scanner builds, and serves index.html for navigations.
// - Adds the cross-origin isolation headers to every response it serves, so the threaded
//   scanner build can use SharedArrayBuffer on a host that cannot send headers (spec 11.2).
// - Caches the OCR module on first use.
// - Receives photos from the Web Share Target.

import { clientsClaim, type WorkboxPlugin } from "workbox-core";
import { ExpirationPlugin } from "workbox-expiration";
import {
  addPlugins,
  cleanupOutdatedCaches,
  createHandlerBoundToURL,
  precacheAndRoute,
} from "workbox-precaching";
import { NavigationRoute, registerRoute } from "workbox-routing";
import { CacheFirst } from "workbox-strategies";
import { withIsolationHeaders } from "./lib/isolation";
import { SHARE_CACHE, acceptedSharedFiles } from "./lib/share-cache";

declare const self: ServiceWorkerGlobalScope & typeof globalThis;

const isolation: WorkboxPlugin = {
  handlerWillRespond: async ({ response }) => withIsolationHeaders(response),
};

// The share POST comes first, before the Workbox routes (which handle GET only).
self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "POST" || !url.pathname.endsWith("/share-target")) return;
  event.respondWith(receiveShare(event.request));
});

/** Keeps the shared photos in a cache and opens the library, which imports them. */
async function receiveShare(request: Request): Promise<Response> {
  const form = await request.formData();
  const files = acceptedSharedFiles(form.getAll("photos"));
  await caches.delete(SHARE_CACHE);
  const cache = await caches.open(SHARE_CACHE);
  await Promise.all(
    files.map((file, index) =>
      cache.put(
        new URL(`share-target/${index}`, self.registration.scope).href,
        new Response(file, {
          headers: {
            "content-type": file.type,
            "x-file-name": encodeURIComponent(file.name),
          },
        }),
      ),
    ),
  );
  return Response.redirect(new URL("./?share-target", self.registration.scope).href, 303);
}

// registerType "autoUpdate": a new worker takes over at once.
void self.skipWaiting();
clientsClaim();

addPlugins([isolation]);
precacheAndRoute(self.__WB_MANIFEST);
cleanupOutdatedCaches();
registerRoute(new NavigationRoute(createHandlerBoundToURL("index.html")));

// The OCR module is not precached, so users without OCR do not download it.
registerRoute(
  ({ url }) => /\/scanner_ocr_wasm_bg[^/]*\.wasm$/.test(url.pathname),
  new CacheFirst({
    cacheName: "fastscan-ocr-engine",
    plugins: [new ExpirationPlugin({ maxEntries: 2 }), isolation],
  }),
);
