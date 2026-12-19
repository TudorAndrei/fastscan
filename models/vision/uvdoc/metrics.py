"""Image metrics for the public UVDoc benchmark.

`ms_ssim_matlab` ports the upstream MATLAB score (`evalScriptUVDoc.m` and
`evalUnwarp.m`) to NumPy. It is an approximation: MATLAB's `imresize`,
`impyramid` and `ssim` are reimplemented from their documented behaviour and
were not checked against a MATLAB installation.

The line metric functions follow `uvdocBenchmark_metric.py` at the pinned
upstream commit. They use the same PyTorch sampling calls.
"""

from __future__ import annotations

import numpy as np
import torch
import torch.nn.functional as F
from scipy import ndimage

# MATLAB rgb2gray coefficients (inverse of the NTSC YIQ transform).
RGB2GRAY = np.array([0.298936021293775, 0.587043074451121, 0.114020904255103])
# Target pixel count for the reference image in evalScriptUVDoc.m.
REFERENCE_AREA = 598400
MS_SSIM_WEIGHTS = np.array([0.0448, 0.2856, 0.3001, 0.2363, 0.1333])
LINE_SIZE = 1000
LINE_COUNT = 25


def rgb2gray(rgb: np.ndarray) -> np.ndarray:
    """Convert uint8 RGB (H, W, 3) to uint8 grey like MATLAB rgb2gray."""
    if rgb.ndim != 3 or rgb.shape[2] != 3:
        raise ValueError(f"expected an RGB image, got shape {rgb.shape}")
    f = rgb.astype(np.float64)
    grey = f[..., 0] * RGB2GRAY[0] + f[..., 1] * RGB2GRAY[1] + f[..., 2] * RGB2GRAY[2]
    return np.clip(np.round(grey), 0, 255).astype(np.uint8)


def _cubic(x: np.ndarray) -> np.ndarray:
    ax = np.abs(x)
    ax2 = ax * ax
    ax3 = ax2 * ax
    return (1.5 * ax3 - 2.5 * ax2 + 1) * (ax <= 1) + (
        -0.5 * ax3 + 2.5 * ax2 - 4 * ax + 2
    ) * ((ax > 1) & (ax <= 2))


def _contributions(in_len: int, out_len: int, scale: float) -> tuple[np.ndarray, np.ndarray]:
    """Weights and 0-based source indices for MATLAB bicubic imresize."""
    width = 4.0
    if scale < 1:
        width /= scale

        def kernel(x: np.ndarray) -> np.ndarray:
            return scale * _cubic(scale * x)

    else:
        kernel = _cubic
    out = np.arange(1, out_len + 1, dtype=np.float64)
    u = out / scale + 0.5 * (1 - 1 / scale)
    left = np.floor(u - width / 2)
    taps = int(np.ceil(width)) + 2
    idx = left[:, None] + np.arange(taps)[None, :]
    weights = kernel(u[:, None] - idx)
    weights /= weights.sum(axis=1, keepdims=True)
    mirror = np.concatenate([np.arange(in_len), np.arange(in_len - 1, -1, -1)])
    idx = mirror[np.mod(idx - 1, 2 * in_len).astype(np.int64)]
    return weights, idx


def _resize_axis(img: np.ndarray, axis: int, out_len: int, scale: float) -> np.ndarray:
    weights, idx = _contributions(img.shape[axis], out_len, scale)
    moved = np.moveaxis(img.astype(np.float64), axis, 0)
    res = np.einsum("ok,ok...->o...", weights, moved[idx])
    return np.moveaxis(res, 0, axis)


def imresize_bicubic(
    img: np.ndarray, *, scale: float | None = None, size: tuple[int, int] | None = None
) -> np.ndarray:
    """MATLAB-style bicubic imresize with antialiasing for 2D uint8 images.

    Give either a scalar `scale` (output size is ceil(scale * input)) or an
    output `size` as (rows, cols). The result is rounded to uint8.
    """
    if (scale is None) == (size is None):
        raise ValueError("give exactly one of scale or size")
    h, w = img.shape
    if scale is not None:
        out = (int(np.ceil(scale * h)), int(np.ceil(scale * w)))
        scales = (scale, scale)
    else:
        out = size
        scales = (out[0] / h, out[1] / w)
    # MATLAB resizes the dimension with the smallest scale first.
    order = sorted(range(2), key=lambda d: scales[d])
    res = img.astype(np.float64)
    for d in order:
        res = _resize_axis(res, d, out[d], scales[d])
    return np.clip(np.round(res), 0, 255).astype(np.uint8)


def impyramid_reduce(img: np.ndarray) -> np.ndarray:
    """MATLAB impyramid(img, 'reduce') for 2D uint8 images."""
    a = 0.375
    kernel = np.array([0.25 - a / 2, 0.25, a, 0.25, 0.25 - a / 2])
    res = img.astype(np.float64)
    for axis in range(2):
        res = ndimage.correlate1d(res, kernel, axis=axis, mode="reflect")
        res = np.clip(np.round(res), 0, 255)
        res = res[::2] if axis == 0 else res[:, ::2]
    return res.astype(np.uint8)


def _gauss_kernel(sigma: float = 1.5) -> np.ndarray:
    radius = int(np.ceil(3 * sigma))
    x = np.arange(-radius, radius + 1, dtype=np.float64)
    k = np.exp(-(x * x) / (2 * sigma * sigma))
    return k / k.sum()


