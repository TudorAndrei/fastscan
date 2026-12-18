import { describe, expect, it } from "vitest";
import { contentSecurityPolicy, parseTestOrigins } from "../src/lib/csp";

function connectSrc(policy: string): string {
  return policy.split("; ").find((part) => part.startsWith("connect-src ")) ?? "";
}

describe("Content Security Policy", () => {
  it("allows connections to the app and to HTTPS hosts only, for sync targets that the user sets up", () => {
    const policy = contentSecurityPolicy();
    expect(connectSrc(policy)).toBe("connect-src 'self' https:");
    expect(policy).toContain("default-src 'self'");
    expect(policy).toContain("script-src 'self' 'wasm-unsafe-eval'");
    expect(policy).toContain("object-src 'none'");
    expect(policy).toContain("base-uri 'none'");
  });

  it("adds the local test origins of a test build", () => {
    expect(connectSrc(contentSecurityPolicy({ testOrigins: ["http://127.0.0.1:4181"] }))).toBe(
      "connect-src 'self' https: http://127.0.0.1:4181",
    );
  });

  it("accepts only plain-HTTP local origins as test origins", () => {
    expect(parseTestOrigins(undefined)).toEqual([]);
    expect(parseTestOrigins("http://127.0.0.1:4181, http://localhost:8080/")).toEqual([
      "http://127.0.0.1:4181",
      "http://localhost:8080",
    ]);
    for (const bad of [
      "https://cloud.example.org",
      "http://cloud.example.org",
      "http://127.0.0.1:4181/dav",
      "http://user:pw@127.0.0.1:4181",
      "https:",
      "*",
    ]) {
      expect(() => parseTestOrigins(bad), bad).toThrow(/VITE_SYNC_TEST_ORIGINS/);
    }
  });
});
