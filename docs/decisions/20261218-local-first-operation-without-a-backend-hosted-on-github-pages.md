---
id: DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages
kind: decision
title: 'Local-first operation without a backend, hosted on GitHub Pages'
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-core/src/**/*.rs'
  - 'crates/scanner-vision/src/**/*.rs'
  - 'crates/scanner-geometry/src/**/*.rs'
  - 'crates/scanner-quality/src/**/*.rs'
  - 'crates/scanner-enhance/src/**/*.rs'
  - 'crates/scanner-codecs/src/**/*.rs'
  - 'crates/scanner-ocr/src/**/*.rs'
  - 'crates/scanner-ocr-paddle/src/**/*.rs'
  - 'crates/scanner-pdf/src/**/*.rs'
  - 'crates/scanner-extract/src/**/*.rs'
  - 'crates/scanner-engine/src/**/*.rs'
  - 'apps/web/src/**/*.ts'
  - .github/workflows/pages.yml
policy:
  patterns:
    - id: no-network-in-engine
      language: rust
      rule: |
        any:
          - kind: scoped_identifier
            regex: '^std::net(::|$)'
          - kind: identifier
            regex: '^(reqwest|ureq|hyper|tokio)$'
      message: The engine runs on the device and opens no network connection.
    - id: no-background-channels-in-app
      language: typescript
      rule: |
        any:
          - pattern: navigator.sendBeacon($$$ARGS)
          - pattern: new WebSocket($$$ARGS)
          - pattern: new EventSource($$$ARGS)
      message: 'fastscan has no backend; document data leaves the device only through an export, a share or a sync that the user starts.'
targets:
  symbols:
    - 'apps/web/src/lib/csp.ts#fn:contentSecurityPolicy'
    - 'apps/web/src/sync/oauth.ts#fn:codeChallenge'
---

# Local-first operation without a backend, hosted on GitHub Pages

## Context

Scanned documents are private. The product must work offline, and document data must not leave
the device unless the user starts an export, a share or a synchronization.

## Decision

- fastscan has no backend. The app is a static PWA; all processing and storage are on the device.
- The first host is GitHub Pages. Pushes to `main` deploy the app.
- Optional synchronization ([[20261218-provider-agnostic-synchronization-over-the-backup-layout|DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout]]) is done by the browser directly with a storage provider that
  the user connects.
- The engine crates open no network connection, as
  [[match:DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages/no-network-in-engine]] requires. The app sends no beacons and keeps no
  WebSocket or server-sent event connection, as
  [[match:DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages/no-background-channels-in-app]] requires.

## Consequences

- There is no server to secure or to operate, and no server cost.
- GitHub Pages cannot send response headers. The Content Security Policy is a `<meta>` tag, so
  `frame-ancestors` and CSP violation reports are not available, and COOP/COEP headers (needed for
  shared-memory WASM threads) cannot be sent; the service worker adds them instead ([[20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker|DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker]]).
- Browser storage can be evicted. The app offers complete backups (spec section 13.3) and can
  request persistent storage.
- OAuth sign-in for sync must use public clients with PKCE, because the app cannot keep a client
  secret.

## Alternatives considered

- A host that can set headers: the spec says to move to one to get COOP/COEP and
  `frame-ancestors`. Not done yet.
- A server-side processing service: not compatible with the privacy requirement; not recorded as
  evaluated.

## Sources

Technical specification sections 3, 13.4, 15 and 15.1; `.github/workflows/pages.yml`.
