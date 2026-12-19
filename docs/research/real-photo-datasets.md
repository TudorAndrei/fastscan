# Real-photo datasets and evaluation methods

Research for GitHub issue #8 and
[DEC-20261219-real-photo-evaluation-with-public-datasets](../decisions/20261219-real-photo-evaluation-with-public-datasets.md),
December 2026. The question: how do other document scanner and dewarping projects evaluate on
real photos, and which public datasets give real photos together with the expected output
(corners, a flat page, the text)?

## How others evaluate

| Task                     | Common practice                                                                                                                                                                                                                                                                | Source                                                                   |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| Page detection           | Jaccard index (IoU) of the found and the true quadrilateral, after both are mapped into the page's own frame with the homography of the true corners. The score does not depend on how large the page is in the frame. Mean over all frames.                                    | SmartDoc 2015 challenge 1 (`smartdoc15-ch1-eval`, `smartdoc15-ch1-pywrapper`) |
| Corner localization      | Largest corner distance, normalized by the frame diagonal. SmartDoc scores the region, not the corners, so corner error is an extra measure.                                                                                                                                   | This repository (spec 16.3)                                              |
| Dewarping (geometry)     | MS-SSIM between the flattened page and a flat scan of the same sheet, both in gray and resized to 598,400 pixels; Local Distortion (LD) from SIFT flow between the two; Aligned Distortion (AD) in later work. The MATLAB code of the DocUNet benchmark is the reference. | DocUNet (CVPR 2018), DewarpNet, DocTr, DocGeoNet (DIR300), UVDoc        |
| Dewarping (text)         | Edit distance (ED) and CER of Tesseract output on the flattened page against the text of the flat scan; DIR300 lists the images used for OCR.                                                                                                                                  | DewarpNet, DocTr, DocGeoNet (`OCR_eval_DIR300.py`)                       |
| OCR on phone photos      | CER and WER against a manual transcription after text normalization.                                                                                                                                                                                                           | SmartDoc 2015 challenge 2, CORD, SROIE                                   |
| Automatic capture        | Frames from hand-held video; a capture that fires on a wrong region is a false capture.                                                                                                                                                                                        | SmartDoc 2015 challenge 1 (video frames)                                 |

Each project measures on a fixed, versioned dataset and publishes the evaluation script next to
the numbers. The dewarping papers compare against a flat scan, not against their own earlier
output. Large datasets stay outside the code repository; the code downloads them.

## Datasets

"Commit" means that the licence allows copies in this repository (with attribution).

| Dataset                         | Real photos                                           | Expected output                                    | Size              | Licence                                                                  | Commit |
| ------------------------------- | ----------------------------------------------------- | -------------------------------------------------- | ----------------- | ------------------------------------------------------------------------ | ------ |
| SmartDoc 2015 challenge 1       | 24,889 video frames, 30 A4 pages, 5 backgrounds       | Corners per frame; corrected capture of each page  | 1.4 GB            | CC BY 4.0 (GitHub release v2.0.0)                                        | Yes    |
| SmartDoc 2015 challenge 2       | 12,100 photos of 50 pages                             | Text                                               | 38.8 GB           | Zenodo says CC BY 4.0; the original site says research only, no redistribution | No     |
| SmartDoc 2017                   | Not checked                                           | Not checked                                        | Not checked       | Not checked; the original site asks for registration                     | No     |
| CORD v2                         | 1,000 receipt photos (800 / 100 / 100)                | Words, boxes, fields                               | 2.3 GB (Parquet)  | CC BY 4.0 (Hugging Face)                                                 | Yes    |
| MIDV-500 / MIDV-2019            | Video clips of 50 identity documents (500 + 200 clips) | Corners, field text                               | Not checked       | Source images from Wikimedia Commons with their own licences; no dataset licence found | No     |
| MIDV-2020                       | 1,000 artificial identity documents                   | Not checked                                        | Not checked       | Not checked; identity documents are out of the product scope              | No     |
| DocUNet benchmark               | 130 photos of curved and folded pages                 | Flat scans                                         | Not checked       | No licence found                                                         | No     |
| DIR300                          | 300 photos                                            | Flat scans; OCR image list                         | Not checked       | No licence found; commercial use needs the authors' consent              | No     |
| UVDoc benchmark                 | 50 composite images of curved and crumpled pages      | Flat pages, 3D grid, masks (MATLAB files)          | 775 MB            | Code MIT; no licence statement for the data                              | No     |
| Inv3DReal                       | 360 photos of printed invoices                        | Flat templates (synthetic set only confirmed)      | 138 MB            | No licence found                                                         | No     |
| WarpDoc                         | 1,020 photos, six deformation types                   | Flat scans                                         | Not checked       | No licence found                                                         | No     |
| DocAligner real set             | Real photos aligned to their scans                    | Layout, tables, flat pages                         | Not checked       | No licence in the repository                                             | No     |

