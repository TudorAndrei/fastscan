# fastscan

A local-first document scanner engine in Rust. It turns photos of paper
documents into flat, clean page images and PDFs, natively or in the browser
through WebAssembly. No data leaves the device.

The full product specification is in
[docs/specifications/technical-specification.md](docs/specifications/technical-specification.md).

## Status

Implemented (spec phases 0–2, OCR and PDF, and curved pages, classification and receipts of
phase 5):

| Crate              | What it does                                                                 |
| ------------------ | ---------------------------------------------------------------------------- |
| `scanner-core`     | Validated image buffers and borrowed views, geometry types, errors, limits   |
| `scanner-geometry` | Homography (normalised DLT), bilinear/bicubic rectification, curved book pages, page aspects, rotation |
| `scanner-vision`   | Canny + Otsu contour detection, Douglas–Peucker, line-fit and full-resolution corner refinement, EMA smoothing |
| `scanner-quality`  | Laplacian sharpness, glare, exposure; auto-capture state machine             |
| `scanner-enhance`  | Illumination correction, auto contrast, CLAHE, white balance, Sauvola, unsharp mask, median |
| `scanner-codecs`   | Bounded JPEG/PNG/WebP decode with EXIF orientation; JPEG/PNG/WebP encode     |
| `scanner-ocr`      | Backend-agnostic OCR trait, result types, cancellation token                  |
| `scanner-ocr-paddle` | OCR backend: PaddleOCR PP-OCRv5 models on the rten runtime                  |
| `scanner-pdf`      | Multi-page PDF; JPEG pass-through, lossless Flate, paper sizes, margins, metadata, OCR text layer, merge, split, AES-256 passwords, PDF/A-2b output (checked with veraPDF) |
| `scanner-extract`  | Rule-based document classification and receipt data extraction from OCR results |
| `scanner-engine`   | Pipeline facade: detect → rectify (flat or curved) → rotate → enhance → export, OCR, classification |
| `scanner-wasm`     | `wasm-bindgen` interface for the browser                                     |
| `scanner-ocr-wasm` | Separate `wasm-bindgen` OCR module for the OCR worker                        |
| `scanner-cli`      | `fastscan` command-line tool                                                 |
| `scanner-testkit`  | Synthetic page photos, image metrics, golden image and memory regression tests |
| `scanner-features` | Gherkin behavior specifications run with cucumber-rs                         |

The web app shows the recognized text of each page (with copy and a highlight of the lines on the
page), searches titles, tags and recognized text without regard to case or diacritics, and adds
the recognized text to exported PDFs as an invisible layer. It classifies documents, reads
receipt fields, organizes documents in folders and tags, exports and imports backups, and can sync
with WebDAV, Google Drive or Dropbox.

The scanner runs in the browser as a multithreaded WASM build when the page is cross-origin
isolated: the service worker adds the COOP and COEP headers, and the first visit reloads once
(spec section 11.2). Else it uses the SIMD128 or the baseline build.

Not implemented yet: handwriting recognition, the Tesseract OCR fallback, and ML document
detection. OCR accuracy is measured
on rendered text only, and tests use synthetic photos; real photos and physical devices are not
tested yet.

The architecture decisions are in [docs/adr/](docs/adr/README.md).

## Setup

