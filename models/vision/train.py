"""Train independent scanner networks, validate them and check the exported ONNX models."""

import argparse
import hashlib
import json
from pathlib import Path

import examples
import numpy as np
import onnx
import onnxruntime as ort
import photos
import torch
from networks import Change, Restore, Scene
from torch.nn import functional as F


def scene_loss(outputs, batch):
    regions, kind, defects = outputs
    _, labels, category, problems = batch
    loss = F.cross_entropy(regions, labels, weight=torch.tensor([1.0, 2.0, 6.0]))
    right = regions.softmax(1)[:, 2]
    target = labels == 2
    loss = (
        loss + 1 - (2 * (right * target).sum() + 1) / (right.sum() + target.sum() + 1)
    )
    known = problems >= 0
    quality = F.binary_cross_entropy_with_logits(defects[known], problems[known])
    return loss + 0.35 * F.cross_entropy(kind, category) + quality


def restore_loss(outputs, batch):
    shade, flow, fill = outputs
    image, target, offsets, clean = batch
    mask = image[:, 3:]
    shading = F.l1_loss(shade, target)
    displacement = F.l1_loss(flow, F.adaptive_avg_pool2d(offsets, flow.shape[-2:]))
    masked = ((fill - clean).abs() * mask).sum() / (3 * mask.sum()).clamp_min(1)
    return shading + 4 * displacement + masked


def change_loss(outputs, batch):
    return F.binary_cross_entropy_with_logits(outputs[0], batch[1])


TASKS = {
    "scene": (Scene, examples.scene, scene_loss),
    "restore": (Restore, examples.corrections, restore_loss),
    "change": (Change, examples.pair, change_loss),
}


@torch.no_grad()
def validate(name, model, batch):
    x = batch[0]
    outputs = model(x)
    if name == "scene":
        masks, kind, defects = outputs
        _, labels, category, problems = batch
        a, b = masks.argmax(1) > 0, labels > 0
        right = masks.argmax(1) == 2
        return {
            "page_iou": ((a & b).sum() / (a | b).sum().clamp_min(1)).item(),
            "right_leaf_iou": (
                (right & (labels == 2)).sum()
                / (right | (labels == 2)).sum().clamp_min(1)
            ).item(),
            "kind_accuracy": (kind.argmax(1) == category).float().mean().item(),
            "presence_accuracy": ((kind.argmax(1) != 0) == (category != 0))
            .float()
            .mean()
            .item(),
            **{
                f"{key}_accuracy": value
                for key, value in zip(
                    examples.DEFECTS,
                    ((defects > 0) == problems.bool()).float().mean(0).tolist(),
                )
            },
        }
    if name == "change":
        return {
            "change_accuracy": ((outputs[0] > 0) == batch[1].bool())
            .float()
            .mean()
            .item()
        }
    shade, flow, fill = outputs
    _, _, offsets, clean = batch
    corrected = (x[:, :3] / (1 - shade)).clamp(0, 1)
    mask = x[:, 3:].bool().expand_as(clean)
    target = F.adaptive_avg_pool2d(offsets, flow.shape[-2:])
    return {
        "original_mae": (x[:, :3] - clean).abs()[~mask].mean().item(),
        "corrected_mae": (corrected - clean).abs()[~mask].mean().item(),
        "fill_mae": (fill - clean).abs()[mask].mean().item(),
        "identity_grid_mae": target.abs().mean().item(),
        "predicted_grid_mae": (flow - target).abs().mean().item(),
    }


def export(path, model, sample):
    torch.onnx.export(
        model,
        sample,
        path,
        input_names=["image"],
        output_names=model.outputs,
        opset_version=17,
        dynamo=False,
    )
    onnx.checker.check_model(str(path))
    session = ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
    actual = session.run(None, {"image": sample.numpy()})
    with torch.no_grad():
        for ref, out in zip(model(sample), actual, strict=True):
            np.testing.assert_allclose(ref.numpy(), out, atol=2e-5, rtol=2e-5)
    return hashlib.sha256(path.read_bytes()).hexdigest()


def train(args, name):
    torch.manual_seed(args.seed)
    network, generate, loss_fn = TASKS[name]
    model = network()
    real = (
        photos.training_set(args.smartdoc)
        if name == "scene" and args.smartdoc
        else None
    )
    optimizer = torch.optim.AdamW(model.parameters(), lr=0.003)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(optimizer, args.steps)
    for step in range(args.steps):
        batch = generate(args.batch)
        if real is not None:
            photos.mix(batch, real)
        loss = loss_fn(model(batch[0]), batch)
        if not torch.isfinite(loss):
            raise ArithmeticError(f"{name} loss is not finite")
        optimizer.zero_grad(set_to_none=True)
        loss.backward()
        optimizer.step()
        schedule.step()
        if (step + 1) % 100 == 0:
            print(name, step + 1, round(loss.item(), 4), flush=True)
    model.eval()
    torch.manual_seed(args.seed + 1)
    validation = generate(128)
    metrics = validate(name, model, validation)
    digest = export(args.output / f"{name}.onnx", model, validation[0][:1])
    record = {
        "steps": args.steps,
        "batch": args.batch,
        "seed": args.seed,
        "sha256": digest,
        "metrics": metrics,
    }
    if real is not None:
        record["smartdoc_training_samples"] = len(real[0])
    print(name, record, flush=True)
    (args.output / f"{name}.json").write_text(json.dumps(record, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--steps", type=int, default=1200)
    parser.add_argument("--batch", type=int, default=16)
    parser.add_argument("--seed", type=int, default=712)
    parser.add_argument("--task", choices=TASKS)
    parser.add_argument(
        "--smartdoc", type=Path, help="Full SmartDoc fixtures.json for the scene model"
    )
    parser.add_argument("--output", type=Path, default=Path(__file__).parent / "output")
    args = parser.parse_args()
    if min(args.steps, args.batch) <= 0:
        parser.error("Steps and batch size must be positive")
    args.output.mkdir(parents=True, exist_ok=True)
    torch.set_num_threads(4)
    for task in [args.task] if args.task else TASKS:
        train(args, task)
