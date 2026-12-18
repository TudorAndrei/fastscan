// Cross-origin isolation for the threaded scanner build (spec 11.2).
// GitHub Pages cannot send COOP and COEP; the app's service worker (src/sw.ts) adds them to
// the responses that it serves. A page that loaded before the worker controlled it is not
// isolated, so this script reloads it once when the worker takes control, or when a worker
// is active but did not serve this page (for example after a hard reload).
// A sessionStorage flag allows one reload per tab session, so it can never loop. When the
// page is still not isolated, the scanner uses the SIMD build.
// A classic script in <head>, so the reload happens before the app starts.

(() => {
  const KEY = "fastscan-isolation-reload";
  const RELOAD_DELAY_MS = 500;
  if (globalThis.crossOriginIsolated || !("serviceWorker" in navigator)) return;
  try {
    if (sessionStorage.getItem(KEY) !== null) return;
  } catch {
    // No sessionStorage: no guard against a loop, so do not reload.
    return;
  }

  let reloading = false;
  function reload() {
    if (reloading) return;
    try {
      sessionStorage.setItem(KEY, "1");
    } catch {
      return;
    }
    reloading = true;
    // The same URL, without a new history entry; the worker serves the new page.
    location.replace(location.href);
  }

  // A new or updated worker takes control (skipWaiting and clientsClaim in src/sw.ts).
  navigator.serviceWorker.addEventListener("controllerchange", reload, { once: true });
  if (navigator.serviceWorker.controller) return;
  navigator.serviceWorker
    .getRegistration()
    .then((registration) => {
      // An active worker that does not control the page: a normal reload puts it in control.
      if (!registration?.active || navigator.serviceWorker.controller) return;
      // Chromium drops a navigation that starts during, or just after, the load of a hard
      // reload (measured: lost at 0 ms after load, kept at 100 ms), so wait a little.
      const later = () => setTimeout(reload, RELOAD_DELAY_MS);
      if (document.readyState === "complete") later();
      else addEventListener("load", later, { once: true });
    })
    .catch(() => {});
})();
