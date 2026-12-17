# fastscan

A local-first document scanner engine in Rust. It turns photos of paper
documents into flat, clean page images and PDFs, natively or in the browser
through WebAssembly. No data leaves the device.

The full product specification is in
[docs/specifications/technical-specification.md](docs/specifications/technical-specification.md).

## Status

Implemented (Rust engine, spec phases 0–1 and PDF export):

| Crate              | What it does                                                                 |
| ------------------ | ---------------------------------------------------------------------------- |
| `scanner-core`     | Validated image buffers and borrowed views, geometry types, errors, limits   |
| `scanner-geometry` | Homography (normalised DLT), bilinear/bicubic rectification, page aspects, rotation |
| `scanner-vision`   | Canny + Otsu contour detection, Douglas–Peucker, line-fit corner refinement, EMA smoothing |
| `scanner-quality`  | Laplacian sharpness, glare, exposure; auto-capture state machine             |
| `scanner-enhance`  | Illumination correction, auto contrast, white balance, Sauvola, unsharp mask, median |
| `scanner-codecs`   | Bounded JPEG/PNG/WebP decode with EXIF orientation; JPEG/PNG/WebP encode     |
| `scanner-ocr`      | Backend-agnostic OCR trait, result types, cancellation token (no backend yet) |
| `scanner-pdf`      | Multi-page PDF; JPEG pass-through, lossless Flate, paper sizes, margins, metadata |
| `scanner-engine`   | Pipeline facade: detect → rectify → rotate → enhance → export                |
| `scanner-wasm`     | `wasm-bindgen` interface for the browser (only crate with browser bindings)  |
| `scanner-cli`      | `fastscan` command-line tool                                                 |

Not implemented yet: the React PWA, the TypeScript SDK and workers, an OCR
backend (`ocrs`), the searchable PDF text layer, CLAHE, and full-resolution
corner refinement.

## Setup

All toolchains are pinned in `mise.toml` (Rust, the `wasm32-unknown-unknown`
target, clippy, rustfmt, cargo-nextest, cargo-deny, wasm-bindgen-cli):

```sh
mise install
mise run ci          # fmt check, strict clippy (native + wasm32), tests, docs, cargo-deny
mise run build-wasm  # writes packages/scanner-wasm-pkg/
```

## CLI

```sh
cargo run --release -p scanner-cli -- detect photo.jpg
cargo run --release -p scanner-cli -- scan photo.jpg -o page.jpg --mode auto
cargo run --release -p scanner-cli -- scan photo.jpg -o page.png --mode bw --aspect a4
cargo run --release -p scanner-cli -- pdf p1.jpg p2.jpg -o doc.pdf --paper a4 --margin 36
```

## Browser

```js
import init, { Scanner } from "./scanner-wasm-pkg/scanner_wasm.js";

await init();
const scanner = new Scanner(); // or new Scanner({ detection: { analysisSize: 480 } })

// Live loop, per video frame (RGBA from a canvas):
const { candidates, corners, quality, decision } =
  scanner.analyzeFrame(width, height, imageData.data, performance.now());
if (decision.type === "capture") { /* take the full-resolution photo */ }

// Process the captured photo:
const photo = scanner.decode(jpegBytes);
const result = scanner.scan(photo, { enhancement: { mode: "auto" } });
const page = result.takeImage();
const jpeg = scanner.encode(page, { type: "jpeg", quality: 85 });
const pdf = scanner.generatePdf([jpeg], { pageSize: { type: "a4" }, marginPt: 36 });
```

Run the module in a Web Worker; every call is synchronous.

## Benchmarks

`cargo bench -p scanner-engine` on synthetic input, native release build,
one thread (Apple Silicon). WASM timings are not measured yet.

| Operation                  | Measured | Spec target |
| -------------------------- | -------- | ----------- |
| Detection, 640 × 480       | 11.6 ms  | < 33 ms     |
| Quality, 640 × 480         | 1.1 ms   | < 15 ms     |
| Rectification, 12 MP       | 118 ms   | < 500 ms    |
| Auto enhancement, 12 MP    | 236 ms   | < 750 ms    |

The release WASM module is 903 KB, 332 KB gzip (target: under 2 MB compressed).
