// Steps for photos that come from other apps or from the file manager.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { expect, type Page } from "@playwright/test";
import { openApp } from "./navigation";
import { Given, Then, When } from "./fixtures";

const PHOTO = fileURLToPath(new URL("../../public/icon-512.png", import.meta.url));

/** A page of another website; the browser sends its origin as the referrer of its form. */
const OTHER_SITE = "http://other-site.example/";

/** Adds a share form for `action` to the page, fills it with the photo and sends it. */
async function sendShareForm(page: Page, action: string): Promise<void> {
  await page.evaluate((target) => {
    const form = document.createElement("form");
    form.id = "share-form";
    form.method = "POST";
    form.enctype = "multipart/form-data";
    form.action = target;
    const input = document.createElement("input");
    input.type = "file";
    input.name = "photos";
    input.id = "shared-photos";
    form.append(input);
    document.body.append(form);
  }, action);
  await page.setInputFiles("#shared-photos", PHOTO);
  await page.evaluate(() => (document.getElementById("share-form") as HTMLFormElement).submit());
}

// The OS sends a share as a multipart POST to the share_target action. Here the app's own page
// sends it, so the referrer has the app's origin; a share from the OS has no referrer.
When("another app shares a photo with the app", async ({ page }) => {
  await sendShareForm(page, "share-target");
});

When("a page of another website sends a photo to the share target", async ({ page, baseURL }) => {
  await page.route(OTHER_SITE, (route) =>
    route.fulfill({
      status: 200,
      contentType: "text/html",
      body: "<!doctype html><title>Other site</title>",
    }),
  );
  await page.goto(OTHER_SITE);
  await sendShareForm(page, new URL("share-target", baseURL).href);
  await page.waitForURL((url) => url.href.startsWith(baseURL ?? ""));
});

const shareDialog = (page: Page) =>
  page.getByRole("dialog", { name: /^Import \d+ shared photos?\?$/ });

Then("the app asks to import {int} shared photo(s)", async ({ page }, count: number) => {
  const name = count === 1 ? "Import 1 shared photo?" : `Import ${count} shared photos?`;
  const dialog = page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Cancel" })).toBeFocused();
  await expect(dialog.getByRole("img")).toHaveCount(Math.min(count, 4));
});

When("the user imports the shared photos", async ({ page }) => {
  // Playwright waits until the Import button is enabled (after 500 ms).
  await shareDialog(page).getByRole("button", { name: "Import" }).click();
});

When("the user cancels the shared import", async ({ page }) => {
  await page.keyboard.press("Escape");
  await expect(shareDialog(page)).toBeHidden();
});

Then("the library has no documents", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "No documents yet" })).toBeVisible();
});

Then("the app has no shared photos in its cache", async ({ page }) => {
  expect(await page.evaluate(() => caches.has("fastscan-share-target"))).toBe(false);
});

// The app reads the share cache before the library shows; with no cache there is no question.
Then("the app does not ask to import shared photos", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "No documents yet" })).toBeVisible();
  await expect(shareDialog(page)).toHaveCount(0);
});

// Chromium fills window.launchQueue only for an installed app, so a stub gives the launch.
async function openWithPhoto(page: Page): Promise<void> {
  const png = (await readFile(PHOTO)).toString("base64");
  await page.addInitScript((base64) => {
    const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
    const handle = { getFile: async () => new File([bytes], "page.png", { type: "image/png" }) };
    Object.defineProperty(window, "launchQueue", {
      value: { setConsumer: (consume: (params: unknown) => void) => consume({ files: [handle] }) },
    });
  }, png);
  await openApp(page);
}

When("the installed app is opened with a photo from the file manager", async ({ page }) => {
  await openWithPhoto(page);
});

Given("a document with one imported page", async ({ page }) => {
  await openWithPhoto(page);
  await expect(page.getByRole("button", { name: "Page 1 options" })).toBeVisible();
});

Then("the app opens a new document with the photo", async ({ page }) => {
  await expect(page.getByRole("textbox", { name: "Document title" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Export PDF" })).toBeEnabled();
});

Then("the address has no share parameter", async ({ page }) => {
  expect(new URL(page.url()).search).toBe("");
});

Then("the app deletes the shared photo from its cache", async ({ page }) => {
  await expect.poll(() => page.evaluate(() => caches.has("fastscan-share-target"))).toBe(false);
});
