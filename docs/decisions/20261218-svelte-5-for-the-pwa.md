---
id: DEC-20261218-svelte-5-for-the-pwa
kind: decision
title: Svelte 5 for the PWA
status: accepted
date: 2026-12-18
governs:
  - 'apps/web/src/**/*.svelte'
  - apps/web/vite.config.ts
  - apps/web/package.json
---

# Svelte 5 for the PWA

## Context

The web app needs a UI framework for an offline PWA with camera, editor, library and settings
screens.

## Decision

The PWA uses Svelte 5 (runes), TypeScript and Vite, with plain CSS and design tokens,
vite-plugin-pwa and Comlink for the workers. The first service worker was the Workbox
`generateSW` output.

## Consequences

- The Workbox service worker that `generateSW` makes has no hook to change response headers.
  This was one reason why [[20261218-baseline-and-simd128-wasm-builds-with-run-time-detection|DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection]] deferred the threaded WASM build. [[20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker|DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker]] later moved the
  service worker to `injectManifest` (`src/sw.ts`) to add these headers.

## Alternatives considered

- The repository does not record which other frameworks were evaluated or why Svelte 5 was
  chosen.

## Sources

Technical specification sections 3 and 4.2.
