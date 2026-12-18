// Fixtures for the PWA features. The steps in this directory use them.

import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium, expect, type BrowserContext, type Page } from "@playwright/test";
import { createBdd, test as base } from "playwright-bdd";
import { writeFakeCameraVideo } from "./fake-camera";
import { FakeWebDav } from "./fake-webdav";

/** Browser messages of one scenario. */
export interface Console {
  /** Warnings and errors, in order. */
  problems: string[];
  /** CSP violation reports. Any entry fails the scenario. */
  cspViolations: string[];
}

/**
 * Stand-in OCR worker scripts, per browser context (features/steps/ocr.steps.ts). The context
 * routes the worker script from its start: a route added later must attach to every worker,
 * and the threaded scanner build's pool workers sleep in Atomics.wait and never answer.
 */
export const ocrWorkerStubs = new WeakMap<BrowserContext, string>();

export const test = base.extend<{
  context: BrowserContext;
  page: Page;
  browserConsole: Console;
  /** URLs in the offline cache, without query strings. */
  cachedUrls: string[];
  /** A WebDAV server for sync, running for one scenario. */
  webdav: FakeWebDav;
  /** The app in a second browser profile: another device of the same user. */
  secondPage: Page;
}>({
  // Chromium never installs from an incognito profile, and default contexts are incognito.
  context: async ({ baseURL, channel, viewport }, use) => {
    const dir = await mkdtemp(join(tmpdir(), "fastscan-pwa-"));
    const video = join(dir, "camera.y4m");
    await writeFakeCameraVideo(video);
    const context = await chromium.launchPersistentContext(join(dir, "profile"), {
      ...(channel ? { channel } : {}),
      ...(baseURL ? { baseURL } : {}),
      viewport,
      // A fake camera that shows the still page in camera.y4m, with no permission prompt.
      args: [
        "--use-fake-ui-for-media-stream",
        "--use-fake-device-for-media-stream",
        `--use-file-for-fake-video-capture=${video}`,
      ],
      permissions: ["camera"],
    });
    // Also routes the service worker's precache request for the worker script.
    await context.route("**/assets/ocr.worker-*.js", async (route) => {
      const body = ocrWorkerStubs.get(context);
      if (body === undefined) await route.continue();
      else await route.fulfill({ status: 200, contentType: "text/javascript", body });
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
  // oxlint-disable-next-line no-empty-pattern -- Playwright requires a destructured first argument.
  webdav: async ({}, use) => {
    const server = new FakeWebDav();
    await server.start();
    await use(server);
    await server.stop();
  },
  secondPage: async ({ baseURL, channel, viewport, browserConsole }, use) => {
    const dir = await mkdtemp(join(tmpdir(), "fastscan-pwa-second-"));
    const context = await chromium.launchPersistentContext(join(dir, "profile"), {
      ...(channel ? { channel } : {}),
      ...(baseURL ? { baseURL } : {}),
      viewport,
    });
    const page = context.pages()[0] ?? (await context.newPage());
    page.on("console", (message) => {
      if (message.text().includes("Content Security Policy")) {
        browserConsole.cspViolations.push(message.text());
      }
    });
    await use(page);
    await context.close();
    await rm(dir, { recursive: true, force: true });
    expect(browserConsole.cspViolations, "CSP violations on the second device").toEqual([]);
  },
});

export const { Given, When, Then } = createBdd(test);
