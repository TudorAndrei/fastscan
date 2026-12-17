// Steps for the enhancement editor: sliders and the before and after comparison.

import { expect } from "@playwright/test";
import { Then, When } from "./fixtures";

/** Image src values seen when the adjustments opened, to detect later changes. */
const firstSources = new WeakMap<object, { before: string; after: string }>();

When("the user edits page {int}", async ({ page }, number: number) => {
  await page.getByRole("button", { name: `Page ${number} options` }).click();
  await page
    .getByRole("dialog", { name: "Page options" })
    .getByRole("button", { name: "Edit" })
    .click();
  await expect(page.getByRole("button", { name: "Save page" }).first()).toBeEnabled();
});

When("the user opens the adjustments", async ({ page }) => {
  await page.getByRole("button", { name: "Adjust" }).click();
  const before = page.getByRole("img", { name: "Page before adjustments" });
  const after = page.getByRole("img", { name: "Page after adjustments" });
  await expect(before).toBeVisible();
  await expect(after).toBeVisible();
  firstSources.set(page, {
    before: (await before.getAttribute("src")) ?? "",
    after: (await after.getAttribute("src")) ?? "",
  });
});

When(
  "the user raises the brightness by {int} steps with the keyboard",
  async ({ page }, steps: number) => {
    const slider = page.getByRole("slider", { name: "Brightness" });
    await slider.focus();
    for (let i = 0; i < steps; i++) await slider.press("ArrowRight");
  },
);

When("the user saves the page", async ({ page }) => {
  await page.getByRole("button", { name: "Save page" }).first().click();
  await expect(page.getByRole("button", { name: "Page 1 options" })).toBeVisible();
});

When("the user prefers reduced motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
});

Then("the page is shown side by side before and after the adjustments", async ({ page }) => {
  const before = await page.getByRole("img", { name: "Page before adjustments" }).boundingBox();
  const after = await page.getByRole("img", { name: "Page after adjustments" }).boundingBox();
  expect(before).not.toBeNull();
  expect(after).not.toBeNull();
  if (!before || !after) return;
  // Side by side: the boxes do not overlap.
  const apart = before.x + before.width <= after.x || before.y + before.height <= after.y;
  expect(apart).toBe(true);
});

Then("the brightness, contrast and sharpening sliders have labels", async ({ page }) => {
  for (const name of ["Brightness", "Contrast", "Sharpening"]) {
    await expect(page.getByRole("slider", { name })).toBeEnabled();
  }
});

Then("the brightness is {string}", async ({ page }, value: string) => {
  await expect(page.getByRole("slider", { name: "Brightness" })).toHaveAttribute(
    "aria-valuetext",
    value,
  );
});

Then("the after image changes", async ({ page }) => {
  const first = firstSources.get(page);
  await expect(page.getByRole("img", { name: "Page after adjustments" })).not.toHaveAttribute(
    "src",
    first?.after ?? "",
  );
});

Then("the before image stays the same", async ({ page }) => {
  const first = firstSources.get(page);
  await expect(page.getByRole("img", { name: "Page before adjustments" })).toHaveAttribute(
    "src",
    first?.before ?? "",
  );
});

Then("the comparison images have no transition", async ({ page }) => {
  for (const name of ["Page before adjustments", "Page after adjustments"]) {
    const duration = await page
      .getByRole("img", { name })
      .evaluate((img) => getComputedStyle(img).transitionDuration);
    // The app stylesheet shortens transitions to 0.01 ms; no visible animation remains.
    expect(Number.parseFloat(duration)).toBeLessThan(0.001);
  }
});
