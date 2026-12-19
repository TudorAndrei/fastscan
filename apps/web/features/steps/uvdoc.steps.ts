import { existsSync } from "node:fs";
import { expect } from "@playwright/test";
import { Given, Then, When, test } from "./fixtures";
import { openApp, openDocument, openSettings } from "./navigation";

const model = new URL("../../public/models/uvdoc.onnx", import.meta.url);
const photo = process.env.FASTSCAN_UVDOC_PHOTO;

Given("the first UVDoc download has an invalid size", async ({ page }) => {
  await page.route("**/models/uvdoc.onnx", (route) => route.fulfill({ body: "incomplete" }), {
    times: 1,
  });
  await openApp(page);
  await openSettings(page);
});

When("the user requests UVDoc in Settings", async ({ page }) => {
  await page.getByRole("button", { name: "Download UVDoc model" }).click();
});

Then("Settings offers a new UVDoc download", async ({ page }) => {
  await expect(page.getByRole("alert")).toContainText("uvdoc.onnx has the wrong size");
  await expect(page.getByRole("button", { name: "Retry UVDoc download" })).toBeEnabled();
});

Given("a document with the local UVDoc test photo", async ({ page }) => {
  test.skip(
    !existsSync(model) || !photo,
    "Run mise run fetch-uvdoc and set FASTSCAN_UVDOC_PHOTO for local inference.",
  );
  await openApp(page);
  await page.locator('input[type="file"][accept="image/*"]').setInputFiles(photo!);
  await expect(page.getByRole("button", { name: "Page 1 options" })).toBeVisible();
});

When("the user downloads UVDoc in Settings and reopens the document", async ({ page }) => {
  const title = await page.getByRole("textbox", { name: "Document title" }).inputValue();
  await openSettings(page);
  await page.getByRole("button", { name: "Download UVDoc model" }).click();
  await expect(page.getByRole("button", { name: "Remove UVDoc model" })).toBeEnabled();
  await expect(page.getByRole("button", { name: "Download models", exact: true })).toBeEnabled();
  await openDocument(page, title);
});

When("the server sends an invalid UVDoc model during flattening", async ({ page }) => {
  await page.route("**/models/uvdoc.onnx", (route) => route.fulfill({ body: "invalid" }));
  await page.getByRole("button", { name: /Flatten with UVDoc/ }).click();
});

Then("the editor reports a UVDoc file error", async ({ page }) => {
  await expect(page.getByRole("alert")).toContainText("uvdoc.onnx has the wrong size");
  await expect(page.getByRole("button", { name: /Flatten with UVDoc.*download/ })).toBeEnabled();
});

When("the user flattens the full photo with UVDoc", async ({ page }) => {
  await page.getByRole("button", { name: "Full image" }).click();
  await page.getByRole("button", { name: /Flatten with UVDoc/ }).click();
  await expect(page.getByRole("button", { name: "Undo UVDoc" })).toBeVisible({ timeout: 30000 });
  await expect(page.getByRole("img", { name: "Page after adjustments" })).toBeVisible();
});

Then("the saved UVDoc correction is active", async ({ page }) => {
  await expect(page.getByRole("button", { name: "Undo UVDoc" })).toBeEnabled();
});

When("the user moves the top left corner of the corrected page", async ({ page }) => {
  await page.getByRole("button", { name: "Top-left corner" }).press("ArrowRight");
});

Then("the editor requests a new UVDoc correction", async ({ page }) => {
  await expect(page.getByText("The crop changed.", { exact: false })).toBeVisible();
  await expect(page.getByRole("button", { name: "Flatten with UVDoc" })).toBeEnabled();
});

When("the user stops a UVDoc correction", async ({ page }) => {
  const button = page.getByRole("button", { name: "Flatten with UVDoc" });
  await button.click();
  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await expect(button).toBeEnabled();
});

When("the user applies UVDoc again", async ({ page }) => {
  await page.getByRole("button", { name: "Flatten with UVDoc" }).click();
  await expect(page.getByRole("button", { name: "Undo UVDoc" })).toBeVisible({ timeout: 30000 });
});

When("the user removes the UVDoc model and reopens the document", async ({ page }) => {
  const title = await page.getByRole("textbox", { name: "Document title" }).inputValue();
  await openSettings(page);
  await page.getByRole("button", { name: "Remove UVDoc model" }).click();
  await expect(page.getByRole("button", { name: "Download UVDoc model" })).toBeEnabled();
  await openDocument(page, title);
});
