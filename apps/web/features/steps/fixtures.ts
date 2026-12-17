// Fixtures for the PWA features. The steps in this directory use them.

import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium, expect, type BrowserContext, type Page } from "@playwright/test";
import { createBdd, test as base } from "playwright-bdd";

/** Browser messages of one scenario. */
export interface Console {
  /** Warnings and errors, in order. */
  problems: string[];
  /** CSP violation reports. Any entry fails the scenario. */
  cspViolations: string[];
}

export const test = base.extend<{
  context: BrowserContext;
  page: Page;
  browserConsole: Console;
  /** URLs in the offline cache, without query strings. */
  cachedUrls: string[];
}>({
  // Chromium never installs from an incognito profile, and default contexts are incognito.
  context: async ({ baseURL, channel, viewport }, use) => {
    const dir = await mkdtemp(join(tmpdir(), "fastscan-pwa-"));
    const context = await chromium.launchPersistentContext(dir, {
      ...(channel ? { channel } : {}),
      ...(baseURL ? { baseURL } : {}),
      viewport,
    });
    await use(context);
    await context.close();
    await rm(dir, { recursive: true, force: true });
  },
  // oxlint-disable-next-line no-empty-pattern -- Playwright requires a destructured first argument.
  browserConsole: async ({}, use) => {
    await use({ problems: [], cspViolations: [] });
  },
  // Every scenario also checks that the production CSP blocks nothing the app needs.
  page: async ({ context, browserConsole }, use) => {
    const page = context.pages()[0] ?? (await context.newPage());
    page.on("console", (message) => {
      const text = message.text();
      if (text.includes("Content Security Policy")) browserConsole.cspViolations.push(text);
      if (message.type() === "warning" || message.type() === "error") {
        browserConsole.problems.push(text);
      }
    });
    await use(page);
    expect(browserConsole.cspViolations, "CSP violations").toEqual([]);
  },
  // oxlint-disable-next-line no-empty-pattern -- Playwright requires a destructured first argument.
  cachedUrls: async ({}, use) => {
    await use([]);
  },
});

export const { Given, When, Then } = createBdd(test);
