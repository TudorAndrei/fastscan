// Steps for exporting pages. Web Share is stubbed so each scenario controls whether it exists.

import { readFile } from "node:fs/promises";
import { expect, type Download } from "@playwright/test";
import { Given, Then, When } from "./fixtures";

const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
/** "Scan 2026-12-18 14:03" becomes "Scan-2026-12-18-1403"; the page number follows. */
const PAGE_1_PNG = /^Scan-\d{4}-\d{2}-\d{2}-\d{4}-01\.png$/;

interface SharedFile {
  name: string;
  type: string;
  head: number[];
}

declare global {
  interface Window {
    sharedFiles?: SharedFile[];
  }
}

const downloads = new WeakMap<object, Promise<Download>>();

Given("the browser can share files", async ({ page }) => {
  await page.addInitScript(() => {
    window.sharedFiles = [];
    Object.defineProperty(navigator, "canShare", {
      configurable: true,
      value: (data?: ShareData) => (data?.files?.length ?? 0) > 0,
    });
    Object.defineProperty(navigator, "share", {
      configurable: true,
      value: async (data?: ShareData) => {
        for (const file of data?.files ?? []) {
          const head = [...new Uint8Array(await file.slice(0, 8).arrayBuffer())];
          window.sharedFiles?.push({ name: file.name, type: file.type, head });
        }
      },
    });
  });
});

Given("the browser cannot share files", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { configurable: true, value: undefined });
    Object.defineProperty(navigator, "canShare", { configurable: true, value: undefined });
  });
});

When("the user exports page {int} as PNG", async ({ page }, number: number) => {
  downloads.set(page, page.waitForEvent("download"));
  // Keep the promise handled when the scenario shares instead of downloading.
  downloads.get(page)?.catch(() => undefined);
  await page.getByRole("button", { name: `Page ${number} options` }).click();
  await page
    .getByRole("dialog", { name: "Page options" })
    .getByRole("button", { name: "Export as PNG" })
    .click();
});

Then("the app shares a PNG image named after the document and page 1", async ({ page }) => {
  await expect
    .poll(() => page.evaluate(() => window.sharedFiles?.length ?? 0), { timeout: 30_000 })
    .toBe(1);
  const [file] = await page.evaluate(() => window.sharedFiles ?? []);
  expect(file?.name).toMatch(PAGE_1_PNG);
  expect(file?.type).toBe("image/png");
  expect(file?.head).toEqual(PNG_SIGNATURE);
});

Then("the app downloads a PNG image named after the document and page 1", async ({ page }) => {
  const download = await downloads.get(page);
  expect(download).toBeDefined();
  if (!download) return;
  expect(download.suggestedFilename()).toMatch(PAGE_1_PNG);
  const bytes = await readFile(await download.path());
  expect([...bytes.subarray(0, 8)]).toEqual(PNG_SIGNATURE);
});
