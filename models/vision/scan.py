"""Local ONNX inference on a camera photo or a rectified page. Originals stay intact."""

import argparse
import json
from pathlib import Path

import numpy as np
import onnxruntime as ort
import torch
from examples import CLASSES, DEFECTS, SIDE
from PIL import Image, ImageOps
from torch.nn import functional as F


def read(path, mode="RGB"):
    with Image.open(path) as image:
        if image.width * image.height > 64_000_000:
            raise ValueError("The maximum image size is 64 million pixels")
        return ImageOps.exif_transpose(image).convert(mode)


def tensor(image):
    array = np.array(image, dtype=np.float32) / 255
    return (
        torch.from_numpy(array)
        .reshape(image.height, image.width, -1)
        .permute(2, 0, 1)[None]
    )


def small(image):
    return tensor(image.resize((SIDE, SIDE), Image.Resampling.BILINEAR))


def infer(directory, name, image):
    session = ort.InferenceSession(
        str(directory / f"{name}.onnx"), providers=["CPUExecutionProvider"]
    )
    out = session.run(None, {"image": image.numpy()})
    if not all(np.isfinite(value).all() for value in out):
        raise ValueError("The model returned an invalid value")
    return [torch.from_numpy(value) for value in out]


def inspect(models, image, dest):
    regions, kind, defects = infer(models, "scene", small(image))
    masks = regions.argmax(1)[0].numpy()
    for name, pixels in (("page", masks > 0), ("right", masks == 2)):
        mask = Image.fromarray(pixels.astype(np.uint8) * 255)
        mask.resize(image.size, Image.Resampling.NEAREST).save(dest / f"{name}.png")
    classes = kind.softmax(1)[0].tolist()
    return {
        "presence": 1 - classes[0],
        "classes": dict(zip(CLASSES, classes, strict=True)),
        "defects": dict(zip(DEFECTS, defects.sigmoid()[0].tolist(), strict=True)),
    }


def torch_glare(unlit, lit):
    """Fraction of aligned page tiles with new clipping and lost ink contrast."""

    def tiles(image):
        gray = small(image.convert("L"))[0, 0]
        return gray.unfold(0, 8, 8).unfold(1, 8, 8).flatten(2)

    before, after = tiles(unlit), tiles(lit)
    clipped = (after >= 0.98) & (before < 0.98)
    loss = after.std(2) < before.std(2) * 0.5
    risk = (clipped.float().mean(2) > 0.25) & (before.std(2) > 0.05) & loss
    return risk.float().mean().item()


def restore(image, mask, shade, flow, fill, flatten):
    """Apply low resolution corrections at page resolution. Fill only selected pixels."""
    if mask.size != image.size:
        raise ValueError("Use a mask with the same dimensions as the page")
    height, width = image.height, image.width
    if height * width > 8_000_000:
        raise ValueError("Use a rectified page of at most 8 MP for this prototype")

    def enlarge(x):
        return F.interpolate(x, (height, width), mode="bilinear", align_corners=True)

    page = tensor(image)
    corrected = (page / (1 - enlarge(shade).clamp(0, 0.65))).clamp(0, 1)
    corrected = torch.where(tensor(mask) > 0.5, enlarge(fill), corrected)
    if flatten:
        y, x = torch.meshgrid(
            torch.linspace(-1, 1, height), torch.linspace(-1, 1, width), indexing="ij"
        )
        grid = torch.stack((x, y), -1)[None] + enlarge(flow).permute(0, 2, 3, 1)
        corrected = F.grid_sample(
            corrected, grid, padding_mode="border", align_corners=True
        )
    pixels = corrected[0].permute(1, 2, 0).clamp(0, 1).mul(255).round().byte().numpy()
    return Image.fromarray(pixels)


def run(args):
    image = read(args.image)
    args.output.mkdir(parents=True, exist_ok=False)
    if args.page:
        mask = read(args.mask, "L") if args.mask else Image.new("L", image.size)
        data = torch.cat((small(image), (small(mask) > 0.5).float()), 1)
        result = infer(args.models, "restore", data)
        restored = restore(image, mask, *result, args.flatten)
        restored.save(args.output / "preview.png")
        report = {"flatten": args.flatten, "mask": bool(args.mask)}
    else:
        report = inspect(args.models, image, args.output)
    if args.previous:
        previous = small(read(args.previous, "L"))
        current = small(image.convert("L"))
        (changed,) = infer(args.models, "change", torch.cat((previous, current), 1))
        report["page_change"] = changed.sigmoid().item()
    if args.unlit:
        report["glare_tile_fraction"] = torch_glare(read(args.unlit), image)
    (args.output / "scores.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("output", type=Path, help="New directory for the results")
    parser.add_argument("--models", type=Path, default=Path(__file__).parent / "output")
    parser.add_argument(
        "--page", action="store_true", help="Process an already rectified page"
    )
    parser.add_argument(
        "--mask", type=Path, help="White pixels select the area to fill"
    )
    parser.add_argument(
        "--flatten", action="store_true", help="Apply the estimated page grid"
    )
    parser.add_argument(
        "--previous", type=Path, help="Previous aligned page for change detection"
    )
    parser.add_argument(
        "--unlit", type=Path, help="Same aligned page with the torch off"
    )
    args = parser.parse_args()
    if not args.page and (args.mask or args.flatten or args.unlit):
        parser.error("--mask, --flatten and --unlit require --page")
    torch.set_num_threads(4)
    run(args)
