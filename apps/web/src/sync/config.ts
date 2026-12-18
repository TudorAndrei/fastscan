// Sync settings that each user enters at run time (spec section 13.4). The deployment registers
// no OAuth app and has no provider settings: the user brings a WebDAV folder, or their own
// Google or Dropbox app. The settings live in the "fastscan-sync" IndexedDB database.

import { isLoopbackHost, parseTestOrigins } from "../lib/csp";
import type { OAuthProviderId } from "./oauth";
import type { SyncDatabase } from "./state";

export type ProviderId = "webdav" | OAuthProviderId;

/** Every provider is always offered. */
export const PROVIDERS: readonly ProviderId[] = ["webdav", "google", "dropbox"];

export const PROVIDER_NAMES: Record<ProviderId, string> = {
  webdav: "WebDAV (Nextcloud)",
  google: "Google Drive",
  dropbox: "Dropbox",
};

/** The OAuth client id (Google) or app key (Dropbox) that the user entered, per provider. */
export type OAuthClients = Partial<Record<OAuthProviderId, string>>;

/** Plain-HTTP local origins that the test build allows (playwright.config.ts). Empty in production. */
export const SYNC_TEST_ORIGINS: readonly string[] = parseTestOrigins(
  import.meta.env.VITE_SYNC_TEST_ORIGINS,
);

const CLIENTS_KEY = "oauthClients";

// A Google OAuth client id: "<project number>-<id>.apps.googleusercontent.com".
const GOOGLE_CLIENT_ID = /^\d+-[a-z0-9]+\.apps\.googleusercontent\.com$/;
// A Dropbox app key: lower-case letters and digits (15 characters today).
const DROPBOX_APP_KEY = /^[a-z0-9]{8,32}$/;

/** Trims and checks a client id. Throws an Error with a message for the user. */
export function validateClientId(provider: OAuthProviderId, value: string): string {
  const clientId = value.trim();
  if (provider === "google" && !GOOGLE_CLIENT_ID.test(clientId)) {
    throw new Error(
      "Enter the client ID of your Google OAuth client. It ends with .apps.googleusercontent.com.",
    );
  }
  if (provider === "dropbox" && !DROPBOX_APP_KEY.test(clientId)) {
    throw new Error(
      "Enter the app key of your Dropbox app: letters and digits only, as in the App Console.",
    );
  }
  return clientId;
}

/**
 * Checks a WebDAV folder address: HTTPS, with no user name or password in it, and no query or
 * fragment. Plain HTTP is accepted only for an origin in `testOrigins`. Throws an Error with a
 * message for the user.
 */
export function validateWebDavUrl(
  value: string,
  testOrigins: readonly string[] = SYNC_TEST_ORIGINS,
): string {
  let url: URL;
  try {
    url = new URL(value.trim());
  } catch {
    throw new Error("Enter the full address of the folder, starting with https://");
  }
  if (url.username || url.password) {
    throw new Error(
      "Remove the user name and password from the address. Enter them in the fields below.",
    );
  }
  const testServer =
    url.protocol === "http:" && isLoopbackHost(url.hostname) && testOrigins.includes(url.origin);
  if (url.protocol !== "https:" && !testServer) {
    throw new Error("The folder address must start with https://");
  }
  if (url.search || url.hash) {
    throw new Error("Remove the part after ? or # from the folder address.");
  }
  return url.href;
}

function parseClients(value: unknown): OAuthClients {
  if (typeof value !== "object" || value === null) return {};
  const raw = value as Record<string, unknown>;
  const clients: OAuthClients = {};
  for (const provider of ["google", "dropbox"] as const) {
    const clientId = raw[provider];
    if (typeof clientId !== "string") continue;
    try {
      clients[provider] = validateClientId(provider, clientId);
    } catch {
      // A stored value that is not valid is ignored.
    }
  }
  return clients;
}

export async function loadOAuthClients(db: Promise<SyncDatabase>): Promise<OAuthClients> {
  return parseClients(await (await db).get("meta", CLIENTS_KEY));
}

/** Stores the client id of one provider, or deletes it when `clientId` is undefined. */
export async function saveOAuthClient(
  db: Promise<SyncDatabase>,
  provider: OAuthProviderId,
  clientId: string | undefined,
): Promise<OAuthClients> {
  const database = await db;
  const tx = database.transaction("meta", "readwrite");
  const clients = parseClients(await tx.store.get(CLIENTS_KEY));
  if (clientId === undefined) delete clients[provider];
  else clients[provider] = validateClientId(provider, clientId);
  await tx.store.put(clients, CLIENTS_KEY);
  await tx.done;
  return clients;
}
