---
id: DEC-20261218-baseline-and-simd128-wasm-builds-with-run-time-detection
kind: decision
title: Baseline and SIMD128 WASM builds with run-time detection
status: accepted
date: 2026-12-18
governs:
  - crates/scanner-core/src/simd.rs
  - apps/web/src/workers/capabilities.ts
  - apps/web/src/workers/scanner.worker.ts
  - apps/web/tests/simd-parity.test.ts
  - mise.toml
targets:
  symbols:
    - 'apps/web/src/workers/capabilities.ts#fn:selectEngineBuild'
    - 'apps/web/src/workers/scanner.worker.ts#fn:loadSingle'
    - 'crates/scanner-core/src/simd.rs#fn:row_arithmetic'
---

# Baseline and SIMD128 WASM builds with run-time detection

## Context

WASM SIMD128 makes the per-pixel kernels faster, but a module that uses it does not load in a
browser without SIMD128. Shared-memory threads could make processing faster again, but need
special toolchain and hosting support.

## Decision

[[20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker|DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker]] replaces the deferral of the threaded build in this record. The baseline and SIMD128
builds stay as decided here.

- `mise run build-wasm` builds two scanner modules from the same source: baseline and SIMD128
  (`-C target-feature=+simd128`, `scanner_wasm_simd_bg.wasm`). The two builds share one JS glue
  file; the task fails if the glue differs.
- The scanner worker validates a very small module that uses a SIMD128 instruction and loads the
  SIMD build if the browser accepts it, else the baseline build. The service worker precaches
  both. Settings shows the build in use.
- `scanner_core::simd` has row kernels with a wasm32 SIMD128 path and a scalar path that give the
  same bits. A Vitest test compares the output of the two builds byte for byte.
- Native builds can use rayon with the `parallel` feature (the CLI turns it on).
- Optimize with SIMD before threads. The threaded WASM build stays planned.

## Consequences

- Every browser gets a module that runs, and supporting browsers get the faster one.
- Two scanner modules are built, precached and size-checked in CI.
- The threaded build is not done, for these reasons (spec section 11.2):
  - Toolchain: it needs `+atomics,+bulk-memory`, shared imported memory and
    `-Z build-std=panic_abort,std`, which only nightly Rust with `rust-src` can build. mise pins
    stable Rust.
  - Glue: a threaded module imports shared memory, so it cannot share the glue of the other
    builds.
  - Hosting: `SharedArrayBuffer` needs COOP and COEP headers, which GitHub Pages cannot send. A
    service worker could add them, but the first visit is not under its control, and the
    generated Workbox service worker has no hook for it.

## Alternatives considered

- Only one SIMD build: rejected, because browsers without SIMD128 could not run the scanner.
- Threads with `wasm-bindgen-rayon`: deferred for the reasons above.

## Sources

Technical specification sections 11.2 and 15.1; `mise.toml` tasks `build-wasm` and
`build-wasm-simd`; `apps/web/src/workers/capabilities.ts`; commits `fd3d377`, `933052f`,
`ddfe353`, `f7dbd57`, `366cce1`.
