import { expect } from "@playwright/test";
import { Given, Then, When, test } from "./fixtures";
import { openApp, openDocument, openSettings } from "./navigation";

const model = process.env.FASTSCAN_UVDOC_MODEL;
const photo = process.env.FASTSCAN_UVDOC_PHOTO;

Given("a document with the local UVDoc test photo", async ({ page }) => {
  test.skip(
    !model || !photo,
    "Set FASTSCAN_UVDOC_MODEL and FASTSCAN_UVDOC_PHOTO for local inference.",
  );
  await openApp(page);
  await page.locator('input[type="file"][accept="image/*"]').setInputFiles(photo!);
  await expect(page.getByRole("button", { name: "Page 1 options" })).toBeVisible();
});

When("the user selects an invalid UVDoc file", async ({ page }) => {
  await page.getByLabel("UVDoc model file").setInputFiles({
    name: "wrong.onnx",
    mimeType: "application/octet-stream",
    buffer: Buffer.from("invalid"),
  });
});

Then("the editor reports a UVDoc file error", async ({ page }) => {
  await expect(page.getByRole("alert")).toContainText("Select the FastScan export");
  await expect(page.getByRole("button", { name: "Load UVDoc model" })).toBeEnabled();
});

When("the user flattens the full photo with UVDoc", async ({ page }) => {
  await page.getByRole("button", { name: "Full image" }).click();
  await page.getByLabel("UVDoc model file").setInputFiles(model!);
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
  await expect(page.getByRole("button", { name: "Load UVDoc model" })).toBeEnabled();
  await openDocument(page, title);
});
