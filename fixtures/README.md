# Test fixtures

`golden/` holds the expected pages for the visual regression test
(`crates/scanner-testkit/tests/visual.rs`, specification section 16).

Real photos are not in the repository yet (section 16.2). The inputs are
synthetic: `scanner_testkit::synth` renders each scene deterministically, a
printed page with text-like strokes under a perspective transform, with
shadow, glare and sensor noise. Only the outputs are checked in.

Each golden is the 8-bit luma of one scene scanned in one enhancement mode,
named `<scene>-<mode>.png`. A page passes when its SSIM and PSNR against the
golden are above the tolerance of its mode, so small float differences
between platforms do not fail the test.

After an intended change to the pipeline output:

```sh
mise run bless-goldens   # rewrites golden/*.png
git diff --stat fixtures # review the new images before you commit them
```

A failed comparison prints the metrics and writes the actual page to Cargo's
temporary test directory.
