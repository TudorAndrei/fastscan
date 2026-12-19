"""Export the pinned public UVDoc model to a fixed-shape ONNX grid model.

The graph has one input and one output:

    input  "image" float32 [1, 3, 712, 488]  RGB, NCHW, values 0..1
    output "grid"  float32 [1, 2, 45, 31]    x, y sample positions in -1..1,
                                             for grid_sample(align_corners=True)

The 3D branch of UVDocnet is not exported. BatchNorm is folded into the
convolutions and all constants are folded, so the graph uses only standard
ONNX operators (Conv, Relu, Add, Concat, Pad, PRelu).

The script verifies the pinned upstream commit and file hashes, loads the
weights with `weights_only=True`, exports, checks the ONNX model with
onnx.checker and compares ONNX Runtime with PyTorch on real benchmark images.

Example:
    python -I models/vision/uvdoc/export_onnx.py \
        --source /private/tmp/fastscan-uvdoc-x/src/UVDoc \
        --images /private/tmp/fastscan-uvdoc-x/data/UVDoc_benchmark/img \
        --output /private/tmp/fastscan-uvdoc-live

Writes `uvdoc.onnx`, `input.f32` (the first image as little-endian float32
NCHW), `grid.f32` (PyTorch grid for that input, little-endian float32) and
`export.json` (hashes, operators, parity numbers) into `--output`.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import sys
from collections import Counter
from pathlib import Path

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from upstream import load_model, sha256, verify_source

INPUT_NAME = "image"
OUTPUT_NAME = "grid"
INPUT_SHAPE = (1, 3, 712, 488)
OUTPUT_SHAPE = (1, 2, 45, 31)
OPSET = 17
# Operators that rten 0.28 runs and that the export is expected to use.
ALLOWED_OPS = frozenset({"Conv", "Relu", "Add", "Concat", "Pad", "PRelu"})
# Maximum absolute grid difference allowed between ONNX Runtime and PyTorch.
PARITY_ATOL = 1e-4


class GridOnly(torch.nn.Module):
    """UVDocnet with only the 2D grid output."""

    def __init__(self, net: torch.nn.Module):
        super().__init__()
        self.net = net

    def forward(self, image: torch.Tensor) -> torch.Tensor:
        n = self.net
        down = n.resnet_down(n.resnet_head(image))
        bridges = [getattr(n, f"bridge_{i}")(down) for i in range(1, 7)]
        bridge = n.bridge_concat(torch.cat(bridges, dim=1))
        return n.out_point_positions2D(bridge)


def export_bytes(model: torch.nn.Module) -> bytes:
    """Export with the TorchScript exporter; output bytes are deterministic."""
    torch.manual_seed(0)
    buf = io.BytesIO()
    with torch.no_grad():
        torch.onnx.export(
            GridOnly(model).eval(),
            (torch.zeros(INPUT_SHAPE),),
            buf,
            dynamo=False,
            export_params=True,
            opset_version=OPSET,
            do_constant_folding=True,
            training=torch.onnx.TrainingMode.EVAL,
            input_names=[INPUT_NAME],
            output_names=[OUTPUT_NAME],
            dynamic_axes=None,
        )
    return fold_constants(buf.getvalue())


def fold_constants(onnx_bytes: bytes) -> bytes:
    """Evaluate every node whose inputs are all constant and store the result as an initializer.

    The TorchScript exporter leaves the reflect-pad amounts as a small
    Constant/ConstantOfShape/Reshape/Slice/Transpose/Cast chain. After this pass
    each Pad takes a constant int64 `pads` initializer and no Constant nodes remain.
    """
    import onnx
    from onnx import numpy_helper
    from onnx.reference import ReferenceEvaluator

    m = onnx.load_from_string(onnx_bytes)
    g = m.graph
    known = {t.name: numpy_helper.to_array(t) for t in g.initializer}
    initial = set(known)
    kept = []
    for node in g.node:
        if node.op_type != "Constant" and not all(i in known for i in node.input if i):
            kept.append(node)
            continue
        sub = onnx.helper.make_graph(
            [node],
            "fold",
            [
                onnx.helper.make_tensor_value_info(
                    i,
                    onnx.helper.np_dtype_to_tensor_dtype(known[i].dtype),
                    known[i].shape,
                )
                for i in node.input
                if i
            ],
            [onnx.helper.make_value_info(o, onnx.TypeProto()) for o in node.output],
        )
        sub_model = onnx.helper.make_model(
            sub, opset_imports=m.opset_import, ir_version=m.ir_version
        )
        outs = ReferenceEvaluator(sub_model).run(
            None, {i: known[i] for i in node.input if i}
        )
        known.update(zip(node.output, (np.asarray(o) for o in outs)))
    used = {i for n in kept for i in n.input} | {o.name for o in g.output}
    del g.node[:]
    g.node.extend(kept)
    keep_init = [t for t in g.initializer if t.name in used]
    new_init = [
        numpy_helper.from_array(known[name], name)
        for name in sorted(used - initial)
        if name in known
    ]
    del g.initializer[:]
    g.initializer.extend(keep_init + new_init)
    del g.value_info[:]
    m = onnx.shape_inference.infer_shapes(m, check_type=True, strict_mode=True)
    return m.SerializeToString(deterministic=True)


def describe(onnx_bytes: bytes) -> dict:
    """Check the model and list its operators, opset and IO shapes."""
    import onnx

    m = onnx.load_from_string(onnx_bytes)
    onnx.checker.check_model(m, full_check=True)

    def shape(v):
        return [
            d.dim_value if d.HasField("dim_value") else d.dim_param
            for d in v.type.tensor_type.shape.dim
        ]

    return {
        "opset": {o.domain or "ai.onnx": o.version for o in m.opset_import},
        "ir_version": m.ir_version,
        "operators": dict(sorted(Counter(n.op_type for n in m.graph.node).items())),
        "node_domains": sorted({n.domain or "ai.onnx" for n in m.graph.node}),
        "inputs": {v.name: shape(v) for v in m.graph.input},
        "outputs": {v.name: shape(v) for v in m.graph.output},
        "initializers": len(m.graph.initializer),
        "parameters": int(sum(np.prod(t.dims) for t in m.graph.initializer)),
    }


def preprocess(path: Path) -> np.ndarray:
    """Read an image as RGB and resize it like upstream (cv2 INTER_LINEAR on float32).

    Returns float32 NCHW [1, 3, 712, 488] in 0..1.
    """
    from PIL import Image

    with Image.open(path) as im:
        rgb = np.asarray(im.convert("RGB"), dtype=np.float32) / 255.0
    x = torch.from_numpy(rgb.transpose(2, 0, 1).copy())[None]
    x = torch.nn.functional.interpolate(
        x, size=INPUT_SHAPE[2:], mode="bilinear", align_corners=False, antialias=False
    )
    return np.ascontiguousarray(x.numpy(), dtype=np.float32)


@torch.inference_mode()
def torch_grid(model: torch.nn.Module, x: np.ndarray) -> np.ndarray:
    grid, _ = model(torch.from_numpy(x))
    return grid.numpy().astype(np.float32)


def ort_session(onnx_bytes: bytes):
    import onnxruntime as ort

    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 1
    return ort.InferenceSession(onnx_bytes, opts, providers=["CPUExecutionProvider"])


def write_le_f32(path: Path, arr: np.ndarray) -> None:
    path.write_bytes(np.ascontiguousarray(arr, dtype="<f4").tobytes())


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument(
        "--source", type=Path, required=True, help="UVDoc checkout at the pinned commit"
    )
    ap.add_argument(
        "--images",
        type=Path,
        required=True,
        help="directory of sample images (PNG/JPEG)",
    )
    ap.add_argument(
        "--output",
        type=Path,
        required=True,
        help="output directory (created if needed)",
    )
    ap.add_argument(
        "--count", type=int, default=5, help="number of sample images to compare"
    )
    args = ap.parse_args(argv)

    torch.set_num_threads(1)
    provenance = verify_source(args.source)
    model = load_model(args.source)

    onnx_bytes = export_bytes(model)
    if export_bytes(model) != onnx_bytes:
        raise SystemExit("export is not deterministic: two exports differ")
    info = describe(onnx_bytes)
    extra = set(info["operators"]) - ALLOWED_OPS
    if extra or info["node_domains"] != ["ai.onnx"]:
        raise SystemExit(
            f"unexpected operators {sorted(extra)} or domains {info['node_domains']}"
        )
    if info["inputs"] != {INPUT_NAME: list(INPUT_SHAPE)} or info["outputs"] != {
        OUTPUT_NAME: list(OUTPUT_SHAPE)
    }:
        raise SystemExit(f"unexpected IO {info['inputs']} -> {info['outputs']}")

    args.output.mkdir(parents=True, exist_ok=True)
    onnx_path = args.output / "uvdoc.onnx"
    onnx_path.write_bytes(onnx_bytes)

    images = sorted(
        p
        for p in args.images.iterdir()
        if p.suffix.lower() in {".png", ".jpg", ".jpeg"}
    )
    images = images[: args.count]
    if not images:
        raise SystemExit(f"no images in {args.images}")
    sess = ort_session(onnx_bytes)
    parity = []
    for i, path in enumerate(images):
        x = preprocess(path)
        ref = torch_grid(model, x)
        out = sess.run([OUTPUT_NAME], {INPUT_NAME: x})[0]
        diff = float(np.max(np.abs(out - ref)))
        parity.append(
            {
                "image": path.name,
                "max_abs_diff": diff,
                "grid_min": float(ref.min()),
                "grid_max": float(ref.max()),
            }
        )
        print(json.dumps(parity[-1]), flush=True)
        if i == 0:
            write_le_f32(args.output / "input.f32", x)
            write_le_f32(args.output / "grid.f32", ref)
        if not np.isfinite(diff) or diff > PARITY_ATOL:
            raise SystemExit(
                f"{path.name}: ONNX/PyTorch max abs diff {diff} > {PARITY_ATOL}"
            )

    report = {
        "source": provenance,
        "torch": torch.__version__,
        "onnx_file": {
            "bytes": len(onnx_bytes),
            "sha256": hashlib.sha256(onnx_bytes).hexdigest(),
        },
        "input_f32_sha256": sha256(args.output / "input.f32"),
        "grid_f32_sha256": sha256(args.output / "grid.f32"),
        "input_image": images[0].name,
        "contract": {
            "input": {
                "name": INPUT_NAME,
                "shape": INPUT_SHAPE,
                "dtype": "float32",
                "layout": "NCHW RGB 0..1",
            },
            "output": {
                "name": OUTPUT_NAME,
                "shape": OUTPUT_SHAPE,
                "dtype": "float32",
                "meaning": "channel 0 = x, channel 1 = y in -1..1, grid_sample align_corners=True",
            },
        },
        "graph": info,
        "parity": {"atol": PARITY_ATOL, "images": parity},
    }
    (args.output / "export.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({k: report[k] for k in ("onnx_file", "graph")}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
