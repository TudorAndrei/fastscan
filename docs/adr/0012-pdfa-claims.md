# 0012. Claim PDF/A only after an independent validator accepts the file

- Status: Accepted
- Sources: spec sections 9.1 and 9.2; `crates/scanner-pdf/src/lib.rs`; commit `6d00aa2`

## Context

`scanner-pdf` can write PDF/A-2b output: XMP metadata and an sRGB output intent, and no
encryption (a password with PDF/A gives `InvalidOptions`). The web app has an archival PDF/A
export setting, and the CLI has `--pdfa`. The repository tests parse the output with lopdf, but
lopdf does not check PDF/A conformance.

## Decision

Do not claim PDF/A compliance until an independent validator, such as veraPDF, accepts the files.
Until then, the spec lists "PDF/A archival format" as Planned, although the output option exists.

## Consequences

- Users can export files that aim at PDF/A-2b. The product must not state that they conform.
- A validator run must be added (for example in tests or CI) before the status can change. No
  such run is in the repository now.

## Alternatives considered

- Claim conformance from the repository's own tests: rejected, because those tests use a general
  PDF parser, not a conformance validator.
