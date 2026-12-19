// Steps that delete stored data as a browser does under storage pressure (spec section 13.2).

import { expect } from "@playwright/test";
import { Then, When } from "./fixtures";

When("the browser deletes the stored files of the app", async ({ page }) => {
  // OPFS goes; IndexedDB stays.
  await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    await root.removeEntry("documents", { recursive: true });
  });
});

When("the browser deletes the document list of the app", async ({ page }) => {
  // IndexedDB goes; OPFS stays. The app holds the database open, so leave it first: a static
  // file of the same origin has no app script.
  await page.goto("./favicon-32.png");
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const request = indexedDB.deleteDatabase("fastscan");
        request.onsuccess = () => resolve();
        request.onerror = () => reject(request.error ?? new Error("deleteDatabase failed"));
        request.onblocked = () => reject(new Error("the database is still open"));
      }),
  );
  await page.goto("./");
});

Then(
  "the app says that the browser deleted files of {int} document",
  async ({ page }, count: number) => {
    await expect(
      page
        .getByRole("status")
        .filter({ hasText: `The browser deleted files of ${count} document` }),
    ).toBeVisible();
  },
);

When("the user selects {string} in the message", async ({ page }, label: string) => {
  await page.getByRole("status").getByRole("button", { name: label }).click();
});

Then(
  "the settings say that stored files are missing and suggest a backup restore",
  async ({ page }) => {
    await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
    await expect(page.getByRole("alert").filter({ hasText: "restore a backup" })).toBeVisible();
  },
);

Then("the app says that the browser deleted the list of documents", async ({ page }) => {
  await expect(
    page.getByRole("status").filter({ hasText: "The browser deleted the list of your documents" }),
  ).toBeVisible();
  await expect(page.getByRole("heading", { name: "No documents yet" })).toBeVisible();
});

Then("the stored files of the app are still there", async ({ page }) => {
  // The start-up clean-up must not delete files whose metadata is gone.
  const count = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    const walk = async (dir: FileSystemDirectoryHandle): Promise<number> => {
      let files = 0;
      for await (const handle of dir.values()) {
        files += handle.kind === "file" ? 1 : await walk(handle as FileSystemDirectoryHandle);
      }
      return files;
    };
    return walk(await root.getDirectoryHandle("documents"));
  });
  expect(count).toBe(3);
});
