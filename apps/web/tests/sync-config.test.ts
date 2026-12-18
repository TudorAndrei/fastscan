import "fake-indexeddb/auto";
import { describe, expect, it } from "vitest";
import {
  loadOAuthClients,
  saveOAuthClient,
  validateClientId,
  validateWebDavUrl,
} from "../src/sync/config";
import {
  clientChangeEnds,
  loadConnection,
  saveConnection,
  type Connection,
} from "../src/sync/connection";
import { idbSyncState, openSyncDb } from "../src/sync/state";

// Made-up values in the shape of real ones.
const APP_KEY = "abc123def456ghi"; // gitleaks:allow
const GOOGLE_ID = "123456789012-abcdefghijklmnopqrstuvwxyz012345.apps.googleusercontent.com";

let counter = 0;
const freshDb = () => openSyncDb(`fastscan-sync-config-test-${++counter}`);

describe("Sync settings that the user enters", () => {
  it("accepts a Google client id and a Dropbox app key, trimmed", () => {
    expect(validateClientId("google", ` ${GOOGLE_ID} `)).toBe(GOOGLE_ID);
    expect(validateClientId("dropbox", ` ${APP_KEY} `)).toBe(APP_KEY);
  });

  it("rejects values that are not a client id", () => {
    for (const bad of [
      "",
      "123",
      "GOCSPX-secret",
      "https://evil.example/x.apps.googleusercontent.com",
    ]) {
      expect(() => validateClientId("google", bad), bad).toThrow(/googleusercontent/);
    }
    const badKeys = ["", "short", "App Key With Spaces", "abc/def/ghi/jkl"]; // gitleaks:allow
    for (const bad of [...badKeys, GOOGLE_ID]) {
      expect(() => validateClientId("dropbox", bad), bad).toThrow(/app key/);
    }
  });

  it("accepts any HTTPS WebDAV folder and plain HTTP only for a test origin", () => {
    expect(validateWebDavUrl(" https://cloud.example.org/remote.php/dav/files/me/fastscan/ ")).toBe(
      "https://cloud.example.org/remote.php/dav/files/me/fastscan/",
    );
    expect(validateWebDavUrl("https://dav.other.example:8443/f/")).toBe(
      "https://dav.other.example:8443/f/",
    );
    expect(validateWebDavUrl("http://127.0.0.1:4181/dav/", ["http://127.0.0.1:4181"])).toBe(
      "http://127.0.0.1:4181/dav/",
    );
    expect(() => validateWebDavUrl("http://127.0.0.1:4181/dav/", [])).toThrow(/https:\/\//);
    expect(() => validateWebDavUrl("http://cloud.example.org/dav/")).toThrow(/https:\/\//);
    expect(() => validateWebDavUrl("cloud.example.org")).toThrow(/full address/);
  });

  it("rejects a WebDAV address with credentials, a query or a fragment", () => {
    expect(() => validateWebDavUrl("https://me:pw@cloud.example.org/dav/")).toThrow(/user name/);
    expect(() => validateWebDavUrl("https://me@cloud.example.org/dav/")).toThrow(/user name/);
    expect(() => validateWebDavUrl("https://cloud.example.org/dav/?a=1")).toThrow(/\?/);
    expect(() => validateWebDavUrl("https://cloud.example.org/dav/#x")).toThrow(/#/);
  });

  it("stores client ids in the sync database, per provider, until the user forgets them", async () => {
    const db = freshDb();
    expect(await loadOAuthClients(db)).toEqual({});
    await saveOAuthClient(db, "google", GOOGLE_ID);
    await saveOAuthClient(db, "dropbox", APP_KEY);
    expect(await loadOAuthClients(db)).toEqual({ google: GOOGLE_ID, dropbox: APP_KEY });
    await expect(saveOAuthClient(db, "google", "not a client id")).rejects.toThrow();
    expect(await saveOAuthClient(db, "google", undefined)).toEqual({ dropbox: APP_KEY });
    expect(await loadOAuthClients(db)).toEqual({ dropbox: APP_KEY });
  });

  it("keeps client ids when the sync state is cleared at a disconnect", async () => {
    const db = freshDb();
    await saveOAuthClient(db, "dropbox", APP_KEY);
    await idbSyncState(db).clear();
    expect(await loadOAuthClients(db)).toEqual({ dropbox: APP_KEY });
  });

  it("keeps the client id with OAuth tokens, so a token refresh uses the same client", async () => {
    const db = freshDb();
    const connection = {
      provider: "dropbox" as const,
      clientId: APP_KEY,
      tokens: { accessToken: "at", refreshToken: "rt", expiresAt: 1 },
    };
    await saveConnection(db, connection);
    expect(await loadConnection(db)).toEqual(connection);
    // Tokens without a client id cannot be refreshed, so they do not count as a connection.
    await (await db).put("meta", { provider: "google", tokens: connection.tokens }, "connection");
    expect(await loadConnection(db)).toBeUndefined();
  });

  it("ends a connection when its provider's client id changes or is forgotten", () => {
    const dropbox: Connection = {
      provider: "dropbox",
      clientId: APP_KEY,
      tokens: { accessToken: "at", expiresAt: 1 },
    };
    const webdav: Connection = {
      provider: "webdav",
      url: "https://a/",
      username: "u",
      password: "p",
    };
    expect(clientChangeEnds(dropbox, "dropbox", `z${APP_KEY.slice(1)}`)).toBe(true);
    expect(clientChangeEnds(dropbox, "dropbox", undefined)).toBe(true);
    expect(clientChangeEnds(dropbox, "dropbox", APP_KEY)).toBe(false);
    expect(clientChangeEnds(dropbox, "google", undefined)).toBe(false);
    expect(clientChangeEnds(webdav, "google", undefined)).toBe(false);
    expect(clientChangeEnds(undefined, "dropbox", undefined)).toBe(false);
  });
});
