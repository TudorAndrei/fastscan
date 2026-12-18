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

// ── Providers that the user sets up at run time ──

const PROVIDER = "(Google Drive|Dropbox)";
const FIELD = "(OAuth client ID|App key)";

/** Where each provider's authorization page is; the test never reaches the real one. */
const AUTHORIZE: Record<string, { pattern: string; url: string; scope?: string }> = {
  "Google Drive": {
    pattern: "https://accounts.google.com/**",
    url: "https://accounts.google.com/o/oauth2/v2/auth",
    scope: "https://www.googleapis.com/auth/drive.file",
  },
  Dropbox: {
    pattern: "https://www.dropbox.com/**",
    url: "https://www.dropbox.com/oauth2/authorize",
  },
};

/** The provider that the user chose, and the authorization request of the current scenario. */
const chosen = new WeakMap<Page, string>();
const authorization = new WeakMap<Page, URL>();

/** The app's own URL: the test build runs at the root of the base URL. */
function redirectUri(baseURL: string | undefined): string {
  return new URL("/", baseURL).href;
}

function syncRegion(page: Page) {
  return page.getByRole("region", { name: "Sync" });
}

When("the user opens the sync settings", async ({ page }) => {
  await page.goto("./");
  await openSettings(page);
  await expect(syncRegion(page)).toBeVisible();
});

Then("the user can choose WebDAV, Google Drive and Dropbox", async ({ page }) => {
  const storage = syncRegion(page).getByRole("group", { name: "Storage" });
  await expect(storage.getByRole("radio")).toHaveCount(3);
  for (const name of ["WebDAV (Nextcloud)", "Google Drive", "Dropbox"]) {
    await expect(storage.getByRole("radio", { name })).toBeVisible();
  }
});

When(new RegExp(`^the user chooses ${PROVIDER}$`), async ({ page }, provider: string) => {
  await syncRegion(page).getByRole("radio", { name: provider }).check();
  chosen.set(page, provider);
});

Then("the settings show the redirect URI of the app", async ({ page, baseURL }) => {
  const sync = syncRegion(page);
  await expect(sync.getByText("Redirect URI", { exact: true })).toBeVisible();
  await expect(sync.getByLabel("Redirect URI")).toHaveText(redirectUri(baseURL));
});

When(
  new RegExp(`^the user enters the ${FIELD} "([^"]*)" and connects$`),
  async ({ page }, field: string, clientId: string) => {
    const target = AUTHORIZE[chosen.get(page) ?? ""];
    if (target) {
      // Catches the navigation to the sign-in page and keeps its URL.
      await page.route(target.pattern, async (route) => {
        authorization.set(page, new URL(route.request().url()));
        await route.fulfill({ status: 200, contentType: "text/html", body: "<p>Sign in</p>" });
      });
    }
    const sync = syncRegion(page);
    await sync.getByRole("textbox", { name: field }).fill(clientId);
    await sync.getByRole("button", { name: /^Connect/ }).click();
  },
);

Then(
  new RegExp(`^the browser goes to the ${PROVIDER} sign-in page for the client "([^"]*)"$`),
  async ({ page }, provider: string, clientId: string) => {
    const target = AUTHORIZE[provider]!;
    await expect.poll(() => authorization.get(page)?.href).toBeDefined();
    const url = authorization.get(page)!;
    expect(`${url.origin}${url.pathname}`).toBe(target.url);
    expect(url.searchParams.get("client_id")).toBe(clientId);
    expect(url.searchParams.get("response_type")).toBe("code");
    if (target.scope) expect(url.searchParams.get("scope")).toBe(target.scope);
    expect(url.searchParams.has("client_secret")).toBe(false);
  },
);

Then("the sign-in uses PKCE with the redirect URI of the app", async ({ page, baseURL }) => {
  const url = authorization.get(page)!;
  expect(url.searchParams.get("code_challenge_method")).toBe("S256");
  expect(url.searchParams.get("code_challenge")).toMatch(/^[A-Za-z0-9_-]{43}$/);
  expect(url.searchParams.get("redirect_uri")).toBe(redirectUri(baseURL));
});

When("the user refuses access on the sign-in page", async ({ page }) => {
  const url = authorization.get(page)!;
  const back = new URL(url.searchParams.get("redirect_uri")!);
  back.search = new URLSearchParams({
    error: "access_denied",
    state: url.searchParams.get("state") ?? "",
  }).toString();
  await page.goto(back.href);
});

Then("the settings say that access was refused", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  await expect(syncRegion(page).getByRole("status")).toHaveText(
    "Could not connect: access was refused",
  );
  // The sign-in response must not stay in the address bar.
  expect(new URL(page.url()).search).toBe("");
});

Then(
  new RegExp(`^the settings keep the ${FIELD} "([^"]*)"$`),
  async ({ page }, field: string, clientId: string) => {
    const sync = syncRegion(page);
    const radio = field === "App key" ? "Dropbox" : "Google Drive";
    await sync.getByRole("radio", { name: radio }).check();
    await expect(sync.getByRole("textbox", { name: field })).toHaveValue(clientId);
    await expect(sync.getByRole("button", { name: `Forget ${field.toLowerCase()}` })).toBeVisible();
  },
);

Then("the settings say that the client ID is not valid", async ({ page }) => {
  await expect(syncRegion(page).getByRole("alert")).toContainText(".apps.googleusercontent.com");
  expect(authorization.get(page)).toBeUndefined();
});
