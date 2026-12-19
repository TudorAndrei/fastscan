# Real photos

Real photos with their expected output, for the evaluation in specification sections 16.2 and
16.3 and
[DEC-20261219-real-photo-evaluation-with-public-datasets](../../docs/decisions/20261219-real-photo-evaluation-with-public-datasets.md).
`fixtures.json` lists each sample: the photo, and the expected output that its dataset gives.

| Directory   | Photos | Expected output                                    | Source                      | Licence   |
| ----------- | -----: | -------------------------------------------------- | --------------------------- | --------- |
| `smartdoc/` |     30 | Page corners; flat reference page (`reference/`)   | SmartDoc 2015, challenge 1  | CC BY 4.0 |
| `cord/`     |     10 | Text of the receipt, one printed row per line      | CORD v2, test split         | CC BY 4.0 |

`RESULTS.md` holds the measured results, written by `mise run eval`. The regression tests in
`crates/scanner-eval/tests/real_photos.rs` use limits set from these results.

## SmartDoc 2015, challenge 1

Frames of hand-held video (Google Nexus 7, 1920 × 1080) of printed A4 pages on five backgrounds.

- Photos: the middle frame of the clip of the first document of each of the six types
  (datasheet, letter, magazine, paper, patent, tax) on each of the five backgrounds,
  `background0N/<model>/frame_NNNN.jpeg`, unchanged. Backgrounds 1 to 4 are plain desks:
  1 wood, 2 and 4 pale gray with low contrast to the paper (4 with the page rotated), 3 mauve.
  Background 5 has clutter (cables, pens, a mouse, a cup) that covers parts of the page.
- Corners: from `metadata.csv.gz`, in page order (top-left, top-right, bottom-right,
  bottom-left of the page).
- Reference: `05-corrected-nexus-scaled33/<model>.png` (a still photo of the same printed page,
  corrected by hand), converted to 8-bit gray.

Source: <https://github.com/jchazalon/smartdoc15-ch1-dataset>, release v2.0.0.

Attribution: Jean-Christophe Burie, Joseph Chazalon, Mickaël Coustaty, Sébastien Eskenazi,
Muhammad Muzzamil Luqman, Maroua Mehri, Nibal Nayef, Jean-Marc Ogier, Sophea Prum and Marçal
Rusiñol, "ICDAR2015 Competition on Smartphone Document Capture and OCR (SmartDoc)", 13th
International Conference on Document Analysis and Recognition (ICDAR), 2015. Licensed under
CC BY 4.0, <https://creativecommons.org/licenses/by/4.0/>. The dataset licence says that the
original document images remain the property of their authors.

## CORD v2

Photos of Indonesian shop and restaurant receipts. The publisher blurred personal data before
the release; the ground truth does not include the blurred text.

- Photos: test images 0, 8, 16, 24, 33, 40, 48, 56, 64 and 72 (every eighth, with 33 in place
  of 32), scaled to at most 1600 pixels on the longer side and saved as JPEG at quality 90
  (`test-NNN.jpg`).
- Text: the words of `valid_line` in the ground truth, grouped by `row_id` into rows, rows top
  to bottom, words left to right (`test-NNN.txt`).

Source: <https://huggingface.co/datasets/naver-clova-ix/cord-v2>, revision
`7f0115a4b758a71d6473b8d085751692da2fef98`, file `data/test-00000-of-00001-*.parquet`.

Attribution: Seunghyun Park, Seung Shin, Bado Lee, Junyeop Lee, Jaeheung Surh, Minjoon Seo and
Hwalsuk Lee, "CORD: A Consolidated Receipt Dataset for Post-OCR Parsing", Document Intelligence
Workshop at NeurIPS 2019. Licensed under CC BY 4.0,
<https://creativecommons.org/licenses/by/4.0/>. Changes: images scaled and re-encoded; text
extracted from the JSON ground truth.

## Full datasets

`datasets.json` lists the full archives with their URL, byte size and SHA-256 digest, like the
OCR model manifest. They are not in git:

```sh
cargo run --release -p scanner-eval -- fetch smartdoc   # 1.4 GB, CC BY 4.0
cargo run --release -p scanner-eval -- fetch uvdoc      # 775 MB, licence not stated
mise run eval-full smartdoc                             # or uvdoc
```

`fetch` downloads to `fixtures/datasets/<name>/` (ignored by git), checks the size and the
digest, unpacks the archives with `tar`, `gzip` or `unzip`, and writes `fixtures.json` there.
SmartDoc gives every tenth frame as a sample (`--stride`) and every clip for the automatic
capture measure. The UVDoc benchmark has no licence statement, so no file of it is in git.
