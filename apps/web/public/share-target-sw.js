// Web Share Target handler, imported into the generated service worker.
// The OS shares photos as a multipart POST. The worker keeps them in a cache
// and opens the library, which imports them (see src/lib/incoming.ts).

const SHARE_CACHE = "fastscan-share-target";

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "POST" || !url.pathname.endsWith("/share-target")) return;

  event.respondWith(
    (async () => {
      const form = await event.request.formData();
      const files = form.getAll("photos").filter((value) => value instanceof File);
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
    })(),
  );
});
