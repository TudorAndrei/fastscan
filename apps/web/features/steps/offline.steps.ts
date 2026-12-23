// Steps for the offline cache and the scanner engine.

import { expect } from "@playwright/test";
import { Then } from "./fixtures";

Then(
  "the offline cache holds the app shell, the manifest, the icons and both scanner engine builds",
  async ({ page, cachedUrls }) => {
    const urls = await page.evaluate(async () => {
      const keys = await caches.keys();
      const lists = await Promise.all(
        keys.map(async (key) => (await (await caches.open(key)).keys()).map((r) => r.url)),
      );
      return lists.flat().map((url) => url.split("?")[0] ?? url);
    });
    cachedUrls.push(...urls);
    for (const suffix of [".wasm", "/index.html", "/manifest.webmanifest", "/icon-512.png"]) {
      expect(
        urls.some((url) => url.endsWith(suffix)),
        `precache has *${suffix}`,
      ).toBe(true);
    }
    // The worker picks one build at run time, so both must be available offline.
    // The SIMD and the threaded module have the same name and a different content hash.
    const builds = urls.filter((url) => /\/scanner_wasm_bg-[^/]*\.wasm$/.test(url));
    expect(new Set(builds).size, "scanner modules in the precache").toBe(2);
  },
);

// The service worker must serve a WASM module that compiles.
Then("the cached scanner engine compiles", async ({ page, cachedUrls }) => {
  const wasmUrl = cachedUrls.find((url) => url.endsWith(".wasm"));
  expect(wasmUrl, "a cached .wasm file").toBeDefined();
  const exportCount = await page.evaluate(async (url) => {
    const module = await WebAssembly.compileStreaming(fetch(url));
    return WebAssembly.Module.exports(module).length;
  }, wasmUrl!);
  expect(exportCount).toBeGreaterThan(0);
});

// The app warms up the engine in a worker after load.
Then("the scanner engine starts without errors", async ({ page, browserConsole }) => {
  await page.waitForLoadState("networkidle");
  expect(browserConsole.problems.filter((text) => text.includes("warm-up failed"))).toEqual([]);
});