def ssim_matlab(x: np.ndarray, y: np.ndarray) -> float:
    """MATLAB ssim(x, y) for uint8 greyscale images with default settings."""
    if x.shape != y.shape:
        raise ValueError(f"shape mismatch {x.shape} != {y.shape}")
    k = _gauss_kernel()

    def blur(a: np.ndarray) -> np.ndarray:
        a = ndimage.correlate1d(a, k, axis=0, mode="nearest")
        return ndimage.correlate1d(a, k, axis=1, mode="nearest")

    xf = x.astype(np.float64)
    yf = y.astype(np.float64)
    c1 = (0.01 * 255) ** 2
    c2 = (0.03 * 255) ** 2
    mx, my = blur(xf), blur(yf)
    mx2, my2, mxy = mx * mx, my * my, mx * my
    sx2 = blur(xf * xf) - mx2
    sy2 = blur(yf * yf) - my2
    sxy = blur(xf * yf) - mxy
    num = (2 * mxy + c1) * (2 * sxy + c2)
    den = (mx2 + my2 + c1) * (sx2 + sy2 + c2)
    return float(np.mean(num / den))


def ms_ssim_matlab(prediction_rgb: np.ndarray, reference_rgb: np.ndarray) -> float:
    """Upstream UVDoc MS-SSIM between an unwarped RGB image and the flat reference.

    Follows evalScriptUVDoc.m: grey conversion, resize of the reference to
    about 598,400 pixels, resize of the prediction to the reference size,
    then five weighted SSIM scores (evalUnwarp.m). The score has no unit;
    1 means identical.
    """
    ref = rgb2gray(reference_rgb)
    pred = rgb2gray(prediction_rgb)
    rh, rw = ref.shape
    ref = imresize_bicubic(ref, scale=float(np.sqrt(REFERENCE_AREA / (rh * rw))))
    pred = imresize_bicubic(pred, size=ref.shape)
    scores = []
    for _ in range(len(MS_SSIM_WEIGHTS)):
        scores.append(ssim_matlab(pred, ref))
        pred = impyramid_reduce(pred)
        ref = impyramid_reduce(ref)
    return float(MS_SSIM_WEIGHTS @ np.array(scores))


def bilinear_unwarp(image: torch.Tensor, grid: torch.Tensor, size: tuple[int, int]) -> torch.Tensor:
    """Upstream utils.bilinear_unwarping.

    image: B x C x H x W float. grid: B x 2 x Gh x Gw (x then y, range -1..1).
    size: output (width, height).
    """
    upsampled = F.interpolate(grid, size=(size[1], size[0]), mode="bilinear", align_corners=True)
    return F.grid_sample(image, upsampled.permute(0, 2, 3, 1), align_corners=True)


def identity_grid(rows: int = 45, cols: int = 31) -> torch.Tensor:
    """A 1 x 2 x rows x cols grid that leaves the image unchanged."""
    ys, xs = torch.meshgrid(
        torch.linspace(-1, 1, rows), torch.linspace(-1, 1, cols), indexing="ij"
    )
    return torch.stack([xs, ys])[None]


def _stripe(position: int, horizontal: bool) -> np.ndarray:
    im = np.full((LINE_SIZE, LINE_SIZE, 3), 255, dtype=np.uint8)
    if horizontal:
        im[position : position + 1, :] = 0
    else:
        im[:, position : position + 1] = 0
    return im


def warp_texture(texture: np.ndarray, uvmap: np.ndarray) -> np.ndarray:
    """Upstream uvdocBenchmark_metric.warp_texture (ground-truth forward warp)."""
    tex = torch.from_numpy(texture.transpose(2, 0, 1)[None].copy()).float()
    uv = torch.from_numpy((uvmap * 2 - 1)[None]).float()
    warped = F.grid_sample(tex, uv, align_corners=False)
    warped = np.clip(warped[0].numpy().transpose(1, 2, 0), 0, 255) / 255
    grey = np.all(warped == 0.5, axis=-1)
    warped[grey] = np.nan
    mask = 1 - np.all(np.isnan(warped), axis=-1).astype(int)
    # skimage.morphology.binary_erosion treats pixels outside the image as set.
    small = ndimage.binary_erosion(mask, border_value=1).astype(int)[..., None]
    warped[np.repeat(~small.astype(bool), 3, axis=-1)] = 1
    return (warped * 255).astype(np.uint8)


def line_std(uvmap: np.ndarray, grid: torch.Tensor, position: int, horizontal: bool) -> float:
    """Spread in pixels of one straight line after warp and predicted unwarp.

    grid: 1 x 2 x Gh x Gw backward map. Returns NaN when no line pixel survives.
    """
    warped = warp_texture(_stripe(position, horizontal), uvmap)
    img = torch.from_numpy(warped.astype(np.float64).transpose(2, 0, 1)[None] / 255.0).float()
    unwarped = bilinear_unwarp(img, grid.float(), (LINE_SIZE, LINE_SIZE))[0, 0].numpy()
    rows, cols = np.where(unwarped < 0.5)
    if len(rows) == 0:
        return float("nan")
    return float(np.std(rows if horizontal else cols))


def line_metric(uvmap: np.ndarray, grid: torch.Tensor, n_lines: int = LINE_COUNT) -> tuple[float, float]:
    """Mean horizontal and vertical line spread (pixels in a 1000 x 1000 output)."""
    hor, ver = [], []
    for pos in np.linspace(50, 950, n_lines, dtype=int):
        hor.append(line_std(uvmap, grid, int(pos), True))
        ver.append(line_std(uvmap, grid, int(pos), False))
    with np.errstate(all="ignore"):
        return float(np.nanmean(hor)), float(np.nanmean(ver))
