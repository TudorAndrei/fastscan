# 0003. Local-first operation without a backend, hosted on GitHub Pages

- Status: Accepted
- Spec list: ADR-011, ADR-016
- Sources: spec sections 3, 13.4, 15 and 15.1; `.github/workflows/pages.yml`

## Context

Scanned documents are private. The product must work offline, and document data must not leave
the device unless the user starts an export, a share or a synchronization.

## Decision

- fastscan has no backend. The app is a static PWA; all processing and storage are on the device.
- The first host is GitHub Pages. Pushes to `main` deploy the app.
- Optional synchronization (ADR 0016) is done by the browser directly with a storage provider that
  the user connects.

## Consequences

- There is no server to secure or to operate, and no server cost.
- GitHub Pages cannot send response headers. The Content Security Policy is a `<meta>` tag, so
  `frame-ancestors` and CSP violation reports are not available, and COOP/COEP headers (needed for
  shared-memory WASM threads) cannot be sent; the service worker adds them instead (ADR 0023).
- Browser storage can be evicted. The app offers complete backups (spec section 13.3) and can
  request persistent storage.
- OAuth sign-in for sync must use public clients with PKCE, because the app cannot keep a client
  secret.

## Alternatives considered

- A host that can set headers: the spec says to move to one to get COOP/COEP and
  `frame-ancestors`. Not done yet.
- A server-side processing service: not compatible with the privacy requirement; not recorded as
  evaluated.
