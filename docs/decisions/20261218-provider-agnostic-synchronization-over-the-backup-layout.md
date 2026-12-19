---
id: DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout
kind: decision
title: Provider-agnostic synchronization over the backup layout
status: accepted
date: 2026-12-18
governs:
  - 'apps/web/src/sync/**/*.ts'
  - apps/web/src/storage/replica.ts
targets:
  symbols:
    - 'apps/web/src/sync/engine.ts#fn:synchronize'
    - 'apps/web/src/sync/engine.ts#fn:addConflict'
    - 'apps/web/src/sync/layout.ts#fn:canonicalJson'
    - 'apps/web/src/sync/layout.ts#fn:tombstonePath'
    - 'apps/web/src/sync/oauth.ts#fn:codeChallenge'
    - 'apps/web/src/storage/replica.ts#fn:createReplica'
---

# Provider-agnostic synchronization over the backup layout

## Context

Users want their documents on more than one device. fastscan has no backend ([[20261218-local-first-operation-without-a-backend-hosted-on-github-pages|DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages]]), and the
CSP allows only listed hosts. Remote storage is not trusted, and two devices can change the same
document while offline.

## Decision

[[20261218-sync-targets-set-up-by-each-user-at-run-time|DEC-20261218-sync-targets-set-up-by-each-user-at-run-time]] replaces the build-settings part of this record. The rest stays as decided here.

- Synchronization is optional and off until the user connects a provider. The browser calls the
  provider directly.
- One engine works with two interfaces: `RemoteStore` (list, get, put and delete, with etag
  conditions) and `LocalReplica`. Each provider is one adapter: WebDAV (for example Nextcloud),
  Google Drive (scope `drive.file`) and Dropbox (App folder).
- The remote layout is the backup layout (spec section 13.3) with one manifest per document. JSON
  files have sorted keys, so equal documents give equal bytes and digests. The manifest is
  written last with `ifMatch`; it is the commit point.
- Google Drive and Dropbox sign-in uses the OAuth 2.0 authorization code flow with PKCE (S256) and
  no client secret.
- Client ids and WebDAV origins are build settings. The CSP `connect-src` gets only the hosts of
  the providers that the build enables. A build without settings keeps `connect-src 'self'`.
- When both sides changed a document, the local version is kept as a "conflict copy" with new
  ids, and the document gets the remote version. Nothing is silently overwritten.
- A deletion writes a tombstone (`tombstones/{document-id}.json`). A deletion never wins over a
  change. Tombstones are deleted after 90 days.
- Every download goes through the backup import checks (limits, structure, digests, records)
  before anything is stored. A replaced local document goes through the operation journal
  ([[20261218-recoverable-operation-journal-for-file-changes|DEC-20261218-recoverable-operation-journal-for-file-changes]]).

## Consequences

- A synced folder is also a restore source; each document directory is a valid one-document
  backup.
- Adding a provider means one adapter and its CSP hosts.
- Google Drive has no conditional writes. The adapter reads the version just before a write; two
  writes in that short time can still overwrite each other. The manifest digests make it visible
  and the next run repairs it.
- WebDAV origins must be known at build time, because a `<meta>` CSP cannot change at run time.
  `VITE_WEBDAV_ORIGINS=https:` is a documented relaxation that allows any HTTPS host.
- Credentials are stored on the device, not encrypted (spec section 15). The data at the provider
  is not end-to-end encrypted.
- The tests use an in-memory remote, mocked HTTP and a fake WebDAV server. Tests with real
  accounts are manual.

## Alternatives considered

- A fastscan sync server: not compatible with [[20261218-local-first-operation-without-a-backend-hosted-on-github-pages|DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages]].
- One adapter-specific sync algorithm per provider: not used; the engine is shared.
- Last-writer-wins: rejected; conflicts make copies so that no data is lost.

## Sources

Technical specification sections 13.3, 13.4, 15 and 15.1; `apps/web/src/sync/`,
`apps/web/src/storage/replica.ts`, `apps/web/src/lib/csp.ts`; commits `0ea491b`, `2285b31`,
`64ab17b`, `8d91dd8`, `4a74743`.
