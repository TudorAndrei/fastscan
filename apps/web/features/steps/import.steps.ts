// Steps for photos that come from other apps or from the file manager.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { expect, type Page } from "@playwright/test";
import { openApp } from "./navigation";
import { Given, Then, When } from "./fixtures";

const PHOTO = fileURLToPath(new URL("../../public/icon-512.png", import.meta.url));

// The OS sends a share as a multipart POST to the share_target action.
When("another app shares a photo with the app", async ({ page }) => {
  await page.evaluate(() => {
    const form = document.createElement("form");
    form.id = "share-form";
    form.method = "POST";
    form.enctype = "multipart/form-data";
    form.action = "share-target";
    const input = document.createElement("input");
    input.type = "file";
    input.name = "photos";
    input.id = "shared-photos";
    form.append(input);
    document.body.append(form);
  });
  await page.setInputFiles("#shared-photos", PHOTO);
  await page.evaluate(() => (document.getElementById("share-form") as HTMLFormElement).submit());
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
