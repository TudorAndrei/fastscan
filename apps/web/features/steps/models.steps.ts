// Steps for the OCR model download and its integrity check.

import { readFileSync } from "node:fs";
import { expect } from "@playwright/test";
import { openApp } from "./navigation";
import { Given, Then, When } from "./fixtures";

interface ManifestEntry {
  name: string;
  file: string;
  size: number;
}

// The repository manifest that the app bundles.
const manifest = JSON.parse(
  readFileSync(new URL("../../../../models/manifest.json", import.meta.url), "utf8"),
) as { models: ManifestEntry[] };
const detection = manifest.models.find((m) => m.name === "detection");

Given("the server sends a damaged text detection model", async ({ page }) => {
  if (!detection) throw new Error("the manifest has no detection model");
  // Right size, wrong bytes: only the digest check can find it.
  const damaged = new Uint8Array(detection.size).fill(7);
  await page.route(`**/models/${detection.file}`, (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/octet-stream",
      body: Buffer.from(damaged),
    }),
  );
});

When("the user downloads the text recognition models in Settings", async ({ page }) => {
  await openApp(page);
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Download models" }).click();
});

Then(
  "the app shows that the model file is damaged, with a retry action",
  async ({ page, browserConsole }) => {
    const alert = page.getByRole("alert");
    await expect(alert).toContainText(`${detection?.file} is damaged`);
    await expect(alert).toContainText("deleted");
    await expect(alert.getByRole("button", { name: "Try again" })).toBeVisible();
    // The failed download is expected; it is not an app problem.
    browserConsole.problems.length = 0;
  },
);

Then("no text recognition model is stored", async ({ page }) => {
  const stored = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    try {
      const models = await root.getDirectoryHandle("models");
      const names: string[] = [];
      for await (const name of models.keys()) names.push(name);
      return names;
    } catch {
      return [];
    }
  });
  expect(stored).toEqual([]);
});

Then("text recognition cannot be turned on", async ({ page }) => {
  await expect(page.getByRole("checkbox", { name: /Recognize text/ })).toBeDisabled();
});
