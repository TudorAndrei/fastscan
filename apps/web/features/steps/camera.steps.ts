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
  // The outline goes away when the automatic capture opens the crop editor. Check on every
  // animation frame, because the longer retry intervals of `expect` can miss it.
  await page.waitForFunction(() => document.querySelector("svg.overlay polygon") !== null, null, {
    polling: "raf",
    timeout: 5_000,
  });
});

Then("the app opens the crop editor with the captured photo", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Crop page" })).toBeVisible({ timeout: 15_000 });
  await expect(page.getByRole("button", { name: "Top-left corner" })).toBeVisible();
});

When("the user splits the book and checks both pages", async ({ page }) => {
  await page.getByRole("button", { name: "Split book" }).click();
  const left = page.getByRole("button", { name: "Left", exact: true });
  const right = page.getByRole("button", { name: "Right", exact: true });
  await expect(left).toHaveAttribute("aria-pressed", "true");
  await right.click();
  await expect(right).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Top-left corner" }).press("ArrowRight");
  await page.getByRole("button", { name: "Save 2 pages" }).click();
});

Then("the camera shows two saved pages", async ({ page }) => {
  await expect(page.getByText("2 pages", { exact: true })).toBeVisible();
  await expect(page.getByText("Turn the page or move to the next document")).toBeVisible();
  await page.getByRole("button", { name: "Done" }).click();
  for (const number of [1, 2]) {
    await expect(page.getByRole("button", { name: `View page ${number}` })).toBeVisible();
  }
});
