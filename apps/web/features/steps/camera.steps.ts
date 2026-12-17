// Steps for the live camera screen.

import { expect } from "@playwright/test";
import { Then, When } from "./fixtures";

When("the user starts a scan", async ({ page }) => {
  await page.getByRole("button", { name: /^Scan/ }).first().click();
});

Then("the camera preview plays", async ({ page }) => {
  const video = page.locator("video");
  await expect(video).toBeVisible();
  await expect
    .poll(() =>
      video.evaluate(
        (el: HTMLVideoElement) => !el.paused && el.readyState >= 2 && el.videoWidth > 0,
      ),
    )
    .toBe(true);
});

Then("the scanner tells the user what to do", async ({ page }) => {
  const status = page.getByRole("status").filter({ hasNotText: "Starting camera" });
  await expect(status.first()).toBeVisible();
  await expect(status.first()).not.toHaveText("");
});

Then("the camera outlines the document", async ({ page }) => {
  await expect(page.locator("svg.overlay polygon")).toBeAttached();
});

Then("the app opens the crop editor with the captured photo", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Crop page" })).toBeVisible({ timeout: 15_000 });
  await expect(page.getByRole("button", { name: "Top-left corner" })).toBeVisible();
});
