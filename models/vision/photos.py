"""Optional SmartDoc mask training and evaluation. Split by page, never by frame."""

import argparse
import json
from pathlib import Path

import numpy as np
import torch
from examples import SIDE
from PIL import Image, ImageDraw


def samples(manifest, train):
    for row in json.loads(manifest.read_text())["samples"]:
        if row["dataset"] != "smartdoc15-ch1":
            continue
        page = row["id"].split("-")[2]
        if page.endswith("001") == train:
            continue
        with Image.open(manifest.parent / row["photo"]) as photo:
            w, h = photo.size
            photo.draft("RGB", (SIDE, SIDE))
            image = photo.convert("RGB").resize((SIDE, SIDE), Image.Resampling.BILINEAR)
        target = Image.new("L", (SIDE, SIDE))
        ImageDraw.Draw(target).polygon(
            [(x * SIDE / w, y * SIDE / h) for x, y in row["corners"]], fill=1
        )
        yield (
            row["conditions"][0],
            np.asarray(image).transpose(2, 0, 1),
            np.asarray(target),
        )


def training_set(manifest):
    rows = list(samples(manifest, True))
    if not rows:
        raise ValueError("Use the full SmartDoc fixture manifest for training")
    _, images, targets = zip(*rows)
    return torch.tensor(np.stack(images)), torch.tensor(np.stack(targets))


def mix(batch, photos):
    # The real photographs have corner labels only. Mask out unknown quality targets.
    images, labels, kind, defects = batch
    n = len(images) // 4
    indices = torch.randint(len(photos[0]), (n,))
    images[:n] = photos[0][indices].float() / 255
    labels[:n] = photos[1][indices].long()
    kind[:n] = 1
    defects[:n] = -1


def evaluate(model, manifest):
    import onnxruntime as ort

    config = ort.SessionOptions()
    config.intra_op_num_threads = 2
    session = ort.InferenceSession(
        str(model), config, providers=["CPUExecutionProvider"]
    )
    scores = {}
    for background, image, target in samples(manifest, False):
        x = image[None].astype(np.float32) / 255
        regions = session.run(["regions"], {"image": x})[0]
        mask = regions[0].argmax(axis=0) != 0
        score = (mask & target).sum() / (mask | target).sum()
        scores.setdefault(background, []).append(score)
    if not scores:
        raise ValueError("No held-out SmartDoc samples")
    scores["all"] = [s for group in scores.values() for s in group]
    for name, group in scores.items():
        print(f"{name}  n={len(group)}  mean mask IoU={np.mean(group):.4f}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path)
    parser.add_argument("manifest", type=Path)
    args = parser.parse_args()
    evaluate(args.model, args.manifest)
