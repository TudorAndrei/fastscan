"""Generate paired scanner training samples from geometry, ink and illumination."""

import torch
from torch.nn import functional as F

SIDE = 96
CLASSES = ("empty", "page", "receipt", "book", "card", "form", "board", "badge")
DEFECTS = ("blur", "glare", "low_light", "shadow")
axis = torch.linspace(-1, 1, SIDE)
Y, X = torch.meshgrid(axis, axis, indexing="ij")
X, Y = X[None, None], Y[None, None]


def uniform(n, low=0.0, high=1.0, channels=1):
    return torch.rand(n, channels, 1, 1) * (high - low) + low


def paper(n):
    """Random lines with gaps, margins and irregular lengths in page coordinates."""
    rows = torch.randint(0, 2, (n, 1, 20, 1)).float()
    ink = (torch.rand(n, 1, 20, 44) < 0.77) * rows
    ink = ink * (torch.linspace(0, 1, 44) < torch.rand(n, 1, 20, 1) * 0.6 + 0.4)
    ink = F.interpolate(ink, (SIDE, SIDE), mode="nearest")
    lines = (torch.arange(SIDE) % 5 < 2)[:, None]
    return uniform(n, 0.8, 1, 3) - ink * lines * uniform(n, 0.38, 0.75)


def sample(image, u, v):
    grid = torch.stack((u[:, 0], v[:, 0]), dim=-1)
    return F.grid_sample(image, grid, padding_mode="border", align_corners=True)


def lighting(n):
    # A smooth penumbra, with random orientation and strength.
    angle = uniform(n, 0, 6.283)
    edge = X * angle.cos() + Y * angle.sin() + uniform(n, -0.5, 0.5)
    return uniform(n, 0.25, 0.62) * torch.sigmoid(edge * uniform(n, 4, 24))


def scene(n):
    kind = torch.randint(len(CLASSES), (n,))
    code = kind.view(-1, 1, 1, 1)
    aspect = torch.tensor([1, 0.75, 0.37, 1.48, 1.75, 0.82, 1.36, 1.6])[code]
    size = uniform(n, 0.37, 0.96)
    u = X - uniform(n, -0.18, 0.18)
    v = Y - uniform(n, -0.18, 0.18)
    angle = uniform(n, -0.38, 0.38)
    u, v = u * angle.cos() + v * angle.sin(), v * angle.cos() - u * angle.sin()
    u = u / (size * aspect.clamp(max=1) * (1 + v * uniform(n, -0.24, 0.24)))
    v = v / (size / aspect.clamp(min=1))
    inside = (u.abs() <= 1) & (v.abs() <= 1) & (code != 0)
    right = (code == 3) & (u > 0)
    labels = (inside.long() + (inside & right).long()).squeeze(1)
    margin = (u.abs() < 0.9) & (v.abs() < 0.9)
    page = sample(paper(n), u, v)
    page = torch.where(margin, page, 0.91)
    page = torch.where((code == 3) & (u.abs() < 0.045), page * 0.6, page)
    rules = ((u * 4).remainder(1) < 0.07) | ((v * 8).remainder(1) < 0.12)
    page = torch.where((code == 5) & rules & margin, 0.23, page)
    page = torch.where((code == 7) & (u < -0.3) & margin, uniform(n, 0.1, 0.6, 3), page)
    page = torch.where((code == 6) & ~margin, 0.13, page)
    desk = uniform(n, 0.06, 0.84, 3) + X * uniform(n, -0.09, 0.09)
    clutter = (X - uniform(n, -1, 1)).abs() < uniform(n, 0.03, 0.27)
    desk = torch.where(clutter & (Y > uniform(n, -1, 1)), uniform(n, 0, 0.94, 3), desk)
    image = torch.where(inside, page, desk)
    blur, glare, dark, shadow = (uniform(n) < 0.28 for _ in DEFECTS)
    image = image * (1 - shadow * lighting(n)) * (1 - dark * 0.68)
    spot = (X - uniform(n, -0.25, 0.25)).square() + (
        Y - uniform(n, -0.25, 0.25)
    ).square()
    image = torch.where(glare & (spot < uniform(n, 0.01, 0.08)), 1.0, image)
    image = torch.where(
        blur, F.avg_pool2d(image, 5, 1, 2, count_include_pad=False), image
    )
    defects = torch.cat((blur, glare, dark, shadow), 1).flatten(1).float()
    return (image + torch.randn_like(image) * 0.018).clamp(0, 1), labels, kind, defects


def corrections(n):
    """Create distorted crops and their exact inverse sampling maps."""
    page = paper(n)
    dx, dy = uniform(n, -0.055, 0.055), uniform(n, -0.14, 0.14)
    # Forward shear in x followed by a bend in y. Undo in reverse order.
    bend_x = X + dx * (1 - Y.square())
    bend_y = Y + dy * (1 - bend_x.square())
    src_y = Y - dy * (1 - X.square())
    src_x = X - dx * (1 - src_y.square())
    clean = sample(page, src_x, src_y)
    shade = lighting(n) * (uniform(n) < 0.8)
    mask = ((X - uniform(n, -0.9, 0.9)).abs() < uniform(n, 0.05, 0.24)) & (
        (Y - uniform(n, -0.9, 0.9)).abs() < uniform(n, 0.05, 0.3)
    )
    mask = mask & (uniform(n) < 0.8)
    photo = torch.where(mask, uniform(n, 0.05, 0.72, 3), clean * (1 - shade))
    flow = torch.cat((bend_x - X, bend_y - Y), 1)
    return torch.cat((photo, mask.float()), 1), shade, flow, clean


def pair(n):
    """Two approximately aligned page views, with independent exposure and camera motion."""
    first = paper(n).mean(1, keepdim=True)
    changed = uniform(n) < 0.5
    other = torch.where(changed, paper(n).mean(1, keepdim=True), first)
    other = sample(other, X + uniform(n, -0.04, 0.04), Y + uniform(n, -0.04, 0.04))
    other = other * uniform(n, 0.7, 1.1) * (1 - lighting(n) * 0.4)
    return torch.cat((first, other.clamp(0, 1)), 1), changed.float().flatten()
