---
id: DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker
kind: decision
title: 'Threaded WASM build, cross-origin isolated by the service worker'
status: accepted
date: 2026-12-18
governs:
  - apps/web/src/sw.ts
  - apps/web/public/isolate.js
  - apps/web/src/lib/isolation.ts
  - apps/web/src/workers/capabilities.ts
  - apps/web/src/workers/scanner.worker.ts
  - apps/web/scripts/bench-browser.ts
  - mise.toml
targets:
  symbols:
    - 'apps/web/src/sw.ts#fn:isolation'
    - 'apps/web/src/lib/isolation.ts#fn:withIsolationHeaders'
    - 'apps/web/src/workers/capabilities.ts#fn:threadCount'
    - 'apps/web/src/workers/scanner.worker.ts#fn:loadThreaded'
    - 'apps/web/public/isolate.js#fn:reload'
---

# Threaded WASM build, cross-origin isolated by the service worker

## Context

[[20261218-baseline-and-simd128-wasm-builds-with-run-time-detection|DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection]] deferred the threaded WASM build for three reasons: it needs nightly Rust, it cannot
share the JS glue of the other builds, and `SharedArrayBuffer` needs COOP and COEP headers, which
GitHub Pages cannot send. The owner asked for the threaded build. The owner chose the approach
for the headers: a service worker adds them and the page reloads once, like
`coi-serviceworker`, but in the app's own service worker, because two service workers on one
scope conflict.

## Decision

This record replaces the deferral of the threaded build in [[20261218-baseline-and-simd128-wasm-builds-with-run-time-detection|DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection]].

- A third scanner build, `packages/scanner-wasm-threads-pkg`, has its own glue. It is built with
  a pinned nightly Rust that only its tasks use (`+atomics,+bulk-memory,+simd128`,
  `-Z build-std=panic_abort,std`, shared imported memory with a 1 GiB maximum). It turns on the
  `parallel` feature of `scanner-engine`, and `wasm-bindgen-rayon` runs the rayon pool on Web
  Workers.
- The service worker moves from the Workbox `generateSW` output to `injectManifest`
  (`src/sw.ts`), so that it can add `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp` to every response that it serves. It keeps the
  precache, the navigation fallback, the OCR module cache, `autoUpdate` and the share target.
- `public/isolate.js` reloads the page once per tab session when the service worker takes
  control, or when an active worker did not serve the page; a `sessionStorage` flag stops loops.
- The scanner worker loads the threaded build only when the page is cross-origin isolated,
  SIMD128 validates and the pool has at least 2 threads (`hardwareConcurrency - 1`, at most 4).
  Else, or when the threaded build fails to start, it loads the SIMD build, else the baseline.

## Consequences

- In Chromium, Firefox and WebKit (Playwright, desktop), the 12 MP page step (rectification and
  auto enhancement) takes about 360 ms with 4 threads, where the SIMD build takes about 640 ms
  (spec section 11.2). All builds make the same page bytes.
- The first visit loads the page twice. A hard reload later in the same tab session stays on
  the SIMD build until the next normal load.
- Three scanner modules are built, precached and size-checked in CI (each under 1 MB gzip).
  The service worker precaches all three, so offline use does not depend on the build.
- The threaded build needs nightly Rust and `rust-src`; a nightly update can break it. The
  stable workspace and the other builds do not depend on it.
- The shared memory has a fixed 1 GiB maximum. Phones and the largest images (64 MP) are not
  tested with the threaded build yet.
- Playwright cannot add a route after the pool workers start, because they sleep in
  `Atomics.wait`; the features add their routes when the browser context starts.
- `require-corp` blocks cross-origin subresources without CORS or CORP. The app has none; a
  future cross-origin image or script would need CORS or a CORP header.

## Alternatives considered

- `coi-serviceworker` as a second service worker: rejected by the owner, because two service
  workers on one scope conflict.
- COEP `credentialless`: not used, because Safari does not support it.
- A host that can send headers ([[20261218-local-first-operation-without-a-backend-hosted-on-github-pages|DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages]]): not done; it would remove the one-time reload.
- No reload, threads from the second visit on: replaced by the one-time reload that the owner
  asked for.

## Sources

Technical specification sections 2.3, 11.2, 12.2 and 15.1; `mise.toml` tasks `build-wasm-threads`,
`test-wasm-threads` and `clippy-wasm-threads`; `apps/web/src/sw.ts`; `apps/web/public/isolate.js`;
`apps/web/src/workers/capabilities.ts`; `apps/web/scripts/bench-browser.ts`.
