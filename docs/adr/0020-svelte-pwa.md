# 0020. Svelte 5 for the PWA

- Status: Accepted
- Spec list: ADR-015
- Sources: spec sections 3 and 4.2

## Context

The web app needs a UI framework for an offline PWA with camera, editor, library and settings
screens.

## Decision

The PWA uses Svelte 5 (runes), TypeScript and Vite, with plain CSS and design tokens,
vite-plugin-pwa (Workbox `generateSW`) and Comlink for the workers.

## Consequences

- The Workbox service worker that `generateSW` makes has no hook to change response headers.
  This is one reason why the threaded WASM build is deferred (ADR 0013).

## Alternatives considered

- The repository does not record which other frameworks were evaluated or why Svelte 5 was
  chosen.
