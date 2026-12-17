// Steps that open the app and take it offline.

import { expect, type Page } from "@playwright/test";
import { Given, Then, When } from "./fixtures";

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

When("the user opens the app", async ({ page }) => {
  await page.goto("./");
});

Given("the app is ready for offline use", async ({ page }) => {
  await page.goto("./");
  await waitForServiceWorker(page);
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
