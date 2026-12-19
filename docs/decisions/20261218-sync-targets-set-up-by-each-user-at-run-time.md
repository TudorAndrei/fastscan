---
id: DEC-20261218-sync-targets-set-up-by-each-user-at-run-time
kind: decision
title: Sync targets set up by each user at run time
status: accepted
date: 2026-12-18
governs:
  - 'apps/web/src/sync/**/*.ts'
  - apps/web/src/components/SyncSettings.svelte
  - apps/web/src/lib/csp.ts
  - apps/web/vite.config.ts
  - apps/web/playwright.config.ts
policy:
  patterns:
    - id: no-local-storage-in-sync
      language: typescript
      rule: |
        kind: identifier
        regex: '^localStorage$'
      message: 'Sync client IDs and connections are stored in the fastscan-sync IndexedDB database, not in localStorage.'
targets:
  symbols:
    - 'apps/web/src/sync/config.ts#fn:validateClientId'
    - 'apps/web/src/sync/config.ts#fn:validateWebDavUrl'
    - 'apps/web/src/sync/config.ts#fn:saveOAuthClient'
    - 'apps/web/src/sync/connection.ts#fn:clientChangeEnds'
    - 'apps/web/src/lib/csp.ts#fn:parseTestOrigins'
---

# Sync targets set up by each user at run time

## Context

[[20261218-provider-agnostic-synchronization-over-the-backup-layout|DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout]] made the sync providers build settings: `VITE_GOOGLE_CLIENT_ID`,
`VITE_DROPBOX_CLIENT_ID` and `VITE_WEBDAV_ORIGINS`. The CSP `connect-src` listed only the hosts
of the providers that the build enabled. For this, the person who deploys the app must register
a Google and a Dropbox OAuth app and set repository variables.

The project owner wants each user to set up their own sync target; the deployment does not
register OAuth apps. A `<meta>` CSP cannot change at run time, and GitHub Pages cannot send
response headers.

## Decision

This record replaces the build-settings part of [[20261218-provider-agnostic-synchronization-over-the-backup-layout|DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout]].

- The app has no provider build settings. Settings → Sync always offers WebDAV, Google Drive and
  Dropbox.
- WebDAV: the user enters any HTTPS folder URL, a user name and an app password.
- Google Drive and Dropbox: the user enters the client ID or app key of their own app. Settings
  shows the exact redirect URI to register and short setup steps. The flow stays the same: PKCE
  (S256), no client secret, scope `drive.file`, Dropbox App folder.
- The client IDs are stored in the `fastscan-sync` IndexedDB database, not in `localStorage`, as
  [[match:DEC-20261218-sync-targets-set-up-by-each-user-at-run-time/no-local-storage-in-sync]] requires. The connection record keeps the client
  ID that its tokens belong to. Changing or forgetting the client ID of the connected provider
  disconnects first.
- The app checks the input: the client ID format, an `https://` folder URL with no credentials,
  query or fragment.
- The CSP `connect-src` is `'self' https:`.
- A test-only build variable, `VITE_SYNC_TEST_ORIGINS`, adds plain-HTTP local origins for the
  fake WebDAV server. It accepts only `localhost`, `127.0.0.1` and `[::1]`; only
  `playwright.config.ts` sets it.

## Consequences

- Deploying the app needs no OAuth registration and no repository variables.
- Each user who wants Google Drive or Dropbox must register their own app. This is more work
  for the user than a shared app.
- Security trade-off: `connect-src https:` does not stop an injected script from sending data to
  any HTTPS host. Before, the policy allowed only the hosts of the enabled providers. The policy
  still blocks inline, `eval` and foreign scripts, so an injected script remains the risk to
  prevent. Plain HTTP and other schemes stay blocked.
- OAuth connections stored by earlier versions have no client ID, so the app does not load them;
  the user connects again.

## Alternatives considered

- Keep the build settings ([[20261218-provider-agnostic-synchronization-over-the-backup-layout|DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout]]): the project owner does not want to register OAuth apps or
  set deploy variables.
- Ask for the exact WebDAV origin and keep a host list: not possible, because a `<meta>` policy
  cannot change at run time.

## Sources

Technical specification sections 13.4, 15 and 15.1; `apps/web/src/sync/config.ts`,
`apps/web/src/sync/connection.ts`, `apps/web/src/components/SyncSettings.svelte`,
`apps/web/src/lib/csp.ts`, `apps/web/vite.config.ts`, `apps/web/playwright.config.ts`.
