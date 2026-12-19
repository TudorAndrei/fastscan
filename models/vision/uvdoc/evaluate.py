"""Evaluate the public UVDoc model on the 50-image UVDoc benchmark.

The script verifies the pinned upstream source and weights, predicts a grid
from each shaded image in `img/`, applies the same grid to the unshaded
`warped_textures/` image and compares the result with `texture_sample/`.
An identity grid gives the no-correction control.

Example:
    python -I models/vision/uvdoc/evaluate.py \
        --source /private/tmp/fastscan-uvdoc-x/src/UVDoc \
        --data /private/tmp/fastscan-uvdoc-x/data/UVDoc_benchmark \
        --output /private/tmp/fastscan-uvdoc-x/run
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import platform
import subprocess
import sys
import time
from pathlib import Path

import cv2
import h5py
import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from metrics import bilinear_unwarp, identity_grid, line_metric, ms_ssim_matlab  # noqa: E402

UPSTREAM_URL = "https://github.com/tanguymagne/UVDoc"
UPSTREAM_COMMIT = "4c9b82b537057aff2526e6dd118a847cdd072e82"
# SHA-256 of files at UPSTREAM_COMMIT.
UPSTREAM_FILES = {
    "model.py": "320f460edc54cf830dfdd9788dfbc1b96a836429b64ed6078a30582be6f59e42",
    "model/best_model.pkl": "7e90861b8a516eb4bc51f84bd889cb77275743d2d1d3ca8091951ec9f2b7da23",
}
# fixtures/real/datasets.json, entry uvdoc-benchmark.
DATASET_ZIP_SHA256 = "8bf91a3e0d9bfa3655a8bcb38b74c1a8c02a9f1ba5ce34cfc51e5ae0660067ac"
IMG_SIZE = (488, 712)  # width, height of the network input
SAMPLE_COUNT = 50
# Authors' corrected scores on all 50 images (README erratum, MATLAB metric).
PUBLISHED = {"ms_ssim": 0.785, "ad": 0.119}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_source(source: Path) -> dict:
    head = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "HEAD"], capture_output=True, text=True, check=True
    ).stdout.strip()
    if head != UPSTREAM_COMMIT:
        raise SystemExit(f"upstream commit {head} != pinned {UPSTREAM_COMMIT}")
    hashes = {}
    for rel, expected in UPSTREAM_FILES.items():
        actual = sha256(source / rel)
        if actual != expected:
            raise SystemExit(f"{rel}: sha256 {actual} != pinned {expected}")
        hashes[rel] = actual
    return {"url": UPSTREAM_URL, "commit": head, "sha256": hashes}


def load_model(source: Path) -> torch.nn.Module:
    """Build UVDocnet from the verified upstream model.py and load weights safely."""
    spec = importlib.util.spec_from_file_location("uvdoc_upstream_model", source / "model.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    model = module.UVDocnet(num_filter=32, kernel_size=5)
    ckpt = torch.load(source / "model/best_model.pkl", map_location="cpu", weights_only=True)
    model.load_state_dict(ckpt["model_state"])
    return model.eval()


def read_rgb(path: Path) -> np.ndarray:
    img = cv2.imread(str(path), cv2.IMREAD_COLOR)
    if img is None:
        raise SystemExit(f"cannot read {path}")
    return cv2.cvtColor(img, cv2.COLOR_BGR2RGB)


def read_uvmap(path: Path) -> np.ndarray:
    """Load an hdf5storage MATLAB v7.3 uv map as (H, W, 2) like hdf5storage.loadmat."""
    with h5py.File(path, "r") as f:
        return f["uv"][()].T


@torch.inference_mode()
def predict_grid(model: torch.nn.Module, shaded_rgb: np.ndarray) -> torch.Tensor:
    """Upstream uvdocBenchmark_pred preprocessing and forward pass; 1 x 2 x 45 x 31."""
    x = cv2.resize(shaded_rgb.astype(np.float32) / 255.0, IMG_SIZE)
    x = torch.from_numpy(x.transpose(2, 0, 1))[None]
    grid, _ = model(x)
    return grid


@torch.inference_mode()
def unwarp(rgb: np.ndarray, grid: torch.Tensor) -> np.ndarray:
    """Apply a grid at full resolution; uint8 truncation as upstream."""
    img = torch.from_numpy(rgb.transpose(2, 0, 1) / 255.0).float()[None]
    out = bilinear_unwarp(img, grid, (rgb.shape[1], rgb.shape[0]))
    return (out[0].numpy().transpose(1, 2, 0) * 255).astype(np.uint8)


def summarise(values: list[float]) -> dict:
    arr = np.asarray(values, dtype=np.float64)
    return {
        "mean": float(np.nanmean(arr)),
        "median": float(np.nanmedian(arr)),
        "min": float(np.nanmin(arr)),
        "max": float(np.nanmax(arr)),
        "nan": int(np.isnan(arr).sum()),
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--source", type=Path, required=True, help="UVDoc git checkout")
    ap.add_argument("--data", type=Path, required=True, help="UVDoc_benchmark directory")
    ap.add_argument("--output", type=Path, required=True, help="new output directory")
    ap.add_argument("--zip", type=Path, help="UVDoc_benchmark.zip to verify against the manifest")
    ap.add_argument("--limit", type=int, help="evaluate only the first N samples")
    ap.add_argument("--no-lines", action="store_true", help="skip the line metric")
    args = ap.parse_args(argv)

    torch.manual_seed(0)
    provenance = {"source": verify_source(args.source)}
    if args.zip:
        digest = sha256(args.zip)
        if digest != DATASET_ZIP_SHA256:
            raise SystemExit(f"dataset zip sha256 {digest} != {DATASET_ZIP_SHA256}")
        provenance["dataset_zip_sha256"] = digest

    samples = sorted(p.stem for p in (args.data / "img").glob("*.png"))
    if args.limit is None and len(samples) != SAMPLE_COUNT:
        raise SystemExit(f"expected {SAMPLE_COUNT} samples, found {len(samples)}")
    samples = samples[: args.limit]

    model = load_model(args.source)
    args.output.mkdir(parents=True, exist_ok=False)
    for sub in ("uwp_texture", "uwp_img", "bm"):
        (args.output / sub).mkdir()

    inputs = hashlib.sha256()
    rows = []
    started = time.perf_counter()
    for name in samples:
        t0 = time.perf_counter()
        paths = {d: args.data / d / f"{name}.png" for d in ("img", "warped_textures", "texture_sample")}
        for d, p in paths.items():
            inputs.update(f"{d}/{name}.png {sha256(p)}\n".encode())
        shaded = read_rgb(paths["img"])
        texture = read_rgb(paths["warped_textures"])
        reference = read_rgb(paths["texture_sample"])
        if shaded.shape != texture.shape:
            raise SystemExit(f"{name}: img and warped_textures differ in size")

        grid = predict_grid(model, shaded)
        uwp_texture = unwarp(texture, grid)
        uwp_img = unwarp(shaded, grid)
        cv2.imwrite(str(args.output / "uwp_texture" / f"{name}.png"), cv2.cvtColor(uwp_texture, cv2.COLOR_RGB2BGR))
        cv2.imwrite(str(args.output / "uwp_img" / f"{name}.png"), cv2.cvtColor(uwp_img, cv2.COLOR_RGB2BGR))
        np.save(args.output / "bm" / f"{name}.npy", grid[0].numpy().transpose(1, 2, 0))

        g = grid[0].numpy()
        row = {
            "sample": name,
            "grid_outside_fraction": float(np.mean(np.abs(g) > 1)),
            "ms_ssim_uvdoc_texture": ms_ssim_matlab(uwp_texture, reference),
            "ms_ssim_identity_texture": ms_ssim_matlab(texture, reference),
            "ms_ssim_uvdoc_img": ms_ssim_matlab(uwp_img, reference),
            "ms_ssim_identity_img": ms_ssim_matlab(shaded, reference),
        }
        if not args.no_lines:
            meta = json.loads((args.data / "metadata_sample" / f"{name}.json").read_text())
            uvmap = read_uvmap(args.data / "uvmap" / f"{meta['geom_name']}.mat")
            row["line_hor_uvdoc"], row["line_ver_uvdoc"] = line_metric(uvmap, grid)
            row["line_hor_identity"], row["line_ver_identity"] = line_metric(uvmap, identity_grid())
        row["seconds"] = time.perf_counter() - t0
        rows.append(row)
        print(json.dumps(row), flush=True)

    metric_keys = [k for k in rows[0] if k not in ("sample", "seconds")]
    result = {
        "samples": len(rows),
        "summary": {k: summarise([r[k] for r in rows]) for k in metric_keys},
        "published_uvdoc_all_50": PUBLISHED,
        "units": {
            "ms_ssim_*": "no unit, 1 = identical; NumPy port of the MATLAB metric",
            "line_*": "pixels (standard deviation) in a 1000 x 1000 output; lower is better",
            "grid_outside_fraction": "fraction of grid coordinates outside -1..1",
        },
        "provenance": {**provenance, "inputs_sha256": inputs.hexdigest()},
        "environment": {
            "python": sys.version.split()[0],
            "platform": platform.platform(),
            "torch": torch.__version__,
            "torch_threads": torch.get_num_threads(),
            "numpy": np.__version__,
            "opencv": cv2.__version__,
            "device": "cpu",
        },
        "seconds": time.perf_counter() - started,
        "per_sample": rows,
    }
    (args.output / "results.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result["summary"], indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
