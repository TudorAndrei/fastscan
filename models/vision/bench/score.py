"""Score FastScan capture requests on PUCIT. Each interval can match once."""

import itertools
import json
import sys
from collections import Counter
from pathlib import Path


def score(intervals, events):
    hits = set()
    duplicates = outside = 0
    for frame in events:
        for index, (first, last) in enumerate(intervals):
            if first <= frame <= last:
                duplicates += index in hits
                hits.add(index)
                break
        else:
            outside += 1
    return Counter(
        matched=len(hits),
        missed=len(intervals) - len(hits),
        duplicates=duplicates,
        outside=outside,
    )


def evaluate(folder, results):
    expected = {p.name for p in folder.glob("*.mp4")}
    total = Counter()
    clips = {}
    for line in results:
        run = json.loads(line)
        name = run["file"]
        if name not in expected or name in clips:
            raise ValueError(f"Unknown or duplicate clip: {name}")
        labels = (folder / (Path(name).stem + "-GT.txt")).read_text().splitlines()
        intervals = [
            tuple(map(int, row.split("-"))) for row in labels[1:] if row.strip()
        ]
        length = run["decoded"]
        if (
            not intervals
            or len(intervals) != int(labels[0])
            or any(a > b or a > length for a, b in intervals)
            or any(i[1] >= j[0] for i, j in itertools.pairwise(intervals))
            or any(frame < 1 or frame > length for frame in run["captures"])
            or sum(run["decisions"].values()) != run["analyzed"]
            or run["decisions"].get("capture", 0) != len(run["captures"])
        ):
            raise ValueError(f"Invalid frame or interval count for {name}")
        clips[name] = score(intervals, run["captures"])
        total.update(clips[name])
        total.update(decoded=length, analyzed=run["analyzed"])
    if not clips or expected != clips.keys():
        raise ValueError(
            f"Missing replay results for {sorted(expected - clips.keys())}"
        )
    hit = total["matched"]
    extra = total["duplicates"] + total["outside"]
    return {
        "totals": total,
        "precision": hit / max(1, hit + extra),
        "recall": hit / (hit + total["missed"]),
        "f1": 2 * hit / (2 * hit + extra + total["missed"]),
        "clips": clips,
    }


if __name__ == "__main__":
    print(json.dumps(evaluate(Path(sys.argv[1]), sys.stdin), indent=2))
