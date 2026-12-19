---
id: DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines
kind: decision
title: Curved pages without visible edges corrected from their text lines
status: accepted
date: 2026-12-19
governs:
  - crates/scanner-geometry/src/dewarp/lines.rs
  - crates/scanner-geometry/src/dewarp/edges.rs
  - crates/scanner-features/features/scanning/curved_pages.feature
  - crates/scanner-testkit/src/curved.rs
targets:
  symbols:
    - 'crates/scanner-geometry/src/dewarp/lines.rs#fn:text_line_edges'
    - 'crates/scanner-geometry/src/dewarp/lines.rs#fn:fit_edges'
    - 'crates/scanner-geometry/src/dewarp/edges.rs#fn:background_beyond'
    - 'crates/scanner-testkit/src/curved.rs#fn:filled_frame_scenes'
---

# Curved pages without visible edges corrected from their text lines

## Context

[[20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges|DEC-20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges]] fits the cylinder model to the top and bottom page edges. A close photo of a book page
shows no page edge, so that page was not corrected. Also, in such a photo the edge search took
the step from a text line to the paper below it for a page edge.

## Decision

- An edge candidate is kept only if the profile beyond it stays below halfway between the
  background and the paper. A text line has paper beyond it.
- When the top or bottom edge is not found, the text lines give both edge curves. In the
  cylinder model, a paper line at height fraction `v` lies at `(1 - v) T(s) + v B(s) + c` in the
  plane frame, so all text lines are mixes of the same two curves `T` and `B`.
- The plane frame is sampled at 640 pixels on its longer side and binarized against the local
  mean. Ink bands in 48 vertical strips give one point per text line and strip; the points are
  linked into lines along their slope.
- One linear least-squares fit gives `T` and `B`: per edge, the pinned bend of [[20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges|DEC-20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges]] and a
  tilt, because these edges are page lines outside the photo, not lines through its corners. The
  offset `c` of each line is eliminated, so the system is 8 × 8. Three passes drop points beyond
  three median residuals. At least six lines that cover 30% of the page height are necessary.
- The remap, the arc-length spacing and the `auto` threshold (0.6% of the page height, on the
  bend only) are the same as for found edges.

## Consequences

- On a synthetic 480 × 640 photo of a page that fills the frame, rule bend goes from 14.65 px to
  0.45 px, and the column position error from 2.03% to 0.27% of the page width. The same page
  lying flat measures 0.03% curvature, so `auto` leaves it unchanged.
- Cost, native, one thread, 3000 × 4000 photo: 111 ms without and 137 ms with correction; the
  corrected page is also 7% wider. The text-line analysis itself takes about 5 ms, at any photo
  size, because its working image has a fixed size.
- The photo sides must be about parallel to the spine, because the model takes them as rulings.
- Pages with fewer than six text lines, or with lines in a narrow band only, are not corrected.
- The method is evaluated on synthetic photos only.

## Alternatives considered

- Cubic-sheet optimization ("page dewarp", Zucker 2016): it also estimates the camera pose, but
  it optimizes hundreds of parameters with a nonlinear solver that needs a starting point. Not
  used, because the linear fit gives straight lines in about 5 ms.
- Per-line slopes instead of an edge tilt: straight lines, but lines at the top and the bottom of
  the photo stay at different angles. Not used.

## Sources

Technical specification section 6.6; `crates/scanner-geometry/src/dewarp/lines.rs`;
`scanning/curved_pages.feature`; `scanner_testkit::curved::filled_frame_scenes`; GitHub issue #6.
