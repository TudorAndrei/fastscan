---
id: DEC-20261218-claim-pdf-a-only-after-an-independent-validator-accepts-the-file
kind: decision
title: Claim PDF/A only after an independent validator accepts the file
status: accepted
date: 2026-12-18
governs:
  - crates/scanner-pdf/src/archive.rs
  - crates/scanner-pdf/examples/pdfa_samples.rs
  - mise.toml
  - hk.pkl
targets:
  symbols:
    - 'crates/scanner-pdf/src/lib.rs#type:PdfConformance'
    - 'crates/scanner-pdf/src/archive.rs#fn:xmp'
---

# Claim PDF/A only after an independent validator accepts the file

## Context

`scanner-pdf` can write PDF/A-2b output: XMP metadata and an sRGB output intent, and no
encryption (a password with PDF/A gives `InvalidOptions`). The web app has an archival PDF/A
export setting, and the CLI has `--pdfa`. The repository tests parse the output with lopdf, but
lopdf does not check PDF/A conformance.

## Decision

Do not claim PDF/A compliance until an independent validator, such as veraPDF, accepts the files.
Until then, the spec lists "PDF/A archival format" as Planned, although the output option exists.

Update: veraPDF 1.30.4 accepts the samples as PDF/A-2b. `mise run validate-pdfa` and the pre-push
hook (hk step `pdfa`) run this check, so the spec now lists the format as Done.

## Consequences

- Users can export files that aim at PDF/A-2b. The product must not state that they conform
  unless the validator accepts them.
- A validator run must pass before the status can change. `mise run validate-pdfa` runs veraPDF
  in Docker on the samples from `crates/scanner-pdf/examples/pdfa_samples.rs`.
- A change to the PDF writer that breaks conformance fails the pre-push hook.

## Alternatives considered

- Claim conformance from the repository's own tests: rejected, because those tests use a general
  PDF parser, not a conformance validator.

## Sources

Technical specification sections 9.1 and 9.2; `crates/scanner-pdf/src/lib.rs`; commit `6d00aa2`.
