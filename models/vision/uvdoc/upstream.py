"""Shared source checks and model loader for UVDoc export and evaluation."""

import hashlib
import importlib.util
import subprocess
from pathlib import Path

import torch

UPSTREAM_URL = "https://github.com/tanguymagne/UVDoc"
UPSTREAM_COMMIT = "4c9b82b537057aff2526e6dd118a847cdd072e82"
# SHA-256 of files at UPSTREAM_COMMIT.
UPSTREAM_FILES = {
    "model.py": "320f460edc54cf830dfdd9788dfbc1b96a836429b64ed6078a30582be6f59e42",
    "model/best_model.pkl": "7e90861b8a516eb4bc51f84bd889cb77275743d2d1d3ca8091951ec9f2b7da23",
}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_source(source: Path) -> dict:
    head = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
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
    spec = importlib.util.spec_from_file_location(
        "uvdoc_upstream_model", source / "model.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    model = module.UVDocnet(num_filter=32, kernel_size=5)
    ckpt = torch.load(
        source / "model/best_model.pkl", map_location="cpu", weights_only=True
    )
    model.load_state_dict(ckpt["model_state"])
    return model.eval()
