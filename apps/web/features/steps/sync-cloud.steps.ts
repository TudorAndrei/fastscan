// Steps for sync through Google Drive and Dropbox, against the fakes in fake-cloud.ts: the full
// sign-in (authorization code with PKCE), the file API, and the token refresh.

import { expect, type Page } from "@playwright/test";
import type { FakeCloud } from "./fake-cloud";
import type { FakeOAuth } from "./fake-oauth";
import { Given, Then, When } from "./fixtures";
import { openApp, openSettings } from "./navigation";

const PROVIDER = "(Google Drive|Dropbox)";

/** The user's own app: the field in the settings and a client id of the right form. */
const APPS: Record<string, { field: string; clientId: string }> = {
  "Google Drive": {
    field: "OAuth client ID",
    clientId: "123456789012-fakeclientforsync.apps.googleusercontent.com",
  },
  Dropbox: { field: "App key", clientId: "fakeappkey12345" },
};

function oauth(cloud: FakeCloud, provider: string): FakeOAuth {
  return provider === "Dropbox" ? cloud.dropboxOAuth : cloud.googleOAuth;
}

/** The files of the provider's sync folder: path to text. */
function documents(cloud: FakeCloud, provider: string): Map<string, string> {
  return provider === "Dropbox" ? cloud.dropbox.documents() : cloud.drive.documents();
}

/** The titles of the documents in the provider's sync folder. */
function titles(cloud: FakeCloud, provider: string): string[] {
  return [...documents(cloud, provider)]
    .filter(([path]) => path.endsWith("/document.json"))
    .map(([, text]) => (JSON.parse(text) as { title: string }).title)
    .sort();
}

function syncRegion(page: Page) {
  return page.getByRole("region", { name: "Sync" });
}

/** Enters the user's client id and starts the sign-in; the fake sign-in page answers at once. */
async function startSignIn(page: Page, provider: string): Promise<void> {
  await openSettings(page);
  const sync = syncRegion(page);
  const app = APPS[provider]!;
  await sync.getByRole("radio", { name: provider }).check();
  await sync.getByRole("textbox", { name: app.field }).fill(app.clientId);
  await sync.getByRole("button", { name: `Connect ${provider}` }).click();
}

/** Signs in and waits for the first sync after the return to the app. */
async function connect(page: Page, provider: string): Promise<void> {
  await startSignIn(page, provider);
  const sync = syncRegion(page);
  await expect(sync.getByText("Connected to")).toBeVisible({ timeout: 30_000 });
  await expect(sync).toContainText(provider);
  await expect(sync.getByRole("status")).toHaveText("Sync complete.", { timeout: 30_000 });
  // The code and the state must not stay in the address bar.
  expect(new URL(page.url()).search).toBe("");
}

Given(new RegExp(`^a ${PROVIDER} account for sync$`), async ({ cloud }, provider: string) => {
  expect(documents(cloud, provider).size).toBe(0);
});

Given(
  new RegExp(
    `^the ${PROVIDER} sign-in page answers with (the state of another request|a code for another PKCE challenge)$`,
  ),
  async ({ cloud }, provider: string, answer: string) => {
    oauth(cloud, provider).consent = answer.startsWith("the state")
      ? "otherState"
      : "otherChallenge";
  },
);

When(
  new RegExp(`^the user connects ${PROVIDER} with their own app and signs in$`),
  async ({ page }, provider: string) => {
    await connect(page, provider);
  },
);

When(
  new RegExp(`^the user connects ${PROVIDER} with their own app$`),
  async ({ page }, provider: string) => {
    await openApp(page);
    await startSignIn(page, provider);
  },
);

When(
  new RegExp(`^the user connects the same ${PROVIDER} account on a second device$`),
  async ({ secondPage }, provider: string) => {
    await openApp(secondPage);
    await connect(secondPage, provider);
  },
);

Then(
  new RegExp(`^${PROVIDER} has the document "([^"]*)"$`),
  async ({ cloud }, provider: string, title: string) => {
    await expect.poll(() => titles(cloud, provider)).toEqual([title]);
  },
);

When(new RegExp(`^the ${PROVIDER} access token expires$`), async ({ cloud }, provider: string) => {
  oauth(cloud, provider).expireAccessTokens();
});

Then(
  new RegExp(`^the app got a new access token from ${PROVIDER}$`),
  async ({ cloud }, provider: string) => {
    expect(oauth(cloud, provider).grants).toEqual(["authorization_code", "refresh_token"]);
  },
);

Then("the settings say {string}", async ({ page }, text: string) => {
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible({ timeout: 30_000 });
  await expect(syncRegion(page).getByRole("status")).toHaveText(text);
  expect(new URL(page.url()).search).toBe("");
});

Then(
  new RegExp(`^the app has no ${PROVIDER} tokens$`),
  async ({ page, cloud }, provider: string) => {
    // Not connected: the settings offer the providers, and the user's app is kept.
    const sync = syncRegion(page);
    await sync.getByRole("radio", { name: provider }).check();
    await expect(sync.getByRole("button", { name: `Connect ${provider}` })).toBeVisible();
    await expect(sync.getByRole("textbox", { name: APPS[provider]!.field })).toHaveValue(
      APPS[provider]!.clientId,
    );
    // The connection, with the tokens, is the "connection" entry of the sync database.
    const stored = await page.evaluate(
      () =>
        new Promise<unknown>((resolve, reject) => {
          const open = indexedDB.open("fastscan-sync");
          open.onerror = () => reject(open.error);
          open.onsuccess = () => {
            const get = open.result.transaction("meta").objectStore("meta").get("connection");
            get.onerror = () => reject(get.error);
            get.onsuccess = () => {
              open.result.close();
              resolve(get.result);
            };
          };
        }),
    );
    expect(stored).toBeUndefined();
    expect(oauth(cloud, provider).grants).toEqual([]);
  },
);
