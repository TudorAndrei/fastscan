# 0002. Pure Rust computer vision dependencies

- Status: Accepted
- Spec list: ADR-003
- Sources: spec section 4.1

## Context

The engine needs image codecs, computer vision primitives and linear algebra, both for
`wasm32-unknown-unknown` and for native targets.

## Decision

Use pure Rust crates: `image`, `imageproc` and `nalgebra`. OpenCV is not a dependency. Add
dependencies one at a time, and do not add two image processing libraries that do the same work.
`scanner-vision` has its own area downscaling, so `fast_image_resize` and `photon` are not used.

## Consequences

- The build needs no C or C++ toolchain, and the WASM binary stays smaller.
- Algorithms that OpenCV provides (for example CLAHE and corner refinement) are written in the
  engine crates and must be tested there.

## Alternatives considered

- OpenCV: rejected because it adds a C++ toolchain and makes the binary larger (spec section 4.1).
