# UVDoc public benchmark evaluation

This folder measures the public [UVDoc](https://github.com/tanguymagne/UVDoc) model
on the 50-image UVDoc benchmark. It follows the upstream `uwp_texture` mode in the
[research notes](../../../docs/research/scanner-public-research.md#separate-image-quality-from-geometry):

1. Predict a 45 × 31 grid from the shaded image in `img/`.
2. Apply the same grid to the unshaded image in `warped_textures/`.
3. Compare the result with the flat texture in `texture_sample/`.

An identity grid gives the control without correction. Keep benchmark data
and predictions in a temporary folder. The web build prepares a separate
model download. Git excludes the generated files.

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
redistribute the dataset or its predictions. The checkpoint is part of the
[upstream repository](https://github.com/tanguymagne/UVDoc/tree/4c9b82b537057aff2526e6dd118a847cdd072e82/model).
The web build copies its [MIT license](https://github.com/tanguymagne/UVDoc/blob/4c9b82b537057aff2526e6dd118a847cdd072e82/LICENSE)
alongside the export.

## Export the model for the web app

Run `mise run fetch-uvdoc` before starting the development server or building
the app. The Pages workflow runs this task through `mise run fetch-models`.
It verifies the source and checkpoint, exports the grid, checks predictions,
and places the ONNX file, license and digest in `apps/web/public/models/`.
Vite embeds the digest in the app and worker. If you have the exact checkout
already, set `UVDOC_SOURCE` to its path to skip the clone.

To reproduce the export and inspect its output separately, run these
commands from the repository root. Only the pinned upstream code
and checkpoint are necessary. The app icons supply test inputs for the export.
The exporter checks the graph, compares its predictions with PyTorch and
repeats the export to check that the bytes are identical.

```sh
w=$(mktemp -d)
git clone https://github.com/tanguymagne/UVDoc.git "$w/UVDoc"
git -C "$w/UVDoc" checkout 4c9b82b537057aff2526e6dd118a847cdd072e82
uv venv --python 3.12 "$w/env"
uv pip install --python "$w/env/bin/python" -r models/vision/uvdoc/requirements-export.txt
"$w/env/bin/python" -I models/vision/uvdoc/export_onnx.py \
  --source "$w/UVDoc" --images apps/web/public --output "$w/export"
mise run build-wasm
node models/vision/uvdoc/check_wasm.mjs "$w/export"
echo "$w/export/uvdoc.onnx"
```

The tested export is 31,601,376 bytes. Its SHA-256 is
`d4e9d2544a6d04e8a0734aa519367f99d740366c1bdbc5be3a8e9faac01086f6`.
FastScan checks the size and digest after download and before each use.
The app also accepts existing copies of the original export. Different CPUs
can produce different rounding when the exporter folds batch normalization.

Select **Flatten with UVDoc** in **Crop** to download the model on first use.
For offline use, select **Download UVDoc model** in **Settings → Page
flattening**. This also caches the shared WebAssembly runtime. You can
cancel, retry or remove the download independently of OCR.
No photo or model leaves the device for inference. Use **Stop** to cancel.
Check the edges and text before you save. Changing the crop invalidates the
correction. The saved grid works without the model.

## Run the public benchmark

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

## Check the WebAssembly output

Use the exported folder and the unzipped benchmark from the two procedures
above. Set `export_dir` and `data` to their paths. The script runs both
WebAssembly modules. It checks the reference input and renders each unshaded
texture with the grid from the corresponding shaded image.

```sh
node models/vision/uvdoc/check_wasm.mjs "$export_dir" "$data" "$w/wasm"
mise run fetch-uvdoc
export FASTSCAN_UVDOC_PHOTO="$data/img/00000.png"
pnpm --filter @fastscan/web exec bddgen
pnpm --filter @fastscan/web exec playwright test uvdoc.feature
```

The output contains one PNG and one little-endian float32 grid per sample.
Reshape each grid to `(2, 45, 31)` and transpose to `(45, 31, 2)` for the
comparison with `bm/`. The largest absolute difference from the PyTorch
coordinates was 0.00000185 on the 50 images. Mean MS-SSIM against
`texture_sample/` was 0.786 with `metrics.ms_ssim_matlab`. The app rounds
samples to bytes. The reference script truncates them. This comparison uses
the full image and excludes crop detection and enhancement.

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
