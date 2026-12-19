"""Contract tests for the original training and inference pipeline."""

import tempfile
import unittest
from pathlib import Path

import examples
import numpy as np
import torch
from PIL import Image
from scan import restore, torch_glare
from sequence import PageTurn
from train import TASKS, export


class VisionTests(unittest.TestCase):
    def setUp(self):
        torch.manual_seed(47)
        torch.set_num_threads(2)

    def test_turn_waits_for_stable_frames_and_resets_after_motion(self):
        gate = PageTurn()
        events = [
            gate.observe(i * 200, score, motion)
            for i, (score, motion) in enumerate(
                [
                    (0.01, 0),
                    (0.93, 0.01),
                    (0.96, 0.30),
                    (0.91, 0),
                    (0.6, 0),
                    (0.5, 0),
                    (0.01, 0),
                ]
            )
        ]
        self.assertEqual(events, [False, False, False, False, False, True, False])

    def test_weak_change_needs_a_full_second_without_a_frame_gap(self):
        gate = PageTurn()
        accepted = [
            ms for ms in (0, 300, 1000, 1300, 1600, 2000) if gate.observe(ms, 0.55, 0)
        ]
        self.assertEqual(accepted, [2000])

    def test_reflection_obscures_ink_on_one_quarter_of_the_page(self):
        page = Image.new("L", (96, 96), 205)
        for row in range(0, 96, 4):
            page.paste(40, (0, row, 96, row + 1))
        lit = page.copy()
        lit.paste(255, (0, 0, 48, 48))
        self.assertAlmostEqual(torch_glare(page, lit), 0.25)
        self.assertEqual(torch_glare(page, page), 0)

    def test_training_and_export(self):
        with tempfile.TemporaryDirectory() as output:
            for name, (network, generate, loss_fn) in TASKS.items():
                with self.subTest(name=name):
                    model = network()
                    batch = generate(4)
                    loss = loss_fn(model(batch[0]), batch)
                    loss.backward()
                    for param in model.parameters():
                        self.assertTrue(torch.isfinite(param.grad).all())
                    export(Path(output) / f"{name}.onnx", model.eval(), batch[0][:1])

    def test_only_books_have_a_right_leaf(self):
        _, labels, kind, _ = examples.scene(64)
        books = kind == examples.CLASSES.index("book")
        self.assertTrue(books.any())
        self.assertTrue(torch.equal(books, (labels == 2).flatten(1).any(1)))
        self.assertTrue(torch.equal(kind != 0, (labels > 0).flatten(1).any(1)))

    def test_mask_and_identity_grid_preserve_the_rest_of_the_page(self):
        pixels = np.arange(60, dtype=np.uint8).reshape(4, 5, 3)
        mask = Image.new("L", (5, 4))
        mask.putpixel((1, 2), 255)
        out = restore(
            Image.fromarray(pixels),
            mask,
            torch.zeros(1, 1, 2, 2),
            torch.zeros(1, 2, 2, 2),
            torch.ones(1, 3, 2, 2),
            True,
        )
        pixels[2, 1] = 255
        np.testing.assert_array_equal(np.asarray(out), pixels)

    def test_flow_samples_from_the_source_in_normalized_coordinates(self):
        pixels = np.arange(60, dtype=np.uint8).reshape(4, 5, 3)
        flow = torch.zeros(1, 2, 2, 2)
        flow[:, 0] = 0.5
        out = restore(
            Image.fromarray(pixels),
            Image.new("L", (5, 4)),
            torch.zeros(1, 1, 2, 2),
            flow,
            torch.zeros(1, 3, 2, 2),
            True,
        )
        np.testing.assert_array_equal(np.asarray(out), pixels[:, [1, 2, 3, 4, 4]])


if __name__ == "__main__":
    unittest.main()
