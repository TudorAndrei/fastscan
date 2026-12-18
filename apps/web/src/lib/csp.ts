// The Content Security Policy of the production page (spec section 15.1).
// vite.config.ts builds the <meta> tag from it; tests check it.

export interface CspOptions {
  /**
   * Plain-HTTP origins on this computer that the page may also call. Only for the test build
   * (VITE_SYNC_TEST_ORIGINS in playwright.config.ts); production builds leave it empty.
   */
  testOrigins?: readonly string[];
}

export function isLoopbackHost(hostname: string): boolean {
  return hostname === "localhost" || hostname === "127.0.0.1" || hostname === "[::1]";
}

/**
 * Parses VITE_SYNC_TEST_ORIGINS: origins separated by spaces or commas, such as
 * "http://127.0.0.1:4181". Only plain-HTTP origins on localhost, 127.0.0.1 or [::1] are
 * accepted, so the setting cannot open the policy to other hosts. Throws on anything else, so a
 * wrong value fails the build.
 */
export function parseTestOrigins(value: string | undefined): string[] {
  const items = (value ?? "").split(/[\s,]+/).filter((item) => item !== "");
  return items.map((item) => {
    let url: URL | undefined;
    try {
      url = new URL(item);
    } catch {
      url = undefined;
    }
    if (
      !url ||
      url.protocol !== "http:" ||
      !isLoopbackHost(url.hostname) ||
      url.origin !== item.replace(/\/$/, "")
    ) {
      throw new Error(
        `VITE_SYNC_TEST_ORIGINS: "${item}" must be a plain-HTTP local origin such as http://127.0.0.1:4181`,
      );
    }
    return url.origin;
  });
}

export function contentSecurityPolicy(options: CspOptions = {}): string {
  return [
    "default-src 'self'",
    // The scanner engine is WebAssembly; no inline or eval'd JavaScript.
    "script-src 'self' 'wasm-unsafe-eval'",
    // Svelte sets dynamic styles through the CSSOM, which style-src does not restrict.
    "style-src 'self'",
    // Page images and thumbnails are object URLs.
    "img-src 'self' blob:",
    "media-src 'self' blob:",
    // Each user sets up their own sync target at run time (section 13.4), and a <meta> policy
    // cannot change at run time, so the page may connect to any HTTPS host.
    `connect-src ${["'self'", "https:", ...(options.testOrigins ?? [])].join(" ")}`,
    "worker-src 'self'",
    "manifest-src 'self'",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'self'",
  ].join("; ");
}
