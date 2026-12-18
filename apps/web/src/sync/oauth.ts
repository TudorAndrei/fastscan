// OAuth 2.0 authorization code flow with PKCE (RFC 7636) in the browser, without a client
// secret, for Google Drive and Dropbox (spec section 13.4).

import { RemoteError, httpError, send } from "./remote";

export type OAuthProviderId = "google" | "dropbox";

export interface OAuthProvider {
  id: OAuthProviderId;
  clientId: string;
  authorizeUrl: string;
  tokenUrl: string;
  /** Extra authorization parameters (scope, offline access). */
  params: Record<string, string>;
}

export const GOOGLE_DRIVE_SCOPE = "https://www.googleapis.com/auth/drive.file";

export function googleProvider(clientId: string): OAuthProvider {
  return {
    id: "google",
    clientId,
    authorizeUrl: "https://accounts.google.com/o/oauth2/v2/auth",
    tokenUrl: "https://oauth2.googleapis.com/token",
    // `drive.file`: only files that this app created. Offline access gives a refresh token.
    params: { scope: GOOGLE_DRIVE_SCOPE, access_type: "offline", prompt: "consent" },
  };
}

export function dropboxProvider(clientId: string): OAuthProvider {
  return {
    id: "dropbox",
    clientId,
    authorizeUrl: "https://www.dropbox.com/oauth2/authorize",
    tokenUrl: "https://api.dropboxapi.com/oauth2/token",
    // The app's scopes and its App folder access are set in the Dropbox App Console.
    params: { token_access_type: "offline" },
  };
}

/** The provider settings for a client id that the user entered (spec section 13.4). */
export function oauthProvider(id: OAuthProviderId, clientId: string): OAuthProvider {
  return id === "google" ? googleProvider(clientId) : dropboxProvider(clientId);
}

export interface OAuthTokens {
  accessToken: string;
  refreshToken?: string;
  /** Milliseconds since the epoch. */
  expiresAt: number;
}

/** What the app keeps in sessionStorage between the redirect and the return. */
interface PendingAuthorization {
  provider: OAuthProviderId;
  /** The user's client id when the sign-in started; the token request needs the same one. */
  clientId: string;
  state: string;
  verifier: string;
  redirectUri: string;
}

const PENDING_KEY = "fastscan.sync.oauth";

function base64url(bytes: Uint8Array): string {
  let text = "";
  for (const byte of bytes) text += String.fromCharCode(byte);
  return btoa(text).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function randomString(bytes = 32): string {
  return base64url(crypto.getRandomValues(new Uint8Array(bytes)));
}

export async function codeChallenge(verifier: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier));
  return base64url(new Uint8Array(digest));
}

/** Builds the authorization URL and keeps the PKCE verifier for the return. */
export async function startAuthorization(
  provider: OAuthProvider,
  redirectUri: string,
  storage: Storage,
): Promise<string> {
  const pending: PendingAuthorization = {
    provider: provider.id,
    clientId: provider.clientId,
    state: randomString(16),
    verifier: randomString(32),
    redirectUri,
  };
  storage.setItem(PENDING_KEY, JSON.stringify(pending));
  const url = new URL(provider.authorizeUrl);
  url.search = new URLSearchParams({
    client_id: provider.clientId,
    redirect_uri: redirectUri,
    response_type: "code",
    code_challenge: await codeChallenge(pending.verifier),
    code_challenge_method: "S256",
    state: pending.state,
    ...provider.params,
  }).toString();
  return url.href;
}

/** True when `url` is the return from an authorization that this tab started. */
export function isAuthorizationReturn(url: URL, storage: Storage): boolean {
  return url.searchParams.has("state") && storage.getItem(PENDING_KEY) !== null;
}

function parsePending(text: string | null): PendingAuthorization | undefined {
  if (text === null) return undefined;
  try {
    const raw = JSON.parse(text) as Record<string, unknown>;
    if (
      (raw.provider === "google" || raw.provider === "dropbox") &&
      typeof raw.clientId === "string" &&
      typeof raw.state === "string" &&
      typeof raw.verifier === "string" &&
      typeof raw.redirectUri === "string"
    ) {
      return raw as unknown as PendingAuthorization;
    }
  } catch {
    // Not valid; ignored.
  }
  return undefined;
}

