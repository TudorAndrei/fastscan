---
id: DEC-20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified
kind: decision
title: OCR models downloaded on demand from the same origin and verified
status: accepted
date: 2026-12-18
governs:
  - models/manifest.json
  - apps/web/src/ocr/models.ts
  - crates/scanner-cli/src/models.rs
  - apps/web/features/models.feature
targets:
  symbols:
    - 'apps/web/src/ocr/models.ts#fn:verifyModel'
    - 'apps/web/src/ocr/models.ts#fn:downloadModels'
    - 'apps/web/src/ocr/models.ts#type:ModelIntegrityError'
    - 'crates/scanner-cli/src/models.rs#fn:download'
    - 'crates/scanner-cli/src/models.rs#fn:read_verified'
---

# OCR models downloaded on demand from the same origin and verified

## Context

The OCR models are several megabytes and are needed only when text recognition is on. A damaged
or replaced model file is a security and quality risk. The Content Security Policy allows
`connect-src 'self'` only (spec section 15.1).

## Decision

- The models are not in git and not in the main WASM module. `models/manifest.json` lists each
  file with role, version, URL at a fixed upstream commit, byte size and SHA-256 digest.
- The deploy downloads the files with `fastscan models download`, which checks them against the
  manifest, and publishes them with the app. The app fetches them from its own origin
  (`<base>/models/<file>`), so the CSP needs no new host.
- The app checks the size and the SHA-256 digest (`crypto.subtle.digest`) before it stores a
  file in OPFS, and again before it loads a stored file. A file that does not match is deleted
  and never loaded; the user sees an error with a retry action.
- The CLI downloads to the user cache directory (or `--dir`, or `$FASTSCAN_MODELS_DIR`) and keeps
  a file only when size and digest match.

## Consequences

- Users who do not use OCR download no model.
- A changed upstream file cannot be loaded without a manifest change.
- Changing a model needs `version`, `url`, `size` and `sha256` to change together.
- `features/models.feature` checks in Chromium that a damaged model is rejected and not stored.

## Alternatives considered

- Fetching models from the upstream host at run time: this needs the host in `connect-src`;
  rejected in favour of the same origin.

## Sources

Technical specification section 8.3; `models/manifest.json`, `models/README.md`; commits
`988ad15`, `e1223f5`, `11ed13c`, `0ef2644`.
