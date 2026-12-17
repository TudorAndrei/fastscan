// The Content Security Policy of the production page (spec section 15.1).
// vite.config.ts builds the <meta> tag from it; tests check it.

/** Hosts that Google Drive sync calls: the token endpoint and the Drive API (with uploads). */
export const GOOGLE_DRIVE_ORIGINS = ["https://oauth2.googleapis.com", "https://www.googleapis.com"];
/** Hosts that Dropbox sync calls: the API (with the token endpoint) and the content API. */
export const DROPBOX_ORIGINS = ["https://api.dropboxapi.com", "https://content.dropboxapi.com"];
/** The value of VITE_WEBDAV_ORIGINS that allows any HTTPS WebDAV server. */
export const ANY_HTTPS = "https:";

export interface CspOptions {
  googleDrive?: boolean;
  dropbox?: boolean;
  /** Exact origins of WebDAV servers, or [ANY_HTTPS]. */
  webdavOrigins?: readonly string[];
}

function isLocalHost(hostname: string): boolean {
  return hostname === "localhost" || hostname === "127.0.0.1" || hostname === "[::1]";
}

/**
 * Parses VITE_WEBDAV_ORIGINS: origins separated by spaces or commas, such as
 * "https://cloud.example.org", or the single value "https:". Plain HTTP is only for a local
 * test server. Throws on anything else, so a wrong build setting fails the build.
 */
export function parseWebdavOrigins(value: string | undefined): string[] {
  const items = (value ?? "").split(/[\s,]+/).filter((item) => item !== "");
  if (items.length === 1 && items[0] === ANY_HTTPS) return [ANY_HTTPS];
  return items.map((item) => {
    let url: URL;
    try {
      url = new URL(item);
    } catch {
      throw new Error(`VITE_WEBDAV_ORIGINS: "${item}" is not an origin`);
    }
    const secure =
      url.protocol === "https:" || (url.protocol === "http:" && isLocalHost(url.hostname));
    if (!secure || url.origin !== item.replace(/\/$/, "") || url.username || url.password) {
      throw new Error(
        `VITE_WEBDAV_ORIGINS: "${item}" must be an HTTPS origin such as https://cloud.example.org`,
      );
    }
    return url.origin;
  });
}

/** True when the policy built from `origins` allows calls to `url`. */
export function webdavAllowed(url: URL, origins: readonly string[]): boolean {
  if (origins.length === 1 && origins[0] === ANY_HTTPS) return url.protocol === "https:";
  return origins.includes(url.origin);
}

export function contentSecurityPolicy(options: CspOptions = {}): string {
  const connect = [
    "'self'",
    ...(options.googleDrive ? GOOGLE_DRIVE_ORIGINS : []),
    ...(options.dropbox ? DROPBOX_ORIGINS : []),
    ...(options.webdavOrigins ?? []),
  ];
  return [
    "default-src 'self'",
    // The scanner engine is WebAssembly; no inline or eval'd JavaScript.
    "script-src 'self' 'wasm-unsafe-eval'",
    // Svelte sets dynamic styles through the CSSOM, which style-src does not restrict.
    "style-src 'self'",
    // Page images and thumbnails are object URLs.
    "img-src 'self' blob:",
    "media-src 'self' blob:",
    // Same origin, and only the sync services that this build enables (section 13.4).
    `connect-src ${connect.join(" ")}`,
    "worker-src 'self'",
    "manifest-src 'self'",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'self'",
  ].join("; ");
}
