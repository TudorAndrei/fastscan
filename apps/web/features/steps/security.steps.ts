// Steps for the Content Security Policy of the production page.

import { expect, type Page } from "@playwright/test";
import { WEBDAV_ORIGIN } from "./fake-webdav";
import { Then } from "./fixtures";

async function policy(page: Page): Promise<string> {
  const content = await page
    .locator('meta[http-equiv="Content-Security-Policy"]')
    .getAttribute("content");
  expect(content, "a CSP meta tag").not.toBeNull();
  return content ?? "";
}

Then("the page policy allows only same-origin scripts and WebAssembly", async ({ page }) => {
  expect(await policy(page)).toContain("script-src 'self' 'wasm-unsafe-eval'");
});

Then("the page policy blocks plugins and base URL changes", async ({ page }) => {
  const content = await policy(page);
  expect(content).toContain("object-src 'none'");
  expect(content).toContain("base-uri 'none'");
});

Then("the page does not run an injected inline script", async ({ page, browserConsole }) => {
  const ran = await page.evaluate(() => {
    const script = document.createElement("script");
    script.textContent = "window.__cspProbe = true";
    document.head.append(script);
    return (window as { __cspProbe?: boolean }).__cspProbe === true;
  });
  expect(ran).toBe(false);
  await expect.poll(() => browserConsole.cspViolations.length).toBe(1);
  // That violation is the expected one; any other fails the scenario in the page fixture.
  browserConsole.cspViolations.length = 0;
});

Then(
  "the page policy allows connections only to the app, HTTPS hosts and the test WebDAV server",
  async ({ page }) => {
    // Users set up their own sync targets, so any HTTPS host is allowed (spec section 15.1).
    // playwright.config.ts adds the plain-HTTP test WebDAV server; production builds do not.
    const connect = (await policy(page)).split("; ").find((part) => part.startsWith("connect-src"));
    expect(connect).toBe(`connect-src 'self' https: ${WEBDAV_ORIGIN}`);
  },
);
