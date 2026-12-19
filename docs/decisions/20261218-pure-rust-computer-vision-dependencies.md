---
id: DEC-20261218-pure-rust-computer-vision-dependencies
kind: decision
title: Pure Rust computer vision dependencies
status: accepted
date: 2026-12-18
governs:
  - 'crates/*/src/**/*.rs'
  - Cargo.toml
policy:
  patterns:
    - id: no-opencv-or-second-image-library
      language: rust
      rule: |
        kind: identifier
        regex: '^(opencv|fast_image_resize|photon_rs)$'
      message: 'Use the pure Rust image, imageproc and nalgebra crates and the scanner-vision downscaler; OpenCV and a second image library are excluded.'
targets:
  symbols:
    - 'crates/scanner-vision/src/downscale.rs#fn:downscale_gray'
    - 'crates/scanner-enhance/src/clahe.rs#fn:clahe'
    - 'crates/scanner-vision/src/detect.rs#fn:refine'
---

# Pure Rust computer vision dependencies

## Context

The engine needs image codecs, computer vision primitives and linear algebra, both for
`wasm32-unknown-unknown` and for native targets.

## Decision

Use pure Rust crates: `image`, `imageproc` and `nalgebra`. OpenCV is not a dependency. Add
dependencies one at a time, and do not add two image processing libraries that do the same work.
`scanner-vision` has its own area downscaling, so `fast_image_resize` and `photon` are not used.
[[match:DEC-20261218-pure-rust-computer-vision-dependencies/no-opencv-or-second-image-library]] blocks the crates that this decision
excludes.

## Consequences

- The build needs no C or C++ toolchain, and the WASM binary stays smaller.
- Algorithms that OpenCV provides (for example CLAHE and corner refinement) are written in the
  engine crates and must be tested there.

## Alternatives considered

- OpenCV: rejected because it adds a C++ toolchain and makes the binary larger (spec section 4.1).

## Sources

Technical specification section 4.1.
