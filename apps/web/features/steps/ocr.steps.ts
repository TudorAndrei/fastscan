// Steps for the OCR viewer, full-text search and the searchable PDF.
//
// The real models are too large to download in tests. The steps store files of the right size
// in place of the models (the app checks sizes before it offers recognition and digests only
// in the OCR worker), and the network serves a stand-in OCR worker that speaks Comlink's
// message protocol and returns a fixed result. The app code runs unchanged.

import { readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { expect, type BrowserContext, type Page } from "@playwright/test";
import type { OcrResult } from "../../src/lib/types";
import { readPdfTextLayer } from "../../tests/pdf-text";
import { Given, Then, When } from "./fixtures";
import { openDocument, openLibrary, openSettings } from "./navigation";

interface ManifestEntry {
  file: string;
  size: number;
}

const manifest = JSON.parse(
  readFileSync(new URL("../../../../models/manifest.json", import.meta.url), "utf8"),
) as { models: ManifestEntry[] };

/** One line of words on the first third of the page, in processed-page pixels. */
function resultFor(text: string): OcrResult {
  const words = text.split(" ").map((word, index) => ({
    text: word,
    bounds: { x: 40 + index * 120, y: 60, width: 110, height: 30 },
    confidence: 0.9,
  }));
  const bounds = { x: 40, y: 60, width: words.length * 120 - 10, height: 30 };
  return {
    text,
    blocks: [{ text, bounds, lines: [{ text, bounds, words }] }],
    language: "romanian",
    confidence: 0.9,
  };
}

/**
 * A module worker that answers Comlink requests: `init` succeeds, `recognize` fails `failures`
 * times and then returns `result`.
 */
function stubWorker(result: OcrResult, failures: number): string {
  return `
let failures = ${failures};
const result = ${JSON.stringify(result)};
self.addEventListener("message", (event) => {
  const { id, type, path } = event.data ?? {};
  if (typeof id !== "string") return;
  let wire = { type: "RAW", value: undefined };
  if (type === "APPLY" && path?.[0] === "init") {
    wire = { type: "RAW", value: { engineVersion: "stub" } };
  } else if (type === "APPLY" && path?.[0] === "recognize") {
    if (failures > 0) {
      failures -= 1;
      wire = {
        type: "HANDLER",
        name: "throw",
        value: { isError: true, value: { name: "Error", message: "The recognition model stopped." } },
      };
    } else {
      wire = { type: "RAW", value: result };
    }
  }
  self.postMessage({ ...wire, id });
});
`;
}

async function enableStubOcr(
  page: Page,
  context: BrowserContext,
  result: OcrResult,
  failures: number,
): Promise<void> {
  // Also routes the service worker's precache request for the worker script.
  await context.route("**/assets/ocr.worker-*.js", (route) =>
    route.fulfill({
      status: 200,
      contentType: "text/javascript",
      body: stubWorker(result, failures),
    }),
  );
  // A service worker from an earlier step may have cached the real worker script already.
  if (page.url().startsWith("http")) {
    await page.evaluate(async () => {
      for (const registration of await navigator.serviceWorker.getRegistrations()) {
        await registration.unregister();
      }
      for (const key of await caches.keys()) await caches.delete(key);
    });
  }
  await page.goto("./");
  await page.evaluate(async (models: ManifestEntry[]) => {
    const root = await navigator.storage.getDirectory();
    const dir = await root.getDirectoryHandle("models", { create: true });
    for (const model of models) {
      const file = await dir.getFileHandle(model.file, { create: true });
      const writable = await file.createWritable();
      await writable.write(new Uint8Array(model.size));
      await writable.close();
    }
  }, manifest.models);
  await openSettings(page);
  const toggle = page.getByRole("checkbox", { name: /Recognize text/ });
  await expect(toggle).toBeEnabled();
  await toggle.check();
  await openLibrary(page);
}

Given("text recognition reads {string} on every page", async ({ page, context }, text: string) => {
  await enableStubOcr(page, context, resultFor(text), 0);
});

Given(
  "text recognition fails once, then reads {string}",
  async ({ page, context, browserConsole }, text: string) => {
    await enableStubOcr(page, context, resultFor(text), 1);
    // The app logs the expected failure as a warning.
    browserConsole.problems.length = 0;
  },
);

async function openText(page: Page, number: number, title: string): Promise<void> {
  await openDocument(page, title);
  await page.getByRole("button", { name: `View page ${number}` }).click();
  const viewer = page.getByRole("dialog", { name: "Page viewer" });
  const toggle = viewer.getByRole("button", { name: "Text", exact: true });
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
}

function textLines(page: Page) {
  return page
    .getByRole("dialog", { name: "Page viewer" })
    .getByRole("listbox", { name: "Text lines" });
}

When(
  "the user opens the text of page {int} of {string}",
  async ({ page }, number: number, title: string) => {
    await openText(page, number, title);
  },
);

Given("the text of {string} is recognized", async ({ page }, title: string) => {
  await openText(page, 1, title);
  await expect(textLines(page).getByRole("option")).not.toHaveCount(0, { timeout: 30_000 });
  await page.getByRole("button", { name: "Close viewer" }).click();
  await expect(page.getByRole("dialog", { name: "Page viewer" })).toBeHidden();
});

Then("the viewer shows the recognized text {string}", async ({ page }, text: string) => {
  await expect(textLines(page)).toHaveText(text, { timeout: 30_000 });
});

Then(
  "the viewer shows the language {string} and the confidence {string}",
  async ({ page }, language: string, confidence: string) => {
    const section = page.getByRole("region", { name: "Recognized text" });
    await expect(section).toContainText(`Language: ${language}`);
    await expect(section).toContainText(`Confidence: ${confidence}`);
  },
);

Then("focusing the first text line highlights its words on the page", async ({ page }) => {
  const highlight = page.getByTestId("text-highlight");
  await expect(highlight).toHaveCount(0);
  await textLines(page).getByRole("option").first().focus();
  await expect(textLines(page).getByRole("option").first()).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(highlight).toBeVisible();
  // The line box and one box per word, at the recognized positions.
  const boxes = highlight.locator("rect");
  const words = (await textLines(page).getByRole("option").first().innerText()).split(" ");
  await expect(boxes).toHaveCount(1 + words.length);
  await expect(boxes.nth(1)).toHaveAttribute("x", "40");
  await expect(boxes.nth(1)).toHaveAttribute("y", "60");
});

Then("the user can copy the recognized text", async ({ page, context, baseURL }) => {
  await context.grantPermissions(
    ["clipboard-read", "clipboard-write"],
    baseURL ? { origin: new URL(baseURL).origin } : {},
  );
  const expected = await textLines(page).innerText();
  await page.getByRole("button", { name: "Copy text" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Text copied." })).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(expected.trim());
});

When("the user searches the library for {string}", async ({ page }, query: string) => {
  await openLibrary(page);
  await page.getByRole("searchbox", { name: "Search documents" }).fill(query);
});

Then(
  "the search results show only {string} with page {int} and the match {string}",
  async ({ page }, title: string, number: number, match: string) => {
    const results = page.getByRole("list", { name: "Search results" });
    await expect(results.locator(":scope > li")).toHaveCount(1);
    await expect(results.locator(":scope > li").first()).toContainText(title);
    await expect(page.getByRole("status").filter({ hasText: "1 document found" })).toBeVisible();
    const pages = results.getByRole("list", { name: `Pages of ${title} with the text` });
    const hit = pages.getByRole("button", { name: new RegExp(`^Page ${number}\\b`) });
    await expect(hit).toBeVisible();
    await expect(hit.locator("mark")).toHaveText(match);
  },
);

When("the user opens the page {int} search result", async ({ page }, number: number) => {
  await page
    .getByRole("list", { name: "Search results" })
    .getByRole("button", { name: new RegExp(`^Page ${number}\\b`) })
    .click();
  await expect(page.getByRole("dialog", { name: "Page viewer" })).toBeVisible();
});

const pdfDownloads = new WeakMap<Page, string>();

When("the user exports the document as a PDF", async ({ page, $testInfo }) => {
  const saved = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export PDF" }).click();
  const file = await saved;
  const path = $testInfo.outputPath(file.suggestedFilename());
  await file.saveAs(path);
  pdfDownloads.set(page, path);
});

Then("the PDF has the invisible text {string}", async ({ page }, text: string) => {
  const path = pdfDownloads.get(page);
  expect(path).toBeDefined();
  if (!path) return;
  const layer = readPdfTextLayer(new Uint8Array(await readFile(path)));
  expect(layer.texts).toEqual([text]);
  expect(layer.invisible).toBe(true);
});

Then("the viewer says that text recognition failed", async ({ page, browserConsole }) => {
  const alert = page.getByRole("dialog", { name: "Page viewer" }).getByRole("alert");
  await expect(alert).toContainText("Text recognition failed: The recognition model stopped.", {
    timeout: 30_000,
  });
  browserConsole.problems.length = 0;
});

When("the user tries the recognition again", async ({ page }) => {
  await page
    .getByRole("dialog", { name: "Page viewer" })
    .getByRole("button", { name: "Try again" })
    .click();
});

Then("the viewer says that the text recognition models are needed", async ({ page }) => {
  await expect(page.getByRole("region", { name: "Recognized text" })).toContainText(
    "Text recognition needs the models.",
  );
});

When("the user follows the link to Settings", async ({ page }) => {
  await page.getByRole("button", { name: "Open Settings" }).click();
});

Then("the settings show the text recognition models", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Text recognition" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Download models" })).toBeVisible();
});
