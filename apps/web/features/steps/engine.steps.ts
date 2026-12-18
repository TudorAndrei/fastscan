// Steps for the choice of scanner engine build.

import { expect, type Page } from "@playwright/test";
import { Given, Then, When } from "./fixtures";
import { openApp, openSettings } from "./navigation";

/** Documents loaded, per page: the first visit and the one-time isolation reload. */
const loads = new WeakMap<Page, number>();

function countLoads(page: Page): void {
  loads.set(page, 0);
  // `load` fires once per document; same-document history changes do not count.
  page.on("load", () => {
    // The persistent context starts on about:blank, which is not a visit.
    if (page.url().startsWith("http")) loads.set(page, (loads.get(page) ?? 0) + 1);
  });
}

When("the user opens the settings", async ({ page }) => {
  countLoads(page);
  await openApp(page);
  await openSettings(page);
});

Given("the browser cannot start the service worker", async ({ context }) => {
  await context.route("**/sw.js", (route) => route.abort());
});

When("the user opens the settings without cross-origin isolation", async ({ page }) => {
  await page.goto("./");
  await openSettings(page);
});

Then("the page is cross-origin isolated", async ({ page }) => {
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
});

Then("the app loaded at most twice", async ({ page }) => {
  // Wait longer than public/isolate.js waits before a reload, then count again.
  await page.waitForTimeout(1_500);
  expect(loads.get(page)).toBeLessThanOrEqual(2);
});

// One core stays free and the pool has at most 4 threads (src/workers/capabilities.ts).
Then("the settings show the threaded engine build with its thread count", async ({ page }) => {
  const cores = await page.evaluate(() => navigator.hardwareConcurrency);
  const row = page.locator(".row", { hasText: "Engine build" });
  await expect(row.locator(".value")).toHaveText(`Threads (${Math.min(cores - 1, 4)})`, {
    timeout: 30_000,
  });
});

// Chromium supports WebAssembly SIMD128, so the worker must pick that build.
Then("the settings show the SIMD engine build", async ({ page }) => {
  const row = page.locator(".row", { hasText: "Engine build" });
  await expect(row.locator(".value")).toHaveText("SIMD");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(false);
});
