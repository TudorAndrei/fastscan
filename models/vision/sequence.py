"""Find new pages in a time-ordered sequence of aligned, rectified page previews."""

import argparse
import json
import math
from dataclasses import dataclass
from pathlib import Path

import onnxruntime as ort
import torch
from scan import read, small


@dataclass
class PageTurn:
    """Compare with the last accepted page and wait for motion to stop."""

    last_ms: int | None = None
    stable_since: int | None = None
    strong: bool = False
    count: int = 0

    def reset(self):
        self.stable_since = None
        self.strong = False
        self.count = 0

    def observe(self, ms, change, motion):
        if not (0 <= change <= 1 and 0 <= motion <= 1):
            raise ValueError("Use finite scores in [0, 1]")
        if self.last_ms is not None:
            if ms <= self.last_ms:
                raise ValueError("Frame times must increase")
            if ms - self.last_ms > 500:
                self.reset()
        self.last_ms = ms
        # Reject the transition itself. A fast hand motion can look like a new page.
        if motion > 0.06 or change <= 0.2:
            self.reset()
            return False
        if not self.strong and change < 0.4:
            self.reset()
            return False
        self.strong |= change >= 0.8
        if self.stable_since is None:
            self.stable_since = ms
        self.count += 1
        elapsed = ms - self.stable_since
        if self.count >= 3 and elapsed >= (400 if self.strong else 1000):
            self.reset()
            return True
        return False


def turns(model, frames, interval):
    session = ort.InferenceSession(str(model), providers=["CPUExecutionProvider"])
    gate = PageTurn()
    reference = previous = small(read(frames[0], "L"))
    for index, path in enumerate(frames[1:], 1):
        current = small(read(path, "L"))
        pair = torch.cat((reference, current), 1)
        logit = session.run(["changed"], {"image": pair.numpy()})[0].item()
        if not math.isfinite(logit):
            raise ValueError("Invalid page change score")
        change = torch.tensor(logit).sigmoid().item()
        motion = (previous - current).abs().mean().item()
        ms = index * interval
        if gate.observe(ms, change, motion):
            reference = current
            yield {"frame": index, "ms": ms, "file": str(path), "score": change}
        previous = current


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", nargs="+", type=Path)
    parser.add_argument("--interval-ms", type=int, required=True)
    parser.add_argument(
        "--model", type=Path, default=Path(__file__).parent / "output/change.onnx"
    )
    args = parser.parse_args()
    if not 0 < args.interval_ms <= 500:
        parser.error("Use a frame interval of 1 to 500 ms")
    print(json.dumps(list(turns(args.model, args.frames, args.interval_ms)), indent=2))
