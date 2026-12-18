// Steps for folders and tags.

import { expect, type Page } from "@playwright/test";
import { Then, When } from "./fixtures";
import { openDocument, openLibrary } from "./navigation";

async function expectOnly(page: Page, title: string): Promise<void> {
  const cards = page.getByRole("list", { name: "Documents" }).getByRole("listitem");
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText(title);
}

When("the user creates the folder {string} in the library", async ({ page }, name: string) => {
  await openLibrary(page);
  await page.getByRole("button", { name: "New folder" }).click();
  const dialog = page.getByRole("dialog", { name: "New folder" });
  await dialog.getByRole("textbox", { name: "Folder name" }).fill(name);
  await dialog.getByRole("button", { name: "Create folder" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("combobox", { name: "Folder" })).toHaveValue(/.+/);
  await page.getByRole("combobox", { name: "Folder" }).selectOption({ label: "All documents" });
});

When(
  "the user puts the document {string} in the folder {string}",
  async ({ page }, title: string, folder: string) => {
    await openDocument(page, title);
    await page.getByRole("combobox", { name: "Folder" }).selectOption({ label: folder });
    await expect(page.getByRole("combobox", { name: "Folder" })).toHaveValue(/.+/);
  },
);

When(
  "the user tags the document {string} with {string}",
  async ({ page }, title: string, tag: string) => {
    await openDocument(page, title);
    await page.getByLabel("New tags, separated by commas").fill(tag);
    await page.getByRole("button", { name: "Add tag" }).click();
    await expect(page.getByRole("list", { name: "Tags" })).toContainText(tag);
  },
);

When("the user deletes the folder {string}", async ({ page }, name: string) => {
  await openLibrary(page);
  await page.getByRole("combobox", { name: "Folder" }).selectOption({ label: name });
  await page.getByRole("button", { name: "Delete folder" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete folder" }).click();
  await expect(page.getByRole("combobox", { name: "Folder" })).not.toContainText(name);
});

Then(
  "the library filtered by the folder {string} shows only {string}",
  async ({ page }, name: string, title: string) => {
    await openLibrary(page);
    await page.getByRole("combobox", { name: "Folder" }).selectOption({ label: name });
    await expectOnly(page, title);
  },
);

Then(
  "the library filtered by the tag {string} shows only {string}",
  async ({ page }, tag: string, title: string) => {
    await openLibrary(page);
    await page.getByRole("combobox", { name: "Tag" }).selectOption({ label: tag });
    await expectOnly(page, title);
  },
);

Then("the library has {int} documents", async ({ page }, count: number) => {
  await openLibrary(page);
  await expect(page.getByRole("list", { name: "Documents" }).getByRole("listitem")).toHaveCount(
    count,
  );
});
