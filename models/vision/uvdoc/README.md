# UVDoc public benchmark evaluation

This folder measures the public [UVDoc](https://github.com/tanguymagne/UVDoc) model
on the 50-image UVDoc benchmark. It follows the upstream `uwp_texture` mode in the
[research notes](../../../docs/research/scanner-public-research.md#separate-image-quality-from-geometry):

1. Predict a 45 × 31 grid from the shaded image in `img/`.
2. Apply the same grid to the unshaded image in `warped_textures/`.
3. Compare the result with the flat texture in `texture_sample/`.

An identity grid gives the control without correction. The repository contains
no downloaded data, source or weights. Keep them in a temporary folder.

## Pinned inputs

| Input | Value |
| --- | --- |
| Source | `https://github.com/tanguymagne/UVDoc`, commit `4c9b82b537057aff2526e6dd118a847cdd072e82` (MIT code licence) |
| `model.py` SHA-256 | `320f460edc54cf830dfdd9788dfbc1b96a836429b64ed6078a30582be6f59e42` |
| `model/best_model.pkl` SHA-256 | `7e90861b8a516eb4bc51f84bd889cb77275743d2d1d3ca8091951ec9f2b7da23` |
| `UVDoc_benchmark.zip` SHA-256 | `8bf91a3e0d9bfa3655a8bcb38b74c1a8c02a9f1ba5ce34cfc51e5ae0660067ac` ([manifest](../../../fixtures/real/datasets.json)) |

`evaluate.py` stops if the commit or a hash is different. It loads the checkpoint
on the CPU with `torch.load(..., weights_only=True)`. The checkpoint contains only
`model_state` with 304 tensors. The dataset has no stated licence. Do not
redistribute it, its predictions or the weights from this folder.

## Run

```sh
w=$(mktemp -d /private/tmp/fastscan-uvdoc-XXXXXX)
git clone https://github.com/tanguymagne/UVDoc.git "$w/src/UVDoc"
git -C "$w/src/UVDoc" checkout 4c9b82b537057aff2526e6dd118a847cdd072e82
curl -L -o "$w/UVDoc_benchmark.zip" https://igl.ethz.ch/projects/uvdoc/UVDoc_benchmark.zip
mkdir "$w/data" && cd "$w/data" && unzip -q ../UVDoc_benchmark.zip \
  'UVDoc_benchmark/img/*' 'UVDoc_benchmark/warped_textures/*' \
  'UVDoc_benchmark/texture_sample/*' 'UVDoc_benchmark/metadata_sample/*' \
  'UVDoc_benchmark/uvmap/*' && cd -
uv venv --python 3.12 "$w/venv"
VIRTUAL_ENV="$w/venv" uv pip install -r models/vision/uvdoc/requirements.txt
"$w/venv/bin/python" -I models/vision/uvdoc/evaluate.py --source "$w/src/UVDoc" \
  --data "$w/data/UVDoc_benchmark" --zip "$w/UVDoc_benchmark.zip" --output "$w/run"
UVDOC_SOURCE="$w/src/UVDoc" "$w/venv/bin/python" -I -m unittest discover -s models/vision/uvdoc
```

The output folder receives `results.json` with the per-sample values, a summary,
hashes and versions. It also receives the unwarped PNG files in `uwp_texture/`
and `uwp_img/` and the grids in `bm/`. The MATLAB script can read the PNG files.
Without `UVDOC_SOURCE`, the tests skip the model test.

## Result

Measured on 19 December 2026 on an Apple arm64 CPU. Python 3.12.16, PyTorch 2.8.0
with four threads, NumPy 2.2.6 and OpenCV 4.12.0. Inputs SHA-256
`72cb825cb6831769a5934518f5f230fdff7b55d14cc935adb4fa806f4b843de6`.
The full run took 242 s. A second run gave identical PNG files and scores.

| Measurement (50 images) | UVDoc grid | Identity grid |
| --- | --- | --- |
| MS-SSIM, `uwp_texture` (no unit, higher is better) | 0.785 (median 0.799, range 0.537–0.945) | 0.310 (median 0.312) |
| MS-SSIM, `uwp_img` shaded image | 0.632 | 0.349 |
| Horizontal line spread (pixels, lower is better) | 1.82 (median 1.48) | 11.96 (median 8.13) |
| Vertical line spread (pixels, lower is better) | 2.48 (median 2.15) | 20.68 (median 15.65) |

The UVDoc grid gave a higher MS-SSIM and lower line spread than the identity grid
on all 50 images. No grid point was outside −1 to 1. The authors' corrected value
for all 50 images is MS-SSIM 0.785 and AD 0.119. The measured MS-SSIM agrees to
three decimals. The lowest scores were samples 00045 (0.537), 00046 (0.561) and
00002 (0.600).

The line spread is the standard deviation, in pixels of a 1,000 × 1,000 output,
of 25 horizontal and 25 vertical lines. The script warps each line with the
ground-truth `uvmap` and unwarps it with the grid, as in
`uvdocBenchmark_metric.py`.

## Limits

- MATLAB was not available. `metrics.py` ports `rgb2gray`, bicubic `imresize`,
  `impyramid` and `ssim` from their documented behaviour. A MATLAB run was not
  used to check them. Small differences are possible.
- AD (aligned distortion) and LD (local distortion) need the SIFT Flow MEX files
  in MATLAB. This folder does not report them.
- The OCR scores (CER and ED) need Tesseract. This folder does not report them.
- Upstream uses PyTorch 1.13 on CUDA. This run uses PyTorch 2.8 on the CPU.
- The benchmark is 50 synthetic composites. The texture comparison removes
  lighting errors on purpose. The `uwp_img` row includes shading and is lower.
- Do not compare these values with the single-scale SSIM of the FastScan
  [evaluator](../../../crates/scanner-eval/src/datasets.rs). The metrics and
  inputs are different.
