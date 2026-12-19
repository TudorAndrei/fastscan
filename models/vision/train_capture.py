"""Train the small page classifier that the Rust automatic capture embeds.

The classifier decides from one preview frame if a readable page fills enough of the
view for a full-frame capture. It never sees external images. Every example is drawn
here from random numbers: pages with bars as text, blank walls and sheets, busy
textures and pages that blur or darkness makes unreadable.

The features match `crates/scanner-quality/src/preview.rs`. Change both together.
The script writes `crates/scanner-quality/src/page_model.rs` with the weights and two
parity cases that the Rust tests check, plus a JSON report in the output directory.

    python models/vision/train_capture.py
"""

import argparse
import hashlib
import json
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
RUST_OUT = ROOT / "crates/scanner-quality/src/page_model.rs"

# Preview frame size before the Rust downscale to a longest side of 128 pixels.
FRAME = (480, 640)
FACTOR = 5
EDGE_LEVEL = 48
PLATEAU = 32
DARK = 64
GRID = 4
HIDDEN = 8

FEATURES = [
    "mean",
    "std",
    "range",
    "white",
    "plateau",
    "dark",
    "gradient",
    "edges",
    "inkEdges",
    "edgeSpread",
    "denseCells",
]


# ---------------------------------------------------------------- features


