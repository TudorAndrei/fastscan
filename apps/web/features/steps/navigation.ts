// Opens the app, and moves between the library and the settings without a page reload.

import { expect, type Page } from "@playwright/test";

/**
 * Opens the app and waits until it is cross-origin isolated. On the first visit,
 * public/isolate.js reloads the page once when the service worker takes control.
 */
export async function openApp(page: Page): Promise<void> {
  await page.goto("./");
  await expect
    .poll(() => page.evaluate(() => crossOriginIsolated).catch(() => false), { timeout: 30_000 })
    .toBe(true);
}

export async function openLibrary(page: Page): Promise<void> {
  if (await page.getByRole("heading", { name: "fastscan" }).isVisible()) return;
  await page.getByRole("button", { name: "Back", exact: true }).click();
  await expect(page.getByRole("heading", { name: "fastscan" })).toBeVisible();
}

export async function openSettings(page: Page): Promise<void> {
  if (await page.getByRole("heading", { name: "Settings" }).isVisible()) return;
  await openLibrary(page);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
}

/** Opens a document from the library by its title. */
export async function openDocument(page: Page, title: string): Promise<void> {
  await openLibrary(page);
  await page
    .getByRole("list", { name: "Documents" })
    .getByRole("button", { name: new RegExp(title) })
    .click();
  await expect(page.getByRole("textbox", { name: "Document title" })).toHaveValue(title);
}
