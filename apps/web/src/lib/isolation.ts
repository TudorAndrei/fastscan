// Cross-origin isolation headers that the service worker adds (spec 11.2 and 15.1).
// GitHub Pages cannot send response headers. The page needs COOP and COEP to be
// cross-origin isolated, which the threaded scanner build needs for SharedArrayBuffer.

/**
 * `require-corp`, not `credentialless`: Safari does not support `credentialless`.
 * The app loads no cross-origin subresources without CORS, so `require-corp` blocks nothing.
 */
export const ISOLATION_HEADERS: Readonly<Record<string, string>> = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

/**
 * Returns `response` with the isolation headers. Opaque, redirect and error responses
 * are returned unchanged: their headers cannot be read, and they do not make a document
 * or a worker.
 */
export function withIsolationHeaders(response: Response): Response {
  if (response.type === "opaque" || response.type === "opaqueredirect" || response.status === 0) {
    return response;
  }
  if (response.status >= 300 && response.status < 400) return response;
  const headers = new Headers(response.headers);
  for (const [name, value] of Object.entries(ISOLATION_HEADERS)) headers.set(name, value);
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}