def downscale(frame):
    """Integer block mean with floor division, as `downscale_gray` in Rust."""
    h, w = frame.shape
    f = max(-(-max(h, w) // 128), 1)
    oh, ow = h // f, w // f
    block = frame[: oh * f, : ow * f].astype(np.uint32)
    return (block.reshape(oh, f, ow, f).sum((1, 3)) // (f * f)).astype(np.uint8)


def percentile(hist, n, q):
    cum = np.cumsum(hist)
    return int(np.argmax(cum * 100 >= q * n))


def features(g):
    """Return the 11 features of a gray thumbnail as float64."""
    g = g.astype(np.int64)
    h, w = g.shape
    n = h * w
    hist = np.bincount(g.ravel(), minlength=256)
    p5, p95 = percentile(hist, n, 5), percentile(hist, n, 95)
    mean = g.sum() / n
    std = np.sqrt(((g - mean) ** 2).sum() / n)
    plateau = np.count_nonzero(g + PLATEAU >= p95) / n
    dark = np.count_nonzero(g + DARK < p95) / n

    a = g[:-1, :-1]
    right, down = g[:-1, 1:], g[1:, :-1]
    m = np.abs(right - a) + np.abs(down - a)
    nm = m.size
    edge = m >= EDGE_LEVEL
    edges = np.count_nonzero(edge)
    top = np.maximum(np.maximum(a, right), down)
    ink = np.count_nonzero(edge & (top + PLATEAU >= p95))

    ys, xs = np.mgrid[0 : h - 1, 0 : w - 1]
    cell = (ys * GRID // (h - 1)) * GRID + xs * GRID // (w - 1)
    counts = np.bincount(cell.ravel(), minlength=GRID * GRID)
    hits = np.bincount(cell.ravel(), weights=edge.ravel(), minlength=GRID * GRID)
    density = np.where(counts > 0, hits / np.maximum(counts, 1), 0.0)
    return np.array(
        [
            mean / 255,
            std / 255,
            (p95 - p5) / 255,
            p95 / 255,
            plateau,
            dark,
            m.sum() / nm / 255,
            edges / nm,
            ink / max(edges, 1),
            np.count_nonzero((counts > 0) & (density >= 0.02)) / (GRID * GRID),
            np.count_nonzero((counts > 0) & (density >= 0.25)) / (GRID * GRID),
        ]
    )


# ---------------------------------------------------------------- drawing


def box_blur(img, radius):
    if radius < 1:
        return img
    k = 2 * radius + 1
    for axis in (0, 1):
        pad = [(0, 0), (0, 0)]
        pad[axis] = (radius + 1, radius)
        c = np.cumsum(np.pad(img, pad, mode="edge"), axis=axis)
        img = (
            np.take(c, range(k, c.shape[axis]), axis)
            - np.take(c, range(c.shape[axis] - k), axis)
        ) / k
    return img


def blur(img, sigma):
    """Approximate a Gaussian blur with three box passes."""
    radius = round(sigma * 0.9)
    for _ in range(3):
        img = box_blur(img, radius)
    return img


def smooth_noise(rng, shape, octaves, amplitude):
    h, w = shape
    out = np.zeros(shape)
    for o in range(octaves):
        cells = 2 ** (o + 2)
        grid = rng.normal(0, 1, (cells + 1, cells + 1))
        ys = np.linspace(0, cells, h)
        xs = np.linspace(0, cells, w)
        y0, x0 = ys.astype(int).clip(0, cells - 1), xs.astype(int).clip(0, cells - 1)
        fy, fx = (ys - y0)[:, None], (xs - x0)[None, :]
        g00 = grid[y0][:, x0]
        g01 = grid[y0][:, x0 + 1]
        g10 = grid[y0 + 1][:, x0]
        g11 = grid[y0 + 1][:, x0 + 1]
        top = g00 * (1 - fx) + g01 * fx
        bottom = g10 * (1 - fx) + g11 * fx
        out += (top * (1 - fy) + bottom * fy) * amplitude / (1.6**o)
    return out


def plain(rng, shape):
    h, w = shape
    level = rng.uniform(25, 235)
    ys, xs = np.mgrid[0:h, 0:w]
    tilt = rng.uniform(-40, 40) * xs / w + rng.uniform(-40, 40) * ys / h
    return level + tilt + smooth_noise(rng, shape, 2, rng.uniform(0, 8))


def wood(rng, shape):
    h, w = shape
    ys, xs = np.mgrid[0:h, 0:w]
    angle = rng.uniform(0, np.pi)
    t = xs * np.cos(angle) + ys * np.sin(angle)
    warp = smooth_noise(rng, shape, 3, rng.uniform(5, 25))
    period = rng.uniform(6, 30)
    base = rng.uniform(50, 180)
    return base + rng.uniform(10, 45) * np.sin((t + warp) * 2 * np.pi / period)


def clutter(rng, shape):
    """Random shapes, lines, texture and checkers at many contrasts."""
    h, w = shape
    img = plain(rng, shape)
    ys, xs = np.mgrid[0:h, 0:w]
    for _ in range(rng.integers(15, 70)):
        kind = rng.integers(0, 4)
        level = rng.uniform(0, 255)
        cy, cx = rng.uniform(0, h), rng.uniform(0, w)
        sy, sx = rng.uniform(4, h / 3), rng.uniform(4, w / 3)
        if kind == 0:
            mask = (np.abs(ys - cy) < sy) & (np.abs(xs - cx) < sx)
        elif kind == 1:
            mask = ((ys - cy) / sy) ** 2 + ((xs - cx) / sx) ** 2 < 1
        elif kind == 2:
            angle = rng.uniform(0, np.pi)
            d = np.abs((xs - cx) * np.sin(angle) - (ys - cy) * np.cos(angle))
            mask = d < rng.uniform(1, 5)
        else:
            cell = rng.integers(3, 14)
            check = ((ys // cell + xs // cell) % 2).astype(bool)
            mask = check & (np.abs(ys - cy) < sy) & (np.abs(xs - cx) < sx)
        img = np.where(mask, level, img)
    if rng.random() < 0.6:
        img = img + rng.normal(0, rng.uniform(5, 40), shape)
    if rng.random() < 0.5:
        img = img + smooth_noise(rng, shape, 6, rng.uniform(20, 70))
    return img


def foliage(rng, shape):
    """High-frequency natural texture such as plants, fabric or gravel."""
    base = rng.uniform(40, 170)
    img = base + smooth_noise(rng, shape, 7, rng.uniform(40, 90))
    return blur(img + rng.normal(0, rng.uniform(10, 35), shape), rng.uniform(0, 1.5))


def page_content(rng, ph, pw, paper, ink_level, density):
    """A sheet with text bars, rules and an optional picture block."""
    page = np.full((ph, pw), paper, dtype=float)
    if density == 0:
        return page
    margin = int(pw * rng.uniform(0.05, 0.14))
    size = rng.uniform(5, 16) * pw / 400
    line = size * rng.uniform(1.4, 2.4)
    columns = 1 if rng.random() < 0.7 else 2
    col_w = (pw - 2 * margin) / columns
    y = margin + rng.uniform(0, 2 * line)
    while y + size < ph - margin:
        if rng.random() < 0.08 * density:
            y += line * rng.uniform(1, 3)
            continue
        if rng.random() < 0.05:
            # Picture or table block.
            bh = int(rng.uniform(4, 10) * line)
            y1 = int(min(y + bh, ph - margin))
            if rng.random() < 0.5:
                page[int(y) : y1, margin : pw - margin] = rng.uniform(40, paper)
            else:
                for gy in range(int(y), y1, int(max(line, 3))):
                    page[gy : gy + 2, margin : pw - margin] = ink_level
                for gx in range(margin, pw - margin, int(pw / rng.integers(3, 7))):
                    page[int(y) : y1, gx : gx + 2] = ink_level
            y = y1 + line
            continue
        for c in range(columns):
            x = margin + c * col_w
            end = x + col_w * rng.uniform(0.55, 0.97)
            while x < end:
                word = size * rng.uniform(1.5, 6)
                x1 = min(x + word, end)
                page[int(y) : int(y + size), int(x) : int(x1)] = ink_level
                # Letter gaps keep the bars from becoming solid.
                if size > 4:
                    for gx in np.arange(x, x1, size * 0.6)[1::2]:
                        page[int(y) : int(y + size), int(gx) : int(gx + 1)] = paper
                x = x1 + size * rng.uniform(0.5, 1.2)
        y += line
    return page


def place(rng, canvas, page, cover):
    """Draw `page` rotated and scaled so its area is about `cover` of the frame."""
    h, w = canvas.shape
    ph, pw = page.shape
    scale = np.sqrt(cover * h * w / (ph * pw))
    angle = rng.uniform(-0.3, 0.3)
    cy = h / 2 + rng.uniform(-0.25, 0.25) * h
    cx = w / 2 + rng.uniform(-0.25, 0.25) * w
    ys, xs = np.mgrid[0:h, 0:w]
    dy, dx = ys - cy, xs - cx
    # Slight perspective: scale varies along one axis.
    persp = 1 + rng.uniform(-0.15, 0.15) * dy / h
    u = (dx * np.cos(angle) + dy * np.sin(angle)) / (scale * persp) + pw / 2
    v = (-dx * np.sin(angle) + dy * np.cos(angle)) / (scale * persp) + ph / 2
    inside = (u >= 0) & (u < pw) & (v >= 0) & (v < ph)
    sampled = page[v.clip(0, ph - 1).astype(int), u.clip(0, pw - 1).astype(int)]
    shadow = blur(inside.astype(float), 6) * rng.uniform(0, 25)
    return np.where(inside, sampled, canvas - shadow), inside.mean()


def light(rng, img):
    h, w = img.shape
    ys, xs = np.mgrid[0:h, 0:w]
    gain = rng.uniform(0.75, 1.1)
    falloff = 1 - rng.uniform(0, 0.3) * (
        ((xs - rng.uniform(0, w)) / w) ** 2 + ((ys - rng.uniform(0, h)) / h) ** 2
    )
    return img * gain * falloff


def finish(rng, img, sigma=None, noise=None):
    img = blur(img, rng.uniform(0, 1.2) if sigma is None else sigma)
    img = img + rng.normal(0, rng.uniform(1, 6) if noise is None else noise, img.shape)
    return np.clip(np.round(img), 0, 255).astype(np.uint8)


def background(rng, shape):
    pick = rng.random()
    if pick < 0.4:
        return plain(rng, shape)
    if pick < 0.7:
        return wood(rng, shape)
    return clutter(rng, shape)


def readable_page(rng, shape, cover):
    paper = rng.uniform(165, 250)
    ink = paper * rng.uniform(0.05, 0.45)
    ph = int(rng.uniform(500, 900))
    pw = int(ph * rng.uniform(0.35, 0.85)) if rng.random() < 0.2 else int(ph / 1.41)
    page = page_content(rng, ph, pw, paper, ink, rng.uniform(0.3, 1))
    img, _ = place(rng, background(rng, shape), page, cover)
    return light(rng, img)


def sample(rng, kind, frame):
    """Draw one example. Returns (image, label, kind)."""
    shape = frame
    if kind == "page":
        img = readable_page(rng, shape, rng.uniform(0.35, 0.85))
        return finish(rng, img), 1
    if kind == "partial":
        # The page extends beyond the frame, so no outline is visible.
        img = readable_page(rng, shape, rng.uniform(1.2, 3.0))
        return finish(rng, img), 1
    if kind == "blank":
        pick = rng.random()
        if pick < 0.4:
            img = plain(rng, shape)
        else:
            paper = rng.uniform(150, 250)
            sheet = page_content(rng, 700, 495, paper, 0, 0)
            img, _ = place(rng, plain(rng, shape), sheet, rng.uniform(0.4, 3.0))
            img = light(rng, img)
        return finish(rng, img), 0
    if kind == "busy":
        img = clutter(rng, shape) if rng.random() < 0.6 else foliage(rng, shape)
        if rng.random() < 0.3:
            img = wood(rng, shape)
        if rng.random() < 0.3:
            # A small page in a busy scene is not a usable full frame.
            page = page_content(rng, 700, 495, rng.uniform(170, 250), 40, 1)
            img, _ = place(rng, img, page, rng.uniform(0.03, 0.12))
        return finish(rng, img), 0
    if kind == "unreadable":
        img = readable_page(rng, shape, rng.uniform(0.5, 2.5))
        pick = rng.random()
        if pick < 0.6:
            return finish(rng, img, sigma=rng.uniform(5, 10)), 0
        if pick < 0.8:
            return finish(
                rng, img * rng.uniform(0.05, 0.15), noise=rng.uniform(1, 4)
            ), 0
        return finish(rng, 128 + (img - 128) * rng.uniform(0.05, 0.12)), 0
    raise ValueError(kind)


KINDS = {
    "page": 0.25,
    "partial": 0.25,
    "blank": 0.17,
    "busy": 0.2,
    "unreadable": 0.13,
}


def dataset(seed, count):
    rng = np.random.default_rng(seed)
    names = list(KINDS)
    probs = np.array([KINDS[k] for k in names])
    xs, ys, kinds = [], [], []
    for _ in range(count):
        kind = names[rng.choice(len(names), p=probs)]
        frame = FRAME if rng.random() < 0.6 else FRAME[::-1]
        img, label = sample(rng, kind, frame)
        xs.append(features(downscale(img)))
        ys.append(label)
        kinds.append(kind)
    return np.array(xs), np.array(ys, dtype=float), np.array(kinds)


# ---------------------------------------------------------------- model


def forward(params, z):
    w1, b1, w2, b2 = params
    hidden = np.tanh(z @ w1 + b1)
    return hidden, hidden @ w2 + b2


def train(x, y, seed, steps, l2=1e-3, lr=0.03):
    rng = np.random.default_rng(seed)
    mu = x.mean(0)
    sigma = x.std(0) + 1e-6
    z = (x - mu) / sigma
    n, d = z.shape
    params = [
        rng.normal(0, 1 / np.sqrt(d), (d, HIDDEN)),
        np.zeros(HIDDEN),
        rng.normal(0, 1 / np.sqrt(HIDDEN), HIDDEN),
        np.zeros(()),
    ]
    m = [np.zeros_like(p) for p in params]
    v = [np.zeros_like(p) for p in params]
    for step in range(1, steps + 1):
        hidden, logit = forward(params, z)
        p = 1 / (1 + np.exp(-logit))
        g = (p - y) / n
        gw2 = hidden.T @ g + l2 * params[2]
        gb2 = g.sum()
        gh = np.outer(g, params[2]) * (1 - hidden**2)
        gw1 = z.T @ gh + l2 * params[0]
        gb1 = gh.sum(0)
        for i, grad in enumerate([gw1, gb1, gw2, gb2]):
            m[i] = 0.9 * m[i] + 0.1 * grad
            v[i] = 0.999 * v[i] + 0.001 * grad**2
            mh = m[i] / (1 - 0.9**step)
            vh = v[i] / (1 - 0.999**step)
            params[i] = params[i] - lr * mh / (np.sqrt(vh) + 1e-8)
    # Round to the f32 values that Rust embeds.
    f32 = [np.asarray(p, dtype=np.float32).astype(np.float64) for p in params]
    return np.float32(mu).astype(np.float64), np.float32(sigma).astype(np.float64), f32


def predict(model, x):
    mu, sigma, params = model
    _, logit = forward(params, (x - mu) / sigma)
    return 1 / (1 + np.exp(-logit))


def evaluate(model, x, y, kinds, threshold):
    p = predict(model, x)
    hit = p >= threshold
    report = {
        "accuracy": float(((hit) == (y > 0.5)).mean()),
        "precision": float((hit & (y > 0.5)).sum() / max(hit.sum(), 1)),
        "recall": float((hit & (y > 0.5)).sum() / max((y > 0.5).sum(), 1)),
        "byKind": {},
    }
    for k in KINDS:
        sel = kinds == k
        if sel.any():
            report["byKind"][k] = {
                "count": int(sel.sum()),
                "acceptedRate": float(hit[sel].mean()),
            }
    return report


# ---------------------------------------------------------------- export


def parity_images():
    """Deterministic thumbnails that the Rust tests rebuild from the same formula."""
    ys, xs = np.mgrid[0:96, 0:128]
    texture = (xs * 37 + ys * 91 + (xs * ys) % 23 * 11) % 256
    text = np.where(
        (ys % 8 < 2) & ((xs // 6) % 5 != 0) & (xs > 10) & (xs < 118), 40, 230
    )
    return {"TEXTURE": texture.astype(np.uint8), "TEXT": text.astype(np.uint8)}


def rust_array(values):
    """Shortest literals that round-trip as f32."""
    text = (
        np.format_float_scientific(np.float32(v), unique=True, trim="0") for v in values
    )
    return ", ".join(f"{t}_f32" for t in text)


def write_rust(model, path, meta, threshold):
    mu, sigma, (w1, b1, w2, b2) = model
    lines = [
        "//! Weights of the page classifier. Generated by `models/vision/train_capture.py`.",
        "//! Do not edit by hand; run the script again.",
        '#![allow(clippy::unreadable_literal, reason = "generated weights")]',
        "",
        f"// Seed {meta['seed']}, {meta['trainCount']} synthetic examples, {meta['steps']} steps.",
        f"// Held-out accuracy {meta['test']['accuracy']:.4f} at threshold {threshold}.",
        "",
        "/// Number of input features.",
        f"pub const FEATURES: usize = {len(FEATURES)};",
        "/// Number of hidden units.",
        f"pub const HIDDEN: usize = {HIDDEN};",
        "/// Feature means used for standardization.",
        f"pub const MEAN: [f32; FEATURES] = [{rust_array(mu)}];",
        "/// Feature scales used for standardization.",
        f"pub const SCALE: [f32; FEATURES] = [{rust_array(sigma)}];",
        "/// Input weights, one row of hidden weights per feature.",
        "pub const W1: [[f32; HIDDEN]; FEATURES] = [",
    ]
    lines += [f"    [{rust_array(row)}]," for row in w1]
    lines += [
        "];",
        "/// Hidden biases.",
        f"pub const B1: [f32; HIDDEN] = [{rust_array(b1)}];",
        "/// Output weights.",
        f"pub const W2: [f32; HIDDEN] = [{rust_array(w2)}];",
        "/// Output bias.",
        f"pub const B2: f32 = {rust_array([b2])};",
    ]
    for name, img in parity_images().items():
        f = features(img)
        p = predict(model, f[None, :])[0]
        lines += [
            "",
            f"/// Features that the Python script computed for the `{name.lower()}` parity image.",
            "#[cfg(test)]",
            f"pub const PARITY_{name}_FEATURES: [f32; FEATURES] = [{rust_array(f)}];",
            f"/// Page score for the `{name.lower()}` parity image.",
            "#[cfg(test)]",
            f"pub const PARITY_{name}_SCORE: f32 = {rust_array([p])};",
        ]
    path.write_text("\n".join(lines) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--seed", type=int, default=20261219)
    parser.add_argument("--train", type=int, default=3000)
    parser.add_argument("--test", type=int, default=1200)
    parser.add_argument("--steps", type=int, default=2500)
    parser.add_argument("--threshold", type=float, default=0.8)
    parser.add_argument("--output", type=Path, default=ROOT / "models/vision/output")
    parser.add_argument("--rust", type=Path, default=RUST_OUT)
    args = parser.parse_args()

    x, y, kinds = dataset(args.seed, args.train)
    tx, ty, tkinds = dataset(args.seed + 1, args.test)
    model = train(x, y, args.seed, args.steps)
    meta = {
        "seed": args.seed,
        "trainCount": args.train,
        "testCount": args.test,
        "steps": args.steps,
        "threshold": args.threshold,
        "features": FEATURES,
        "hidden": HIDDEN,
        "train": evaluate(model, x, y, kinds, args.threshold),
        "test": evaluate(model, tx, ty, tkinds, args.threshold),
    }
    args.output.mkdir(parents=True, exist_ok=True)
    write_rust(model, args.rust, meta, args.threshold)
    meta["rustSha256"] = hashlib.sha256(args.rust.read_bytes()).hexdigest()
    (args.output / "capture.json").write_text(json.dumps(meta, indent=2) + "\n")
    print(json.dumps({k: meta[k] for k in ("test", "rustSha256")}, indent=2))


if __name__ == "__main__":
    main()
