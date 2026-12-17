// Steps for the choice of scanner engine build.

import { expect } from "@playwright/test";
import { Then, When } from "./fixtures";

When("the user opens the settings", async ({ page }) => {
  await page.goto("./");
  await page.getByRole("button", { name: "Settings" }).click();
});

// Chromium supports WebAssembly SIMD128, so the worker must pick that build.
Then("the settings show the SIMD engine build", async ({ page }) => {
  const row = page.locator(".row", { hasText: "Engine build" });
  await expect(row.locator(".value")).toHaveText("SIMD");
});
