// Steps for sync through a WebDAV server, with two browser profiles as two devices.

import { expect, type Page } from "@playwright/test";
import { WEBDAV_FOLDER, WEBDAV_PASSWORD, WEBDAV_USER } from "./fake-webdav";
import { Given, Then, When } from "./fixtures";
import { openApp, openDocument, openLibrary, openSettings } from "./navigation";

Given("a WebDAV server for sync", async ({ webdav }) => {
  expect(webdav.directories.size).toBe(1);
});

async function connect(page: Page): Promise<void> {
  await openSettings(page);
  const sync = page.getByRole("region", { name: "Sync" });
  await sync.getByRole("textbox", { name: "Folder address" }).fill(WEBDAV_FOLDER);
  await sync.getByRole("textbox", { name: "User name" }).fill(WEBDAV_USER);
  await sync.getByLabel("App password").fill(WEBDAV_PASSWORD);
  await sync.getByRole("button", { name: /^Connect/ }).click();
  await expect(sync.getByRole("status")).toHaveText("Sync complete.", { timeout: 30_000 });
  await expect(sync.getByText("Changes waiting")).toBeVisible();
}

/** Syncs from the settings and waits until no local change waits. */
async function syncNow(page: Page): Promise<void> {
  await openSettings(page);
  const sync = page.getByRole("region", { name: "Sync" });
  const waiting = sync.locator(".row", { hasText: "Changes waiting" });
  await expect(waiting).toContainText("1");
  await sync.getByRole("button", { name: "Sync now" }).click();
  await expect(waiting).toContainText("0", { timeout: 30_000 });
  await expect(sync.getByRole("button", { name: "Sync now" })).toBeEnabled();
}

async function rename(page: Page, from: string, to: string): Promise<void> {
  await openDocument(page, from);
  const title = page.getByRole("textbox", { name: "Document title" });
  await title.fill(to);
  await title.press("Enter");
  await openLibrary(page);
  await expect(
    page.getByRole("button", { name: new RegExp(to.replace(/[()]/g, "\\$&")) }),
  ).toBeVisible();
}

async function documentTitles(page: Page): Promise<string[]> {
  await openLibrary(page);
  const items = page.getByRole("list", { name: "Documents" }).getByRole("listitem");
  return (await items.locator(".card-title").allTextContents()).map((text) => text.trim()).sort();
}

When("the user connects the WebDAV server in the settings", async ({ page }) => {
  await connect(page);
});

When("the user connects the same WebDAV server on a second device", async ({ secondPage }) => {
  await openApp(secondPage);
  await expect(secondPage.getByRole("heading", { name: "fastscan" })).toBeVisible();
  await connect(secondPage);
});

Then("the WebDAV server has the document {string}", async ({ webdav }, title: string) => {
  const documents = [...webdav.files.keys()].filter((path) => path.endsWith("/document.json"));
  expect(documents).toHaveLength(1);
  const record = JSON.parse(webdav.files.get(documents[0]!)!.data.toString("utf8")) as {
    title: string;
  };
  expect(record.title).toBe(title);
});

Then(
  "the second device has the document {string} with {int} page",
  async ({ secondPage }, title: string, pages: number) => {
    await openLibrary(secondPage);
    const card = secondPage.getByRole("button", { name: new RegExp(title) });
    await expect(card).toContainText(`${pages} page`);
    await card.click();
    await expect(secondPage.getByRole("button", { name: `View page ${pages}` })).toBeVisible();
  },
);

When(
  "the user renames the document {string} to {string} and syncs",
  async ({ page }, from: string, to: string) => {
    await rename(page, from, to);
    await syncNow(page);
  },
);

When(
  "the user renames the document {string} to {string} on the second device and syncs",
  async ({ secondPage }, from: string, to: string) => {
    await rename(secondPage, from, to);
    await syncNow(secondPage);
  },
);

Then("the second device lists a conflict for {string}", async ({ secondPage }, title: string) => {
  await openSettings(secondPage);
  const conflicts = secondPage.getByRole("list", { name: "Conflicts" });
  await expect(conflicts.getByRole("listitem")).toHaveCount(1);
  await expect(conflicts).toContainText(`“${title}” changed on two devices`);
});

Then(
  "the second device has the documents {string} and {string}",
  async ({ secondPage }, first: string, second: string) => {
    await expect.poll(() => documentTitles(secondPage)).toEqual([first, second]);
  },
);