function parseTokens(value: unknown, now: number, previous?: string): OAuthTokens {
  const raw = (typeof value === "object" && value !== null ? value : {}) as Record<string, unknown>;
  if (typeof raw.access_token !== "string" || raw.access_token === "") {
    throw new RemoteError("auth", "the sign-in did not return an access token");
  }
  const expiresIn =
    typeof raw.expires_in === "number" && raw.expires_in > 0 ? raw.expires_in : 3600;
  const refreshToken = typeof raw.refresh_token === "string" ? raw.refresh_token : previous;
  return {
    accessToken: raw.access_token,
    ...(refreshToken ? { refreshToken } : {}),
    expiresAt: now + expiresIn * 1000,
  };
}

async function tokenRequest(
  provider: OAuthProvider,
  body: Record<string, string>,
  fetcher: typeof fetch,
): Promise<unknown> {
  const response = await send(
    fetcher,
    provider.tokenUrl,
    {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: new URLSearchParams({ client_id: provider.clientId, ...body }).toString(),
    },
    "token request",
  );
  if (!response.ok) {
    const error = await httpError(response, "token request");
    // An invalid grant means the user must sign in again.
    throw response.status === 400 ? new RemoteError("auth", error.message) : error;
  }
  return response.json();
}

/**
 * Finishes the authorization after the redirect back to the app. Returns undefined when the
 * URL is not a return from this tab's authorization. Rejects when the user refused or the
 * state does not match.
 */
export async function completeAuthorization(
  url: URL,
  storage: Storage,
  fetcher: typeof fetch = fetch,
  now = Date.now(),
): Promise<{ provider: OAuthProviderId; clientId: string; tokens: OAuthTokens } | undefined> {
  const pending = parsePending(storage.getItem(PENDING_KEY));
  if (!pending) return undefined;
  storage.removeItem(PENDING_KEY);
  const state = url.searchParams.get("state");
  if (state !== pending.state)
    throw new RemoteError("auth", "the sign-in response is not for this app");
  const error = url.searchParams.get("error");
  if (error)
    throw new RemoteError("auth", error === "access_denied" ? "access was refused" : error);
  const code = url.searchParams.get("code");
  if (!code) throw new RemoteError("auth", "the sign-in response has no code");
  const tokens = parseTokens(
    await tokenRequest(
      oauthProvider(pending.provider, pending.clientId),
      {
        grant_type: "authorization_code",
        code,
        code_verifier: pending.verifier,
        redirect_uri: pending.redirectUri,
      },
      fetcher,
    ),
    now,
  );
  return { provider: pending.provider, clientId: pending.clientId, tokens };
}

/** Gives a valid access token and refreshes it when it expires. */
export class TokenSource {
  private refreshing: Promise<string> | undefined;

  constructor(
    private readonly provider: OAuthProvider,
    private tokens: OAuthTokens,
    /** Stores refreshed tokens. */
    private readonly save: (tokens: OAuthTokens) => Promise<void>,
    private readonly fetcher: typeof fetch = fetch,
    private readonly clock: () => number = Date.now,
  ) {}

  get current(): OAuthTokens {
    return this.tokens;
  }

  /** A token that is valid for at least one more minute. */
  async token(): Promise<string> {
    if (this.tokens.expiresAt - this.clock() > 60_000) return this.tokens.accessToken;
    return this.refresh();
  }

  /** Gets a new access token, for example after an HTTP 401. */
  refresh(): Promise<string> {
    this.refreshing ??= (async () => {
      try {
        const refreshToken = this.tokens.refreshToken;
        if (!refreshToken) throw new RemoteError("auth", "the sign-in has expired");
        this.tokens = parseTokens(
          await tokenRequest(
            this.provider,
            { grant_type: "refresh_token", refresh_token: refreshToken },
            this.fetcher,
          ),
          this.clock(),
          refreshToken,
        );
        await this.save(this.tokens);
        return this.tokens.accessToken;
      } finally {
        this.refreshing = undefined;
      }
    })();
    return this.refreshing;
  }
}

/**
 * Runs an authorized request; after HTTP 401 it refreshes the token once and tries again.
 * `request` gets the access token and returns the response.
 */
export async function authorized(
  tokens: TokenSource,
  request: (token: string) => Promise<Response>,
): Promise<Response> {
  const response = await request(await tokens.token());
  if (response.status !== 401) return response;
  return request(await tokens.refresh());
}