All tools are pinned in `mise.toml`: Rust with the `wasm32-unknown-unknown` target, Node, pnpm,
cargo-nextest, cargo-deny, wasm-bindgen-cli, hk and the linters it runs, and
[mr boxington](https://mr-boxington.jdx.dev/) (`mbx`). mise routes `cargo` through mbx,
so builds share one cache across checkouts and worktrees, and `target/` is a link into
that cache. `mise install` also
installs the git hooks.

```sh
mise install
pnpm install
mise run build-wasm  # writes packages/scanner-wasm-pkg/ and scanner-wasm-threads-pkg/
mise run lint        # hk check --all
mise run fmt         # hk fix --all
mise run test        # Rust (nextest, Cucumber) and web (vitest) tests
mise run test-wasm   # scanner-wasm as WebAssembly in Node.js (part of `mise run test`)
mise run test-wasm-threads # the same tests on the threaded build (task-only nightly)
mise run bless-goldens # rewrite the visual regression goldens in fixtures/golden/
mise run fuzz        # cargo-fuzz on the decoder and PDF writer (task-only nightly), see fuzz/
pnpm dev             # web app at http://localhost:5173
```

Checks live in `hk.pkl` and run only as git hooks, never in CI. `pre-commit` lints and
formats staged files, `commit-msg` enforces Conventional Commits, and `pre-push` runs the
slow checks (Clippy for native and wasm32, svelte-check, cargo-deny, cargo doc) and the test
suites. CI runs the tests and the WASM build.

## Behavior specifications

`crates/scanner-features/features/` describes the engine's behavior in Gherkin, one directory per
product area: detection, scanning, capture, export and safety. Each area is a Cucumber target;
run them with `cargo test -p scanner-features`. cargo-nextest cannot run Cucumber targets, so
`mise run test` runs them separately.

`apps/web/features/` describes the PWA's browser behavior in Gherkin: installation, offline use,
the Content Security Policy, photo import, the camera, backups, folders and tags, OCR model
integrity, and sync through fake WebDAV, Google Drive and Dropbox servers. playwright-bdd runs
them in Chromium against the production build, with Chromium's fake camera:
`pnpm --filter @fastscan/web test:pwa`.

## Web app

`apps/web` is an offline Svelte 5 PWA: live camera with edge detection and auto-capture,
corner editor, filters, multi-page documents, PDF export and share. The WASM engine runs in a
Web Worker. Text recognition runs in a second worker with its own WASM module; the models are
downloaded from Settings (`mise run fetch-models` puts them in `apps/web/public/models/` for
development). Metadata lives in IndexedDB, images in OPFS (IndexedDB fallback). Pushes to
`main` deploy it to GitHub Pages (`.github/workflows/pages.yml`).

Sync has no deploy settings. Each user sets up their own sync target in Settings → Sync: a
WebDAV folder URL with an app password, or the client ID of their own Google Cloud OAuth client
or the app key of their own Dropbox app. Settings shows the redirect URI to register and the
setup steps (spec section 13.4). Thus the Content Security Policy allows connections to any
HTTPS host (`connect-src 'self' https:`); an injected script could send data to any HTTPS host
(spec section 15.1).

## CLI

```sh
cargo run --release -p scanner-cli -- detect photo.jpg
cargo run --release -p scanner-cli -- scan photo.jpg -o page.jpg --mode auto
cargo run --release -p scanner-cli -- scan photo.jpg -o page.png --mode bw --aspect a4
cargo run --release -p scanner-cli -- scan book.jpg -o page.jpg --dewarp auto   # curved book page
cargo run --release -p scanner-cli -- pdf p1.jpg p2.jpg -o doc.pdf --paper a4 --margin 36
cargo run --release -p scanner-cli -- pdf p1.jpg -o doc.pdf --ocr ocr.json --pdfa
cargo run --release -p scanner-cli -- merge a.pdf b.pdf -o all.pdf --password secret
cargo run --release -p scanner-cli -- split all.pdf --pages 1-2,3 -o parts/
cargo run --release -p scanner-cli -- models download   # OCR models, checked against models/manifest.json
cargo run --release -p scanner-cli -- ocr page.jpg --lang ro [--json]
```

The OCR models are not in git. `models/manifest.json` lists each file with its URL, size and
SHA-256 digest; see [models/README.md](models/README.md). The model test is ignored by default:

```sh
cargo run -p scanner-cli -- models download --dir /tmp/fastscan-models
FASTSCAN_MODELS_DIR=/tmp/fastscan-models \
  cargo nextest run -p scanner-ocr-paddle --all-features --run-ignored only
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

`cargo bench -p scanner-engine` on synthetic input, native release build, one thread (the
`parallel` feature is off). Measured on 2026-12-18 on an Apple M5 (10 cores, 24 GB, macOS 27.2.1,
Rust 1.100.1). The machine was not idle: the load average was about 4 at the start and 2 at the
end of the run. The table shows the Criterion median.

| Operation                  | Measured | Spec target |
| -------------------------- | -------- | ----------- |
| Detection, 640 × 480       | 9.2 ms   | < 33 ms     |
| Quality, 640 × 480         | 1.1 ms   | < 15 ms     |
| Detection with full-resolution corner refinement, 12 MP | 18.1 ms | none |
| Rectification, 12 MP       | 94.7 ms  | < 500 ms    |
| Auto enhancement, 12 MP    | 125 ms   | < 750 ms    |
| Curved book page, 12 MP photo (4.6 MP page) | 41.7 ms (38.6 ms without correction) | none |
| Curved page that fills a 12 MP photo, from its text lines (measured 2026-12-19) | 137 ms (111 ms without correction) | none |

`apps/web/scripts/bench-wasm.ts` compares the baseline and SIMD128 builds in V8 (Node.js); the
spec gives its curved page results (section 6.6). `apps/web/scripts/bench-browser.ts` compares
all builds in Chromium, Firefox and WebKit (Playwright) on the same machine. Median for a 12 MP
photo, rectification and auto enhancement, in Chromium 160: 811 ms baseline, 654 ms SIMD128,
371 ms with 4 threads (spec section 11.2 has all browsers). WASM timings in a browser on a phone
are not measured yet.

Release WASM sizes after `mise run build-wasm` (gzip -9, 2026-12-18):

| Module                                   | Size     | gzip -9 |
| ---------------------------------------- | -------- | ------- |
| Scanner, baseline (`scanner_wasm_bg.wasm`)    | 3,049 KB | 916 KB  |
| Scanner, SIMD128 (`scanner_wasm_simd_bg.wasm`) | 3,020 KB | 906 KB  |
| Scanner, threaded (`scanner-wasm-threads-pkg/scanner_wasm_bg.wasm`) | 3,157 KB | 944 KB |
| OCR, SIMD128 (`scanner_ocr_wasm_bg.wasm`)     | 3,248 KB | 697 KB  |

The target for the scanner module is under 2 MB compressed. The app loads only one scanner build,
and loads the OCR module only for text recognition. 1 KB is 1,000 bytes.
