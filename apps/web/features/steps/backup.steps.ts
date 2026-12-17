// Steps for backup export and import in the settings.

import { fileURLToPath } from "node:url";
import { expect, type Page } from "@playwright/test";
import { Given, Then, When } from "./fixtures";

const PHOTO = fileURLToPath(new URL("../../public/icon-512.png", import.meta.url));

/** Path of the last exported backup, per page. */
const backups = new WeakMap<Page, string>();

async function openSettings(page: Page): Promise<void> {
  if (await page.getByRole("heading", { name: "Settings" }).isVisible()) return;
  await openLibrary(page);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
}

async function openLibrary(page: Page): Promise<void> {
  if (await page.getByRole("heading", { name: "fastscan" }).isVisible()) return;
  await page.getByRole("button", { name: "Back", exact: true }).click();
  await expect(page.getByRole("heading", { name: "fastscan" })).toBeVisible();
}

Given("the library has a document {string} with one page", async ({ page }, title: string) => {
  await page.goto("./");
  await page.locator('input[type="file"][accept="image/*"]').setInputFiles(PHOTO);
  const name = page.getByRole("textbox", { name: "Document title" });
  await expect(name).toBeVisible({ timeout: 30_000 });
  await name.fill(title);
  await name.press("Enter");
  await expect(page.getByRole("button", { name: "View page 1" })).toBeVisible();
  await openLibrary(page);
  await expect(page.getByRole("button", { name: new RegExp(title) })).toBeVisible();
});

When("the user exports a backup in the settings", async ({ page, $testInfo }) => {
  await openSettings(page);
  const saved = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export backup" }).click();
  const file = await saved;
  expect(file.suggestedFilename()).toMatch(/\.fastscan\.zip$/);
  const path = $testInfo.outputPath(file.suggestedFilename());
  await file.saveAs(path);
  backups.set(page, path);
  await expect(page.getByRole("status").filter({ hasText: "Backup saved" })).toBeVisible();
});

When("the user deletes the document {string}", async ({ page }, title: string) => {
  await openLibrary(page);
  await page.getByRole("button", { name: new RegExp(title) }).click();
  await page.getByRole("button", { name: "Delete document" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete document" }).click();
  await expect(page.getByRole("heading", { name: "No documents yet" })).toBeVisible();
});

When("the user chooses to skip documents that are already on the device", async ({ page }) => {
  await openSettings(page);
  await page.getByRole("radio", { name: "Skip it" }).check();
});

When("the user imports the backup in the settings", async ({ page }) => {
  const path = backups.get(page);
  expect(path, "an exported backup").toBeDefined();
  await openSettings(page);
  await page.locator("#backup-file").setInputFiles(path!);
});

When("the user imports a damaged backup in the settings", async ({ page }) => {
  await openSettings(page);
  await page.locator("#backup-file").setInputFiles({
    name: "damaged.fastscan.zip",
    mimeType: "application/zip",
    buffer: Buffer.from("this is not a backup"),
  });
});

Then("the settings say that {int} document was restored", async ({ page }, count: number) => {
  await expect(
    page.getByRole("status").filter({ hasText: `Restored ${count} document` }),
  ).toBeVisible();
});

Then("the settings say that {int} document was skipped", async ({ page }, count: number) => {
  await expect(
    page.getByRole("status").filter({ hasText: `skipped ${count} already on this device` }),
  ).toBeVisible();
});

Then("the settings say that the import failed and nothing was changed", async ({ page }) => {
  await expect(page.getByRole("alert")).toContainText("Import failed. Nothing was changed.");
});

Then(
  "the library has the document {string} with {int} page",
  async ({ page }, title: string, pages: number) => {
    await openLibrary(page);
    const card = page.getByRole("button", { name: new RegExp(title) });
    await expect(card).toBeVisible();
    await expect(card).toContainText(`${pages} page`);
    await card.click();
    await expect(page.getByRole("textbox", { name: "Document title" })).toHaveValue(title);
    await expect(page.getByRole("button", { name: `View page ${pages}` })).toBeVisible();
  },
);

Then("the library has {int} document", async ({ page }, count: number) => {
  await openLibrary(page);
  await expect(page.getByRole("list", { name: "Documents" }).getByRole("listitem")).toHaveCount(
    count,
  );
});