## Decision

- Detection and automatic capture: **SmartDoc 2015 challenge 1**. CC BY 4.0, real hand-held
  frames with corners for every frame, five backgrounds including clutter and occlusion, and a
  corrected capture of each page as the flat reference. 30 frames are in `fixtures/real/`; the
  full set downloads with `fastscan-eval fetch smartdoc`.
- OCR text: **CORD v2**. CC BY 4.0, real phone photos of receipts with a word-level
  transcription. 10 receipts are in `fixtures/real/`. The full set is Parquet, and the
  workspace has no pure-Rust Parquet reader, so only the subset is used.
- Curved pages: **UVDoc benchmark**, download only (`fastscan-eval fetch uvdoc`), because the
  data has no licence statement. It has no corners in a format that the workspace reads
  (MATLAB v7.3), so it measures SSIM against the flat page only. This includes shading.
  See the [UVDoc scoring methods](scanner-public-research.md#separate-image-quality-from-geometry).
- SmartDoc challenge 2 is not used: 38.8 GB, and the two licence statements contradict each
  other.

The metrics follow the projects above: the SmartDoc document-frame IoU, the frame IoU, the
normalized corner error, SSIM against the flat reference at the DocUNet comparison size
(598,400 pixels, single-scale SSIM instead of MS-SSIM), and CER and WER after whitespace
normalization. LD needs SIFT flow, which no pure-Rust dependency gives
([DEC-20261218-pure-rust-computer-vision-dependencies](../decisions/20261218-pure-rust-computer-vision-dependencies.md));
it is not measured.

## Gaps

The datasets do not cover every item of specification section 16.2. Not covered: business
cards, handwritten notes, contracts with several pages, motion blur as a controlled variable,
and several documents in one frame. These need own photos with a release from the people who
took them.

## Sources

- SmartDoc 2015 challenge 1 dataset: <https://github.com/jchazalon/smartdoc15-ch1-dataset>
- SmartDoc 2015 challenge 2: <https://zenodo.org/records/2572929>,
  <http://smartdoc.univ-lr.fr/smartdoc-2015-challenge-2-mobile-ocr-competition/>
- CORD v2: <https://huggingface.co/datasets/naver-clova-ix/cord-v2>
- MIDV-500: <https://arxiv.org/abs/1807.05786>
- UVDoc: <https://github.com/tanguymagne/UVDoc>, <https://github.com/tanguymagne/UVDoc-Dataset>,
  <https://igl.ethz.ch/projects/uvdoc/>
- DocGeoNet and DIR300: <https://github.com/fh2019ustc/DocGeoNet>
- Inv3D and Inv3DReal: <https://felixhertlein.github.io/inv3d/>
- DocAligner: <https://github.com/ZZZHANG-jx/DocAligner>
- WarpDoc: <https://sg-vilab.github.io/event/warpdoc/>
