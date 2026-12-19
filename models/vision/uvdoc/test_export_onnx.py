"""Parity tests for export_onnx.py.

Needs torch, onnx and onnxruntime, and UVDOC_SOURCE set to a verified UVDoc
checkout. Set UVDOC_IMAGES to a directory of UVDoc benchmark images to also
compare on real photos.

    UVDOC_SOURCE=/path/to/UVDoc UVDOC_IMAGES=/path/to/UVDoc_benchmark/img \
        python -I -m unittest models/vision/uvdoc/test_export_onnx.py
"""

import importlib.util
import os
import sys
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

HAVE_DEPS = all(importlib.util.find_spec(m) for m in ("torch", "onnx", "onnxruntime"))


@unittest.skipUnless(
    HAVE_DEPS and os.environ.get("UVDOC_SOURCE"),
    "needs onnx, onnxruntime and UVDOC_SOURCE",
)
class ExportParityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import export_onnx

        cls.ex = export_onnx
        source = Path(os.environ["UVDOC_SOURCE"])
        export_onnx.verify_source(source)
        cls.model = export_onnx.load_model(source)
        cls.onnx_bytes = export_onnx.export_bytes(cls.model)
        cls.session = export_onnx.ort_session(cls.onnx_bytes)

    def assert_parity(self, x: np.ndarray):
        ref = self.ex.torch_grid(self.model, x)
        out = self.session.run([self.ex.OUTPUT_NAME], {self.ex.INPUT_NAME: x})[0]
        self.assertEqual(out.shape, self.ex.OUTPUT_SHAPE)
        np.testing.assert_allclose(out, ref, rtol=0, atol=self.ex.PARITY_ATOL)

    def test_graph_has_fixed_io_and_only_standard_folded_ops(self):
        info = self.ex.describe(self.onnx_bytes)
        self.assertEqual(info["inputs"], {"image": [1, 3, 712, 488]})
        self.assertEqual(info["outputs"], {"grid": [1, 2, 45, 31]})
        self.assertEqual(info["node_domains"], ["ai.onnx"])
        self.assertLessEqual(set(info["operators"]), self.ex.ALLOWED_OPS)

    def test_export_is_byte_identical(self):
        self.assertEqual(self.ex.export_bytes(self.model), self.onnx_bytes)

    def test_matches_pytorch_on_random_input(self):
        rng = np.random.default_rng(0)
        self.assert_parity(rng.random(self.ex.INPUT_SHAPE, dtype=np.float32))

    @unittest.skipUnless(
        os.environ.get("UVDOC_IMAGES"), "set UVDOC_IMAGES for real-photo parity"
    )
    def test_matches_pytorch_on_benchmark_photos(self):
        images = sorted(Path(os.environ["UVDOC_IMAGES"]).glob("*.png"))[:3]
        self.assertTrue(images)
        for path in images:
            with self.subTest(image=path.name):
                x = self.ex.preprocess(path)
                self.assertEqual(x.dtype, np.float32)
                self.assertGreaterEqual(x.min(), 0.0)
                self.assertLessEqual(x.max(), 1.0)
                self.assert_parity(x)


if __name__ == "__main__":
    unittest.main()
