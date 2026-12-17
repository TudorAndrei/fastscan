// Steps for document classification and receipt details.

import { readFile } from "node:fs/promises";
import { expect } from "@playwright/test";
import type { OcrResult, TextBlock } from "../../src/lib/types";
import { Given, Then, When } from "./fixtures";
import { openDocument, openLibrary } from "./navigation";

/** Recognized text with one detected line per row; [left, right] puts the right text at x = 300. */
function recognized(rows: (string | [string, string])[]): OcrResult {
  const blocks: TextBlock[] = [];
  rows.forEach((row, index) => {
    const y = 20 + index * 34;
    const parts: [string, number][] =
      typeof row === "string"
        ? [[row, 20]]
        : [
            [row[0], 20],
            [row[1], 300],
          ];
    for (const [text, x] of parts) {
      const bounds = { x, y, width: text.length * 12, height: 24 };
      blocks.push({
        text,
        bounds,
        lines: [{ text, bounds, words: [{ text, bounds, confidence: 0.95 }] }],
      });
    }
  });
  return { text: "", blocks, language: null, confidence: 0.95 };
}

const ROMANIAN_RECEIPT = recognized([
  "MEGA SHOP SRL",
  "BON FISCAL",
  ["PAINE", "4,50 A"],
  ["TOTAL LEI", "4,50"],
  ["NUMERAR", "5,00"],
]);

Given(
  "the page of {string} has the recognized text of a Romanian receipt",
  async ({ page }, title: string) => {
    // Stores the text as the OCR worker would, without the model download.
    const stored = await page.evaluate(
      async ({ title, ocr }) => {
        const db = await new Promise<IDBDatabase>((resolve, reject) => {
          const request = indexedDB.open("fastscan");
          request.onsuccess = () => resolve(request.result);
          request.onerror = () => reject(request.error);
        });
        const done = <T>(request: IDBRequest<T>) =>
          new Promise<T>((resolve, reject) => {
            request.onsuccess = () => resolve(request.result);
            request.onerror = () => reject(request.error);
          });
        const tx = db.transaction(["documents", "pages"], "readwrite");
        const documents = (await done(tx.objectStore("documents").getAll())) as {
          id: string;
          title: string;
          pageIds: string[];
        }[];
        const doc = documents.find((d) => d.title === title);
        const pageId = doc?.pageIds[0];
        if (!pageId) return false;
        const pages = tx.objectStore("pages");
        const record = (await done(pages.get(pageId))) as Record<string, unknown>;
        await done(pages.put({ ...record, ocr }));
        db.close();
        return true;
      },
      { title, ocr: ROMANIAN_RECEIPT },
    );
    expect(stored).toBe(true);
  },
);

When("the user lets the app detect the type of {string}", async ({ page }, title: string) => {
  await openDocument(page, title);
  const type = page.getByRole("combobox", { name: "Document type" });
  await type.selectOption({ label: "Other" });
  await expect(page.getByText("Chosen by you.")).toBeVisible();
  await type.selectOption({ index: 0 });
});

When("the user marks the document {string} as a receipt", async ({ page }, title: string) => {
  await openDocument(page, title);
  await page.getByRole("combobox", { name: "Document type" }).selectOption({ label: "Receipt" });
  await expect(page.getByRole("heading", { name: "Receipt details" })).toBeVisible();
});

When(
  "the user enters the merchant {string} and the total {string}",
  async ({ page }, merchant: string, total: string) => {
    await page.getByRole("textbox", { name: "Merchant" }).fill(merchant);
    await page.getByRole("textbox", { name: "Total", exact: true }).fill(total);
  },
);

When("the user saves the receipt details", async ({ page }) => {
  await page.getByRole("button", { name: "Save details" }).click();
});

Then("the document type is {string}", async ({ page }, label: string) => {
  const type = page.getByRole("combobox", { name: "Document type" });
  await expect(type.locator("option:checked")).toHaveText(label);
  await expect(page.getByText("Detected from the page text.")).toBeVisible();
});

Then("the receipt total is {string}", async ({ page }, total: string) => {
  await expect(page.getByRole("textbox", { name: "Total", exact: true })).toHaveValue(total);
});

Then(
  "the library shows the type {string} for {string}",
  async ({ page }, label: string, title: string) => {
    await openLibrary(page);
    await expect(
      page
        .getByRole("list", { name: "Documents" })
        .getByRole("button", { name: new RegExp(title) }),
    ).toContainText(`Type: ${label}`);
  },
);

Then(
  "the exported CSV has the merchant {string} and the total {string}",
  async ({ page }, merchant: string, total: string) => {
    await expect(
      page.getByRole("status").filter({ hasText: "Saved the receipt details." }),
    ).toBeVisible();
    const saved = page.waitForEvent("download");
    await page.getByRole("button", { name: "Export CSV" }).click();
    const file = await saved;
    expect(file.suggestedFilename()).toBe("Lunch.csv");
    const csv = await readFile(await file.path(), "utf8");
    expect(csv).toContain(`merchant,${merchant},,,,`);
    expect(csv).toContain(`total,,,,${total},`);
  },
);

Then("the total field is marked as not valid", async ({ page }) => {
  const total = page.getByRole("textbox", { name: "Total", exact: true });
  await expect(total).toHaveAttribute("aria-invalid", "true");
  await expect(total).toHaveAccessibleDescription("Enter an amount such as 12.50.");
});
