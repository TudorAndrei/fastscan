// The connected sync provider and its credentials (spec section 13.4).
//
// Credentials stay on this device, in the sync IndexedDB database. Any script that runs on the
// app's origin can read them; the strict CSP (section 15.1) is the protection against that.

import type { OAuthProviderId, OAuthTokens } from "./oauth";
import { TokenSource, oauthProvider } from "./oauth";
import { DropboxRemote, revokeDropbox } from "./providers/dropbox";
import { GoogleDriveRemote, revokeGoogle } from "./providers/google-drive";
import { WebDavRemote, type WebDavConfig } from "./providers/webdav";
import type { RemoteStore } from "./remote";
import type { SyncDatabase } from "./state";

export type Connection =
  | ({ provider: "webdav" } & WebDavConfig)
  | {
      provider: OAuthProviderId;
      /** The user's client id that the tokens belong to; a refresh must send the same one. */
      clientId: string;
      tokens: OAuthTokens;
    };

const KEY = "connection";

function parseTokens(value: unknown): OAuthTokens | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const raw = value as Record<string, unknown>;
  if (typeof raw.accessToken !== "string" || typeof raw.expiresAt !== "number") return undefined;
  return {
    accessToken: raw.accessToken,
    expiresAt: raw.expiresAt,
    ...(typeof raw.refreshToken === "string" ? { refreshToken: raw.refreshToken } : {}),
  };
}

export function parseConnection(value: unknown): Connection | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const raw = value as Record<string, unknown>;
  if (raw.provider === "webdav") {
    if (
      typeof raw.url !== "string" ||
      typeof raw.username !== "string" ||
      typeof raw.password !== "string"
    ) {
      return undefined;
    }
    return { provider: "webdav", url: raw.url, username: raw.username, password: raw.password };
  }
  if (raw.provider === "google" || raw.provider === "dropbox") {
    const tokens = parseTokens(raw.tokens);
    if (!tokens || typeof raw.clientId !== "string" || raw.clientId === "") return undefined;
    return { provider: raw.provider, clientId: raw.clientId, tokens };
  }
  return undefined;
}

export async function loadConnection(db: Promise<SyncDatabase>): Promise<Connection | undefined> {
  return parseConnection(await (await db).get("meta", KEY));
}

export async function saveConnection(
  db: Promise<SyncDatabase>,
  connection: Connection,
): Promise<void> {
  await (await db).put("meta", connection, KEY);
}

export async function deleteConnection(db: Promise<SyncDatabase>): Promise<void> {
  await (await db).delete("meta", KEY);
}

/** The RemoteStore for a connection. Refreshed OAuth tokens are saved with `save`. */
export function createRemote(
  connection: Connection,
  save: (connection: Connection) => Promise<void>,
  fetcher: typeof fetch = fetch,
): RemoteStore {
  if (connection.provider === "webdav") return new WebDavRemote(connection, fetcher);
  const tokens = new TokenSource(
    oauthProvider(connection.provider, connection.clientId),
    connection.tokens,
    (next) => save({ ...connection, tokens: next }),
    fetcher,
  );
  return connection.provider === "google"
    ? new GoogleDriveRemote(tokens, fetcher)
    : new DropboxRemote(tokens, fetcher);
}

/**
 * True when storing `clientId` (undefined: forgetting it) for `provider` makes `connection`
 * unusable: its tokens belong to another client of the same provider, so the app must
 * disconnect first.
 */
export function clientChangeEnds(
  connection: Connection | undefined,
  provider: OAuthProviderId,
  clientId: string | undefined,
): boolean {
  return (
    connection !== undefined && connection.provider === provider && connection.clientId !== clientId
  );
}

/** Revokes the provider's tokens where its API allows it. WebDAV app passwords are revoked on the server. */
export async function revoke(connection: Connection, fetcher: typeof fetch = fetch): Promise<void> {
  if (connection.provider === "google") {
    await revokeGoogle(connection.tokens.refreshToken ?? connection.tokens.accessToken, fetcher);
  } else if (connection.provider === "dropbox") {
    await revokeDropbox(connection.tokens.accessToken, fetcher);
  }
}
