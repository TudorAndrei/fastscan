// Steps that open the app and take it offline.

import { expect } from "@playwright/test";
import { openApp } from "./navigation";
import { Given, Then, When } from "./fixtures";

When("the user opens the app", async ({ page }) => {
  await openApp(page);
});

// openApp waits for cross-origin isolation, which only a page that the service worker
// controls has; then the worker has also precached the app.
Given("the app is ready for offline use", async ({ page }) => {
  await openApp(page);
  expect(await page.evaluate(() => navigator.serviceWorker.controller !== null)).toBe(true);
});

When("the device goes offline", async ({ context }) => {
  await context.setOffline(true);
});

When("the user opens the app again", async ({ page }) => {
  await page.reload();
});

Then("the document library is visible", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "fastscan" })).toBeVisible();
});
