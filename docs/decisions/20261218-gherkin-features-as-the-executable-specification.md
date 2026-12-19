---
id: DEC-20261218-gherkin-features-as-the-executable-specification
kind: decision
title: Gherkin features as the executable specification
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-features/features/**/*.feature'
  - 'crates/scanner-features/tests/**/*.rs'
  - 'apps/web/features/**/*.feature'
  - 'apps/web/features/steps/**/*.ts'
---

# Gherkin features as the executable specification

## Context

Users and reviewers must agree on product behavior, and that agreement must be checked by tests.

## Decision

- Engine behavior is written in Gherkin in `crates/scanner-features/features/`, one directory per
  product area, and run with cucumber-rs.
- Browser behavior of the PWA is written in Gherkin in `apps/web/features/` and run with
  playwright-bdd in Chromium against the production build.
- Each requirement has an executable Gherkin specification.

## Consequences

- cargo-nextest cannot run Cucumber targets, so `mise run test` runs them separately.
- The `cucumber` dev-dependency brings in an unmaintained crate (RUSTSEC-2026-0542), which
  `deny.toml` ignores as test-only.

## Alternatives considered

- Plain unit and integration tests only: not recorded as evaluated.

## Sources

Technical specification sections 2 and 16.1; `crates/scanner-features/features/`,
`apps/web/features/`.
