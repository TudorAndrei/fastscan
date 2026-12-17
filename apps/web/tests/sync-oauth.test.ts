import { describe, expect, it } from "vitest";
import {
  GOOGLE_DRIVE_SCOPE,
  TokenSource,
  codeChallenge,
  completeAuthorization,
  dropboxProvider,
  googleProvider,
  startAuthorization,
} from "../src/sync/oauth";
import { json, mockFetch } from "./support/mock-fetch";

class MemoryStorage implements Storage {
  private readonly items = new Map<string, string>();
  get length() {
    return this.items.size;
  }
  clear() {
    this.items.clear();
  }
  getItem(key: string) {
    return this.items.get(key) ?? null;
  }
  key(index: number) {
    return [...this.items.keys()][index] ?? null;
  }
  removeItem(key: string) {
    this.items.delete(key);
  }
  setItem(key: string, value: string) {
    this.items.set(key, value);
  }
}

const REDIRECT = "https://example.github.io/fastscan/";

describe("OAuth with PKCE", () => {
  it("sends Google an S256 challenge for the drive.file scope with offline access", async () => {
    const storage = new MemoryStorage();
    const url = new URL(await startAuthorization(googleProvider("g-client"), REDIRECT, storage));
    expect(url.origin + url.pathname).toBe("https://accounts.google.com/o/oauth2/v2/auth");
    const params = url.searchParams;
    expect(params.get("client_id")).toBe("g-client");
    expect(params.get("redirect_uri")).toBe(REDIRECT);
    expect(params.get("response_type")).toBe("code");
    expect(params.get("scope")).toBe(GOOGLE_DRIVE_SCOPE);
    expect(params.get("access_type")).toBe("offline");
    expect(params.get("code_challenge_method")).toBe("S256");
    const pending = JSON.parse(storage.getItem("fastscan.sync.oauth")!) as {
      verifier: string;
      state: string;
    };
    expect(pending.verifier).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(params.get("code_challenge")).toBe(await codeChallenge(pending.verifier));
    expect(params.get("state")).toBe(pending.state);
    expect(params.has("client_secret")).toBe(false);
  });

  it("asks Dropbox for a refresh token", async () => {
    const url = new URL(
      await startAuthorization(dropboxProvider("d-client"), REDIRECT, new MemoryStorage()),
    );
    expect(url.origin + url.pathname).toBe("https://www.dropbox.com/oauth2/authorize");
    expect(url.searchParams.get("token_access_type")).toBe("offline");
  });

  it("exchanges the code with the verifier and no client secret", async () => {
    const storage = new MemoryStorage();
    const provider = dropboxProvider("d-client");
    const state = new URL(await startAuthorization(provider, REDIRECT, storage)).searchParams.get(
      "state",
    )!;
    const { verifier } = JSON.parse(storage.getItem("fastscan.sync.oauth")!) as {
      verifier: string;
    };
    const mock = mockFetch(() =>
      json({ access_token: "at", refresh_token: "rt", expires_in: 14400 }),
    );

    const result = await completeAuthorization(
      new URL(`${REDIRECT}?code=the-code&state=${state}`),
      { dropbox: provider },
      storage,
      mock.fetch,
      1000,
    );
    expect(result).toEqual({
      provider: "dropbox",
      tokens: { accessToken: "at", refreshToken: "rt", expiresAt: 1000 + 14_400_000 },
    });
    const [request] = mock.requests;
    expect(request?.url.href).toBe("https://api.dropboxapi.com/oauth2/token");
    expect(request?.headers.get("Content-Type")).toBe("application/x-www-form-urlencoded");
    expect(Object.fromEntries(new URLSearchParams(request?.body))).toEqual({
      client_id: "d-client",
      grant_type: "authorization_code",
      code: "the-code",
      code_verifier: verifier,
      redirect_uri: REDIRECT,
    });
    expect(storage.getItem("fastscan.sync.oauth")).toBeNull();
  });

  it("rejects a response with another state and a refused authorization", async () => {
    const storage = new MemoryStorage();
    const provider = googleProvider("g-client");
    const mock = mockFetch(() => json({}));
    await startAuthorization(provider, REDIRECT, storage);
    await expect(
      completeAuthorization(
        new URL(`${REDIRECT}?code=c&state=forged`),
        { google: provider },
        storage,
        mock.fetch,
      ),
    ).rejects.toMatchObject({ kind: "auth" });
    const state = new URL(await startAuthorization(provider, REDIRECT, storage)).searchParams.get(
      "state",
    );
    await expect(
      completeAuthorization(
        new URL(`${REDIRECT}?error=access_denied&state=${state}`),
        { google: provider },
        storage,
        mock.fetch,
      ),
    ).rejects.toThrow("access was refused");
    expect(mock.requests).toEqual([]);
  });

  it("refreshes an access token shortly before it expires and keeps the refresh token", async () => {
    let now = 0;
    const saved: unknown[] = [];
    const mock = mockFetch(() => json({ access_token: "new", expires_in: 3600 }));
    const tokens = new TokenSource(
      googleProvider("g-client"),
      { accessToken: "old", refreshToken: "rt", expiresAt: 120_000 },
      async (value) => void saved.push(value),
      mock.fetch,
      () => now,
    );
    expect(await tokens.token()).toBe("old");
    now = 70_000;
    expect(await tokens.token()).toBe("new");
    expect(Object.fromEntries(new URLSearchParams(mock.requests[0]?.body))).toEqual({
      client_id: "g-client",
      grant_type: "refresh_token",
      refresh_token: "rt",
    });
    expect(saved).toEqual([
      { accessToken: "new", refreshToken: "rt", expiresAt: 70_000 + 3_600_000 },
    ]);
  });
});
