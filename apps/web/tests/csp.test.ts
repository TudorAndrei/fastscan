import { describe, expect, it } from "vitest";
import { contentSecurityPolicy, parseWebdavOrigins, webdavAllowed } from "../src/lib/csp";

function connectSrc(policy: string): string {
  return policy.split("; ").find((part) => part.startsWith("connect-src ")) ?? "";
}

describe("Content Security Policy", () => {
  it("allows connections only to the app's own origin when no sync provider is built in", () => {
    const policy = contentSecurityPolicy();
    expect(connectSrc(policy)).toBe("connect-src 'self'");
    expect(policy).toContain("script-src 'self' 'wasm-unsafe-eval'");
    expect(policy).toContain("object-src 'none'");
  });

  it("adds only the exact hosts of each enabled provider", () => {
    expect(connectSrc(contentSecurityPolicy({ googleDrive: true }))).toBe(
      "connect-src 'self' https://oauth2.googleapis.com https://www.googleapis.com",
    );
    expect(connectSrc(contentSecurityPolicy({ dropbox: true }))).toBe(
      "connect-src 'self' https://api.dropboxapi.com https://content.dropboxapi.com",
    );
    expect(
      connectSrc(contentSecurityPolicy({ webdavOrigins: ["https://cloud.example.org"] })),
    ).toBe("connect-src 'self' https://cloud.example.org");
  });

  it("accepts WebDAV origins over HTTPS, plain HTTP only on the local host, or any HTTPS server", () => {
    expect(parseWebdavOrigins(undefined)).toEqual([]);
    expect(parseWebdavOrigins("https://a.example.org, https://b.example.org:8443/")).toEqual([
      "https://a.example.org",
      "https://b.example.org:8443",
    ]);
    expect(parseWebdavOrigins("http://127.0.0.1:4181")).toEqual(["http://127.0.0.1:4181"]);
    expect(parseWebdavOrigins("https:")).toEqual(["https:"]);
    for (const bad of [
      "http://cloud.example.org",
      "https://cloud.example.org/dav",
      "*",
      "https:,https://a.org",
    ]) {
      expect(() => parseWebdavOrigins(bad), bad).toThrow(/VITE_WEBDAV_ORIGINS/);
    }
  });

  it("checks a WebDAV address against the origins that the policy allows", () => {
    const listed = ["https://cloud.example.org"];
    expect(webdavAllowed(new URL("https://cloud.example.org/remote.php/dav/"), listed)).toBe(true);
    expect(webdavAllowed(new URL("https://other.example.org/"), listed)).toBe(false);
    expect(webdavAllowed(new URL("https://other.example.org/"), ["https:"])).toBe(true);
    expect(webdavAllowed(new URL("http://other.example.org/"), ["https:"])).toBe(false);
  });
});
