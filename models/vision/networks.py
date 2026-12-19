"""Small CPU trainable vision networks. All outputs have explicit named targets."""

import torch
from examples import CLASSES, DEFECTS
from torch import nn
from torch.nn import functional as F


def block(inputs, outputs, stride=1):
    return nn.Sequential(
        nn.Conv2d(inputs, outputs, 3, stride, 1, bias=False),
        nn.BatchNorm2d(outputs),
        nn.ReLU(),
    )


class Encoder(nn.Module):
    def __init__(self, channels):
        super().__init__()
        self.local = nn.Sequential(block(channels, 12, 2), block(12, 12))
        self.middle = nn.Sequential(block(12, 20, 2), block(20, 20))
        self.context = nn.Sequential(block(20, 32, 2), block(32, 32), block(32, 32))

    def forward(self, image):
        local = self.local(image)
        middle = self.middle(local)
        return local, middle, self.context(middle)


def up(x):
    return F.interpolate(x, scale_factor=2, mode="bilinear", align_corners=False)


class Decoder(nn.Module):
    def __init__(self, outputs):
        super().__init__()
        self.middle = block(52, 16)
        self.local = nn.Sequential(block(28, 12), nn.Conv2d(12, outputs, 1))

    def forward(self, local, middle, context):
        features = self.middle(torch.cat((middle, up(context)), 1))
        return up(self.local(torch.cat((local, up(features)), 1)))


class Scene(nn.Module):
    outputs = ("regions", "kind", "defects")

    def __init__(self):
        super().__init__()
        self.encode = Encoder(3)
        self.regions = Decoder(3)
        self.summary = nn.Sequential(
            nn.AvgPool2d(4), nn.Flatten(), nn.Linear(288, 64), nn.ReLU()
        )
        # A patch of a right page looks like a patch of a left page. Give the
        # decoder the global layout and position of the patch in the frame.
        self.layout = nn.Linear(64, 32 * 3 * 3)
        self.kind = nn.Linear(64, len(CLASSES))
        self.defects = nn.Linear(64, len(DEFECTS))

    def forward(self, image):
        features = self.encode(image)
        summary = self.summary(features[-1])
        layout = self.layout(summary).reshape(-1, 32, 3, 3)
        context = features[-1] + F.interpolate(
            layout, scale_factor=4, mode="bilinear", align_corners=False
        )
        return (
            self.regions(*features[:2], context),
            self.kind(summary),
            self.defects(summary),
        )


class Restore(nn.Module):
    outputs = ("shade", "flow", "fill")

    def __init__(self):
        super().__init__()
        self.encode = Encoder(4)
        self.photo = Decoder(4)
        self.displacement = nn.Sequential(block(32, 16), nn.Conv2d(16, 2, 1), nn.Tanh())

    def forward(self, image):
        features = self.encode(image)
        photo = self.photo(*features).sigmoid()
        flow = self.displacement(features[-1]) * 0.16
        return photo[:, :1] * 0.65, flow, photo[:, 1:]


class Change(nn.Module):
    outputs = ("changed",)

    def __init__(self):
        super().__init__()
        self.features = nn.Sequential(block(1, 8), nn.MaxPool2d(5, 3, 1))
        self.classify = nn.Sequential(
            block(8, 12, 2),
            block(12, 12, 2),
            nn.AdaptiveAvgPool2d(1),
            nn.Flatten(),
            nn.Linear(12, 1),
        )

    def forward(self, pair):
        first = self.features(pair[:, :1])
        second = self.features(pair[:, 1:])
        return (self.classify((first - second).abs()).flatten(),)
