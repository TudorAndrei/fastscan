import { describe, expect, it } from "vitest";
import { withIsolationHeaders } from "../src/lib/isolation";

describe("withIsolationHeaders", () => {
  it("adds COOP and COEP and keeps the body, status and other headers", async () => {
    const original = new Response("<!doctype html>", {
      status: 200,
      headers: { "content-type": "text/html" },
    });
    const response = withIsolationHeaders(original);
    expect(response.headers.get("cross-origin-opener-policy")).toBe("same-origin");
    expect(response.headers.get("cross-origin-embedder-policy")).toBe("require-corp");
    expect(response.headers.get("content-type")).toBe("text/html");
    expect(response.status).toBe(200);
    expect(await response.text()).toBe("<!doctype html>");
  });

  it("does not change redirects", () => {
    const redirect = Response.redirect("https://example.test/", 303);
    expect(withIsolationHeaders(redirect)).toBe(redirect);
  });
});
