// Checks that the production build is an installable, offline-capable PWA.
// Chromium reports manifest and install problems through the DevTools Protocol.

import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium, expect, test as base, type BrowserContext, type Page } from "@playwright/test";

// Chromium never installs from an incognito profile, and default contexts are incognito.
const test = base.extend<{ context: BrowserContext; page: Page }>({
  context: async ({ baseURL, channel, viewport }, use) => {
    const dir = await mkdtemp(join(tmpdir(), "fastscan-pwa-"));
    const context = await chromium.launchPersistentContext(dir, {
      ...(channel ? { channel } : {}),
      ...(baseURL ? { baseURL } : {}),
      viewport,
    });
    await use(context);
    await context.close();
    await rm(dir, { recursive: true, force: true });
  },
  page: async ({ context }, use) => {
    await use(context.pages()[0] ?? (await context.newPage()));
  },
});

async function waitForServiceWorker(page: Page): Promise<void> {
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
  });
  // The first load is not controlled; a reload puts the page under the worker.
  if (!(await page.evaluate(() => navigator.serviceWorker.controller !== null))) {
    await page.reload();
  }
  await expect
    .poll(() => page.evaluate(() => navigator.serviceWorker.controller !== null))
    .toBe(true);
}

test("the manifest parses without errors and sets the recommended id", async ({ page }) => {
  await page.goto("./");
  const cdp = await page.context().newCDPSession(page);

  const manifest = await cdp.send("Page.getAppManifest");
  expect(manifest.url).toMatch(/manifest\.webmanifest$/);
  expect(manifest.errors).toEqual([]);

  // An explicit id keeps installed apps linked if start_url changes.
  const data = JSON.parse(manifest.data ?? "{}") as { id?: string };
  expect(data.id).toBeDefined();
  const { appId, recommendedId } = await cdp.send("Page.getAppId");
  expect(appId).toBeTruthy();
  if (recommendedId !== undefined) expect(new URL(appId!).pathname).toBe(recommendedId);
});

test("Chromium reports no installability errors", async ({ page }) => {
  await page.goto("./");
  await waitForServiceWorker(page);
  const cdp = await page.context().newCDPSession(page);
  const { installabilityErrors } = await cdp.send("Page.getInstallabilityErrors");
  expect(installabilityErrors).toEqual([]);
});

test("the app and the scanner engine load offline", async ({ page, context }) => {
  const warnings: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "warning" || message.type() === "error") warnings.push(message.text());
  });

  await page.goto("./");
  await waitForServiceWorker(page);
  const cached = await page.evaluate(async () => {
    const keys = await caches.keys();
    const urls = await Promise.all(
      keys.map(async (key) => (await (await caches.open(key)).keys()).map((r) => r.url)),
    );
    return urls.flat().map((url) => url.split("?")[0] ?? url);
  });
  for (const suffix of [".wasm", "/index.html", "/manifest.webmanifest", "/icon-512.png"]) {
    expect(
      cached.some((url) => url.endsWith(suffix)),
      `precache has *${suffix}`,
    ).toBe(true);
  }

  await context.setOffline(true);
  await page.reload();
  await expect(page.getByRole("heading", { name: "fastscan" })).toBeVisible();

  // The service worker must serve a WASM module that compiles.
  const wasmUrl = cached.find((url) => url.endsWith(".wasm"));
  const exportCount = await page.evaluate(async (url) => {
    const module = await WebAssembly.compileStreaming(fetch(url!));
    return WebAssembly.Module.exports(module).length;
  }, wasmUrl);
  expect(exportCount).toBeGreaterThan(0);

  // The app warms up the engine in a worker after load; that must not fail offline.
  await page.waitForLoadState("networkidle");
  expect(warnings.filter((text) => text.includes("warm-up failed"))).toEqual([]);
});
