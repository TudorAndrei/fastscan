---
id: DEC-20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges
kind: decision
title: Curved book pages corrected with a cylinder model from the page edges
status: accepted
date: 2026-12-18
governs:
  - crates/scanner-geometry/src/dewarp/mod.rs
  - crates/scanner-geometry/src/dewarp/edges.rs
  - crates/scanner-geometry/src/dewarp/surface.rs
targets:
  symbols:
    - 'crates/scanner-geometry/src/dewarp/mod.rs#type:Dewarp'
    - 'crates/scanner-geometry/src/dewarp/mod.rs#fn:rectify_page'
    - 'crates/scanner-geometry/src/dewarp/edges.rs#fn:fit_curve'
    - 'crates/scanner-geometry/src/dewarp/surface.rs#type:Column'
---

# Curved book pages corrected with a cylinder model from the page edges

## Context

A page photographed in an open book rises out of the spine. Its text lines curve in the photo,
and text near the spine is squeezed. The four-corner homography cannot correct this.

## Decision

[[20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines|DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines]] extends this record: it corrects pages without visible edges from their text lines.

Model the page as a generalized cylinder whose rulings stay straight (after Cao, Ding and Liu,
ICDAR 2003), with the curved top and bottom page edges as input:

- The corner homography gives a plane frame. The top and bottom edges are found at 64 positions,
  and each edge offset is fitted with `s (1 - s) (a + b s + c s^2)`, which is zero at the
  corners, by least squares that drop outliers (a 3 × 3 linear system per edge).
- Output columns are rulings. They are spaced by arc length, which removes the squeeze near the
  spine.
- With straight edges the mapping is the plain homography (tested).
- `ScanOptions.dewarp` is `off` (default), `auto` (only when the edges bend by at least 0.6 % of
  the page height) or `on`.

## Consequences

- On synthetic 640 × 480 photos, line bend goes from 3.94 px to 0.36 px and from 5.60 px to
  0.41 px; column position error from 5.1 % to 0.6 % and from 4.0 % to 0.4 % of the page width.
- Cost (spec section 6.6, native): 38.6 ms without and 44.5 ms with correction for a 12 MP photo
  (4.6 MP page).
- The top and bottom page edges must be visible against a darker background. Pages that fill the
  frame are corrected from their text lines instead ([[20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines|DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines]]). A two-page spread must be cropped
  to one page.
- The method is evaluated on synthetic photos only.

## Alternatives considered

- Text-line optimization (for example the cubic-sheet "page dewarp" method): it also works
  without visible page edges, but optimizes hundreds of parameters per page. Not used. [[20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines|DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines]]
  adds a linear text-line fit for pages without visible edges.

## Sources

Technical specification section 6.6; `crates/scanner-geometry`; `crates/scanner-testkit`; commits
`1ac973b`, `2569c48`, `f15d747`, `9596421`.
