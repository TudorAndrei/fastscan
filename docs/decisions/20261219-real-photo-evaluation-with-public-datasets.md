---
id: DEC-20261219-real-photo-evaluation-with-public-datasets
kind: decision
title: Real-photo evaluation with public datasets
status: accepted
date: 2026-12-19
governs:
  - 'crates/scanner-eval/**/*.rs'
  - fixtures/real/datasets.json
  - mise.toml
targets:
  symbols:
    - 'crates/scanner-eval/src/main.rs#type:Counting'
    - 'crates/scanner-eval/src/main.rs#fn:fetch'
    - 'crates/scanner-eval/src/main.rs#fn:run_fixtures'
    - 'crates/scanner-eval/src/datasets.rs#type:DatasetManifest'
---

# Real-photo evaluation with public datasets

## Context

Every test used synthetic photos (`scanner-testkit`). Spec section 16.3 lists the quality
metrics, but nothing measured them on real photos, and the curved page evaluation (section 6.6)
was planned. The owner asked to find out how other projects evaluate, and to keep the expected
output of each photo.

Other projects measure on public datasets with a published script (research document): the
SmartDoc 2015 document-frame IoU for detection, SSIM or MS-SSIM against a flat scan for
dewarping (DocUNet, DIR300, UVDoc), and CER and WER for OCR. Most dewarping datasets have no
licence statement.

## Decision

- Commit a small subset of datasets under CC BY 4.0 in `fixtures/real/`, with attribution:
  30 SmartDoc 2015 challenge 1 frames (corners and a flat reference page) and 10 CORD v2 receipt
  photos (text). 4.4 MB in total.
- Keep the full datasets out of git. `fixtures/real/datasets.json` lists each archive with URL,
  size and SHA-256, like the OCR model manifest ([[20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified|DEC-20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified]]). `fastscan-eval fetch` downloads,
  checks and unpacks SmartDoc (1.4 GB) and the UVDoc benchmark (775 MB, no licence statement,
  so download only) to `fixtures/datasets/`.
- A new crate, `scanner-eval`, with the binary `fastscan-eval`, measures each sample like the
  app: `detect_photo`, then `scan`. It reports frame IoU, document-frame IoU, normalized corner
  error, SSIM against the reference (found and true corners, curved page correction off and
  auto), CER and WER (on the scanned page and on the photo), P50 and P95 latency, peak heap (a
  counting allocator), and the false auto-capture rate over SmartDoc clips. It is a separate
  binary, not a `fastscan` command, so that the counting allocator stays out of the CLI.
- Regression tests on the committed subset run in `mise run test` (about 30 s in the test
  profile) with limits from the baseline. The OCR test needs the models and is ignored by
  default; `mise run eval` runs it.

## Consequences

Baseline, native release build on an Apple M5, 2026-12-19:

| Set                           | Measure                                         | Result                       |
| ----------------------------- | ----------------------------------------------- | ---------------------------- |
| SmartDoc, 2,555 frames        | Mean document-frame IoU; share ≥ 0.9            | 0.310; 16.5 %                |
| SmartDoc, by background 1–5   | Mean document-frame IoU                         | 0.57, 0.17, 0.34, 0.16, 0.19 |
| SmartDoc, 2,555 frames        | SSIM, found corners / true corners              | 0.475 / 0.558                |
| SmartDoc, 150 clips           | Automatic captures in 24,889 frames             | 0                            |
| SmartDoc, 2,555 frames        | Latency P50 / P95; peak heap                    | 25 / 72 ms; 42 MiB           |
| CORD, 10 receipts             | CER / WER, OCR on the photo                     | 0.138 / 0.268                |
| CORD, 10 receipts             | CER / WER, OCR on the scanned page              | 0.418 / 0.513                |
| UVDoc, 50 pages               | SSIM, curved page correction off / auto         | 0.443 / 0.445                |

- Detection on real photos is much worse than on synthetic photos. On plain pale desks
  (backgrounds 2 and 4) the detector takes a larger region, usually the desk, in place of the
  page. Spec section 19.1 keeps the detection risk at High; this measures it.
- The automatic capture never fired. SmartDoc pages fill 5 % to 24 % of the frame (median
  12 %), and the capture needs 30 %. The false auto-capture rate needs clips where the page
  fills more of the frame.
- OCR on the scanned page is worse than OCR on the photo, because a wrong detection crops the
  receipt. Detection, not recognition, limits the OCR result on these photos.
- The curved page correction applied on 29 of 50 UVDoc pages and changed SSIM by +0.004 on
  them. UVDoc has crumpled as well as curved pages; the cylinder model of [[20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges|DEC-20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges]] does not
  model creases.
- The committed subset does not cover business cards, handwriting, several documents in one
  frame or motion blur as a controlled variable (spec section 16.2).
- `fetch` needs `curl`, `tar`, `gzip` and `unzip` on PATH, like `fastscan models download` needs
  `curl`.
- The UVDoc URL does not name a fixed version; the SHA-256 in the manifest catches a change.

## Alternatives considered

- Own photos only: they cover the gaps above, but need releases from the people who took them,
  and give no comparison with published results. Not done yet.
- SmartDoc 2015 challenge 2 for OCR: 38.8 GB, and its licence statements contradict each other.
- DocUNet, DIR300, Inv3DReal, WarpDoc and DocAligner for dewarping: no licence found, so not
  even a download script.
- A `fastscan eval` command in the CLI: rejected, because the peak heap measure needs a global
  counting allocator.
- MS-SSIM and Local Distortion as in DocUNet: LD needs SIFT flow, which no pure-Rust dependency
  gives ([[20261218-pure-rust-computer-vision-dependencies|DEC-20261218-pure-rust-computer-vision-dependencies]]). Single-scale SSIM at the DocUNet comparison size is used.

## Sources

Technical specification sections 6.6, 8.1, 16.2, 16.3 and 19.1; GitHub issue #8;
`docs/research/real-photo-datasets.md`; `fixtures/real/`; `crates/scanner-eval/`; `mise.toml`
tasks `eval` and `eval-full`.
