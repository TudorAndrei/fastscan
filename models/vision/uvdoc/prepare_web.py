"""Build the optional web download from the verified upstream checkpoint."""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import export_onnx
from upstream import UPSTREAM_COMMIT, UPSTREAM_URL, sha256

ROOT = Path(__file__).resolve().parents[3]
PUBLIC = ROOT / "apps/web/public"


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="fastscan-uvdoc-") as work:
        source = Path(work) / "UVDoc"
        if os.environ.get("UVDOC_SOURCE"):
            source = Path(os.environ["UVDOC_SOURCE"]).resolve()
        else:
            subprocess.run(
                ["git", "clone", "--no-checkout", UPSTREAM_URL, str(source)], check=True
            )
            subprocess.run(
                ["git", "-C", str(source), "checkout", "--detach", UPSTREAM_COMMIT],
                check=True,
            )

        # Only the model and its license belong on the download server.
        output = Path(work) / "export"
        export_onnx.main(
            ["--source", str(source), "--images", str(PUBLIC), "--output", str(output)]
        )
        model = output / "uvdoc.onnx"
        report = json.loads((output / "export.json").read_text())["onnx_file"]
        if report["bytes"] != 31_601_376 or sha256(model) != report["sha256"]:
            raise SystemExit("Unexpected UVDoc export")
        target = PUBLIC / "models"
        target.mkdir(exist_ok=True)
        shutil.copyfile(source / "LICENSE", target / "uvdoc-LICENSE.txt")
        shutil.copyfile(model, target / model.name)
        # Batch normalization folding can round differently on different CPUs.
        # Vite embeds this verified export's digest in both the app and its worker.
        (target / "uvdoc.sha256").write_text(report["sha256"] + "\n")


if __name__ == "__main__":
    main()
