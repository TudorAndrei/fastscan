import os
import sys
import unittest
from pathlib import Path

import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import metrics  # noqa: E402


def textured(h: int = 240, w: int = 180, seed: int = 0) -> np.ndarray:
    rng = np.random.default_rng(seed)
    base = rng.integers(0, 256, size=(h // 8 + 1, w // 8 + 1, 3)).astype(np.uint8)
    return np.kron(base, np.ones((8, 8, 1), dtype=np.uint8))[:h, :w]


class MetricTests(unittest.TestCase):
    def test_identical_images_score_one(self):
        img = textured()
        grey = metrics.rgb2gray(img)
        self.assertAlmostEqual(metrics.ssim_matlab(grey, grey), 1.0, places=12)
        # The reference is resized by a scale and the prediction to a size,
        # so the two paths differ slightly. The five weights also sum to 1.0001.
        self.assertGreater(metrics.ms_ssim_matlab(img, img), 0.99)

    def test_ms_ssim_falls_with_misalignment(self):
        img = textured()
        shifted = np.roll(img, 6, axis=1)
        noisy = np.clip(img.astype(int) + 4, 0, 255).astype(np.uint8)
        self.assertLess(metrics.ms_ssim_matlab(shifted, img), metrics.ms_ssim_matlab(noisy, img))

    def test_rgb2gray_matches_matlab_weights(self):
        rgb = np.array([[[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]]], dtype=np.uint8)
        np.testing.assert_array_equal(metrics.rgb2gray(rgb), [[76, 150, 29, 255]])

    def test_resize_keeps_constant_and_sizes(self):
        flat = np.full((101, 77), 93, dtype=np.uint8)
        small = metrics.imresize_bicubic(flat, scale=0.37)
        self.assertEqual(small.shape, (int(np.ceil(0.37 * 101)), int(np.ceil(0.37 * 77))))
        self.assertTrue(np.all(small == 93))
        self.assertEqual(metrics.imresize_bicubic(flat, size=(50, 60)).shape, (50, 60))
        grey = metrics.rgb2gray(textured())
        np.testing.assert_array_equal(metrics.imresize_bicubic(grey, scale=1.0), grey)

    def test_pyramid_halves_with_ceiling(self):
        out = metrics.impyramid_reduce(np.full((11, 8), 200, dtype=np.uint8))
        self.assertEqual(out.shape, (6, 4))
        self.assertTrue(np.all(out == 200))

    def test_identity_grid_keeps_image(self):
        img = torch.rand(1, 3, 57, 43)
        out = metrics.bilinear_unwarp(img, metrics.identity_grid(), (43, 57))
        torch.testing.assert_close(out, img, atol=1e-5, rtol=0)

    def test_line_metric_is_zero_without_deformation(self):
        n = metrics.LINE_SIZE
        centres = (np.arange(n) + 0.5) / n
        uv = np.stack(np.meshgrid(centres, centres, indexing="xy"), axis=-1)
        hor, ver = metrics.line_metric(uv, metrics.identity_grid(), n_lines=3)
        self.assertLess(hor, 0.5)
        self.assertLess(ver, 0.5)

    def test_line_metric_detects_a_wrong_grid(self):
        n = metrics.LINE_SIZE
        centres = (np.arange(n) + 0.5) / n
        uv = np.stack(np.meshgrid(centres, centres, indexing="xy"), axis=-1)
        grid = metrics.identity_grid()
        grid[:, 1] += 0.2 * grid[:, 0]  # shear: y depends on x
        hor, _ = metrics.line_metric(uv, grid, n_lines=3)
        self.assertGreater(hor, 10)


@unittest.skipUnless(os.environ.get("UVDOC_SOURCE"), "set UVDOC_SOURCE to a verified UVDoc checkout")
class UpstreamModelTests(unittest.TestCase):
    def test_pinned_weights_load_safely_and_predict_grid(self):
        import evaluate

        source = Path(os.environ["UVDOC_SOURCE"])
        evaluate.verify_source(source)
        model = evaluate.load_model(source)
        grid = evaluate.predict_grid(model, textured(712, 488))
        self.assertEqual(tuple(grid.shape), (1, 2, 45, 31))
        self.assertTrue(torch.isfinite(grid).all())


if __name__ == "__main__":
    unittest.main()
