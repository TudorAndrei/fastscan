---
id: DEC-20261223-simd128-and-threaded-scanner-wasm-builds-without-a-baseline-build
kind: decision
title: SIMD128 and threaded scanner WASM builds without a baseline build
status: accepted
date: 2026-12-23
supersedes:
  - DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection
governs:
  - crates/scanner-core/src/simd.rs
  - apps/web/src/workers/capabilities.ts
  - apps/web/src/workers/scanner.worker.ts
  - mise.toml
  - hk.pkl
targets:
  symbols:
    - 'apps/web/src/workers/capabilities.ts#fn:selectEngineBuild'
    - 'apps/web/src/workers/scanner.worker.ts#fn:loadSimd'
    - 'crates/scanner-core/src/simd.rs#fn:row_arithmetic'
---

# SIMD128 and threaded scanner WASM builds without a baseline build

## Context

The app built, precached and checked three scanner modules: baseline, SIMD128 and threaded. The
baseline module was for browsers without SIMD128. Each minimum browser in the support matrix (spec
section 2.3) has SIMD128, and text recognition already needs it. Thus no supported browser used
the baseline module.

## Decision

- `mise run build-wasm` builds two scanner modules: SIMD128
  (`packages/scanner-wasm-pkg/scanner_wasm_bg.wasm`, `-C target-feature=+simd128`) and threaded
  (`packages/scanner-wasm-threads-pkg`). There is no baseline module.
- [[20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker|DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker]] still controls the threaded build. If that build
  cannot run or start, the scanner worker loads the SIMD128 build. There is no further fallback.
- The scanner worker still validates a small module with a SIMD128 instruction. If the browser
  rejects it, the worker reports that the browser does not support WebAssembly SIMD.
- `scanner_core::simd` keeps its scalar path, because native builds use it.
- `mise run test-wasm` and the WASM clippy step use SIMD128, like the module that ships.

## Consequences

- The service worker precaches one module less, about 3 MB (0.9 MB gzip). CI builds one module
  less.
- A browser without SIMD128 cannot scan. It gets a clear error.
- No test compares the scalar path with the SIMD128 path byte for byte. The native tests run the
  scalar path, and the WASM tests run the SIMD128 path.

## Alternatives considered

- Keep the baseline build: rejected, because no supported browser uses it.
- Remove the scalar kernels too: not possible, because native builds have no other path.

## Sources

Technical specification sections 2.3 and 11.2; `mise.toml` task `build-wasm`;
`apps/web/src/workers/capabilities.ts`.
