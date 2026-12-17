// Steps for the manifest and installability. Chromium reports manifest and
// install problems through the DevTools Protocol.

import { expect, type Page } from "@playwright/test";
import { Then } from "./fixtures";

async function appManifest(page: Page) {
  const cdp = await page.context().newCDPSession(page);
  return cdp.send("Page.getAppManifest");
}

Then("the browser reads the manifest without errors", async ({ page }) => {
  const manifest = await appManifest(page);
  expect(manifest.url).toMatch(/manifest\.webmanifest$/);
  expect(manifest.errors).toEqual([]);
});

// An explicit id keeps installed apps linked if start_url changes.
Then("the manifest has a fixed app id", async ({ page }) => {
  const manifest = await appManifest(page);
  const data = JSON.parse(manifest.data ?? "{}") as { id?: string };
  expect(data.id).toBeDefined();
  const cdp = await page.context().newCDPSession(page);
  const { appId, recommendedId } = await cdp.send("Page.getAppId");
  expect(appId).toBeTruthy();
  if (recommendedId !== undefined) expect(new URL(appId!).pathname).toBe(recommendedId);
});

// Chromium drops a share_target that it cannot parse.
Then("the manifest accepts photos that other apps share", async ({ page }) => {
  const manifest = await appManifest(page);
  expect(manifest.manifest?.shareTarget?.action).toMatch(/\/share-target$/);
});

Then("the browser reports no installability errors", async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  const { installabilityErrors } = await cdp.send("Page.getInstallabilityErrors");
  expect(installabilityErrors).toEqual([]);
});
