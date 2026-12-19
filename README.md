# fastscan

A local-first document scanning PWA. A Rust engine, compiled to WebAssembly,
turns photos of paper documents into flat, clean page images and PDFs in the
browser. No data leaves the device. The same engine runs natively in the
`fastscan` CLI, a tool for development, tests and evaluation.

The full product specification is in
[docs/specifications/technical-specification.md](docs/specifications/technical-specification.md).

## Status

Implemented (spec phases 0–2, OCR and PDF, and curved pages, classification and receipts of
phase 5):

| Crate              | What it does                                                                 |
| ------------------ | ---------------------------------------------------------------------------- |
| `scanner-core`     | Validated image buffers and borrowed views, geometry types, errors, limits   |
| `scanner-geometry` | Homography (normalised DLT), bilinear/bicubic rectification, curved book pages, page aspects, rotation |
| `scanner-vision`   | Canny + Otsu contour detection on luminance and color planes, Douglas–Peucker and largest inscribed quadrilateral, edge and color-contrast ranking, line-fit and full-resolution corner refinement, EMA smoothing |
| `scanner-quality`  | Laplacian sharpness, glare, exposure; auto-capture state machine             |
| `scanner-enhance`  | Illumination correction, auto contrast, CLAHE, white balance, Sauvola, unsharp mask, median |
| `scanner-codecs`   | Bounded JPEG/PNG/WebP decode with EXIF orientation; JPEG/PNG/WebP encode     |
| `scanner-ocr`      | Backend-agnostic OCR trait, result types, cancellation token                  |
| `scanner-ocr-paddle` | OCR backend: PaddleOCR PP-OCRv5 models on the rten runtime                  |
| `scanner-pdf`      | Multi-page PDF; JPEG pass-through, lossless Flate, paper sizes, margins, metadata, OCR text layer, merge, split, AES-256 passwords, PDF/A-2b output (checked with veraPDF) |
| `scanner-extract`  | Rule-based document classification and receipt data extraction from OCR results |
| `scanner-engine`   | Pipeline facade: detect → rectify (flat or curved) → rotate → enhance → export, OCR, classification |
| `scanner-wasm`     | `wasm-bindgen` interface for the browser                                     |
| `scanner-ocr-wasm` | WebAssembly runtime for OCR and optional UVDoc page flattening                        |
| `scanner-cli`      | `fastscan` command-line tool                                                 |
| `scanner-testkit`  | Synthetic page photos, image metrics, golden image and memory regression tests |
| `scanner-eval`     | `fastscan-eval`: IoU, corner error, SSIM, CER/WER, latency and peak heap on real photos |
| `scanner-features` | Gherkin behavior specifications run with cucumber-rs                         |

The web app shows the recognized text of each page (with copy and a highlight of the lines on the
page), searches titles, tags and recognized text without regard to case or diacritics, and adds
the recognized text to exported PDFs as an invisible layer. It classifies documents, reads
receipt fields, organizes documents in folders and tags, exports and imports backups, and can sync
with WebDAV, Google Drive or Dropbox.

The scanner runs in the browser as a multithreaded WASM build when the page is cross-origin
isolated: the service worker adds the COOP and COEP headers, and the first visit reloads once
(spec section 11.2). Else it uses the SIMD128 or the baseline build.

Production hardening (spec phase 4) is in progress. The app detects when the browser deleted
stored data and suggests a backup restore, and reports full storage without partial writes
([DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone](docs/decisions/20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone.md)).
The largest accepted photos (64 MP) are tested in every WASM build. The security review is in
[docs/security/review-2026-12.md](docs/security/review-2026-12.md). The tests on physical phones
and with screen readers follow [docs/testing/device-test-plan.md](docs/testing/device-test-plan.md)
and are not done yet. The tests that need no camera and no screen reader passed in the iOS
simulator (iPhone 17, iOS 26.5, Safari 26.5) after two fixes
([results](docs/testing/simulator-results-2026-12-19.md)).

Physical devices are not tested yet: the camera, the memory limit of a phone, the phone CPU speed,
VoiceOver and TalkBack, and Android need a real device. OCR of a full A4 page takes 14 to 16 s in a
browser on an Apple M5 (target: 3 s, spec section 17).

Real photos: `fixtures/real/` holds 30 SmartDoc 2015 frames and 10 CORD receipts with their
expected output (corners, flat pages, text), and `mise run eval-full` downloads the full
SmartDoc and UVDoc sets
([DEC-20261219-real-photo-evaluation-with-public-datasets](docs/decisions/20261219-real-photo-evaluation-with-public-datasets.md)).
Detection uses the luminance and two color planes, because a white page on a pale desk often has
almost the same luminance as the desk, but a different color. The mean page-frame IoU on 2,555
SmartDoc frames is 0.940 (the first baseline was 0.31), and 89.2 % of the frames have an IoU of 0.9
or more. Clutter is the weak part: IoU 0.675 on the desk with other objects. Receipt OCR has a CER of
0.068 on the photo and 0.076 on the scanned page (spec section 16.3).

For uncertain photos, the scanner tries a second detection scale and refines the selected
edges on the original. The [vision study](docs/research/scanner-vision.md) describes the
measurements. The [experimental vision models](models/vision/README.md) run separately from
the app. They include training, ONNX export and a Rust evaluation on held-out photos.

The decision records are in [docs/decisions/](docs/decisions/README.md).
[criv](https://github.com/TudorAndrei/criv) links each record to the code that it governs.
`criv check` validates the links, and `criv enforce` blocks a change that breaks a
decision policy. The hk hooks run both.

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
mise run eval        # measure the engine on fixtures/real/, write fixtures/real/RESULTS.md
mise run eval-full smartdoc # download a full dataset (smartdoc or uvdoc) and measure it
mise run fuzz        # cargo-fuzz on the decoder, PDF writer and PDF reader (task-only nightly), see fuzz/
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

`apps/web/features/` describes the PWA's browser behavior in Gherkin: installation, offline use, the
Content Security Policy, photo import, the camera, backups, storage recovery, folders and tags, OCR
model integrity, and sync through fake WebDAV, Google Drive and Dropbox servers. playwright-bdd runs
them in Chromium against the production build, with Chromium's fake camera:
`pnpm --filter @fastscan/web test:pwa`.

## Web app

`apps/web` is an offline Svelte 5 PWA: live camera with edge detection and auto-capture,
corner editor, filters, multi-page documents, PDF export and share. The WASM engine runs in a
Web Worker. Text recognition runs in a second worker with its own WASM module; the models are
downloaded from Settings (`mise run fetch-models` puts them in `apps/web/public/models/` for
development). Metadata lives in IndexedDB, images in OPFS (IndexedDB fallback). Pushes to
`main` deploy it to GitHub Pages (`.github/workflows/pages.yml`).

For an open book, select **Split book** in the crop editor. Check **Left** and
**Right** and move the corners if necessary. **Save 2 pages** saves the left page
first. Both pages use the same filter, rotation and page size. Each page keeps
its own copy of the photo so that you can edit it later. If the binding is unclear,
the editor starts with a center split. **Single page** restores the original crop.

For a crumpled or curved page, use the optional [UVDoc model](models/vision/uvdoc/README.md#export-the-model-for-the-web-app).
Select **Flatten with UVDoc** in the crop editor. The first use downloads
the model. For offline use, select **Settings → Page flattening → Download
UVDoc model** before you disconnect. Check the text and edges before saving.
For a book, apply the correction to each side separately. The app keeps the
correction when you remove the model.

Automatic capture checks motion and print when the page fills the frame.
Check that all text is visible before saving. Use the shutter if automatic
capture misses a page. See the [camera tests](models/vision/bench/README.md).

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
`parallel` feature is off). Measured on 2026-12-19 on an Apple M5 (10 cores, 24 GB, macOS 27.2.1,
Rust 1.100.1). The machine was not idle: the load average was 2.4 at the start and 4.5 at the
end of the run. The table shows the Criterion median; the 2026-12-18 run is in brackets.

| Operation                  | Measured | Spec target |
| -------------------------- | -------- | ----------- |
| Detection, 640 × 480       | 10.5 ms with the color planes, measured 2026-12-19 (9.2 ms without them) | < 33 ms |
| Quality, 640 × 480         | 1.1 ms (1.1 ms) | < 15 ms |
| Detection with full-resolution corner refinement, 12 MP | 16.6 ms with the color planes, measured 2026-12-19 (19.4 ms without them) | none |
| Rectification, 12 MP       | 98.1 ms (94.7 ms) | < 500 ms |
| Auto enhancement, 12 MP    | 199 ms, 181–227 ms in this run (125 ms) | < 750 ms |
| Curved book page, 12 MP photo (4.6 MP page) | 45.7 ms, 41.0 ms without correction (41.7 ms, 38.6 ms) | none |
| Curved page that fills a 12 MP photo, from its text lines (measured 2026-12-19) | 137 ms (111 ms without correction) | none |

Peak memory: `crates/scanner-testkit/tests/memory.rs` measures 8.4 bytes per photo pixel for a
whole scan (about 101 MB for 12 MP; the target is under 150 MB).
`crates/scanner-wasm/tests/largest_images.rs` runs the web app's photo path on 64 MP photos in
the WASM builds: the peak heap is 664–673 MiB, and the linear memory 745–867 MiB, inside the
threaded build's 1 GiB (spec section 12.2). A 10-page PDF of 12 MP JPEG pages takes 4 ms in the
SIMD build (target under 3 s).

`apps/web/scripts/bench-wasm.ts` compares the baseline and SIMD128 builds in V8 (Node.js); the
spec gives its curved page results (section 6.6). `apps/web/scripts/bench-browser.ts` compares
all builds in Chromium, Firefox and WebKit (Playwright) on the same machine. Median for a 12 MP
photo, rectification and auto enhancement, in Chromium 160 on 2026-12-19 (load average 7 to 9):
813 ms baseline, 670 ms SIMD128, 425 ms with 4 threads (spec section 11.2 has all browsers of
the 2026-12-18 run). WASM timings in a browser on a phone are not measured yet.

Release WASM sizes after `mise run build-wasm` (gzip -9, 2026-12-18):

| Module                                   | Size     | gzip -9 |
| ---------------------------------------- | -------- | ------- |
| Scanner, baseline (`scanner_wasm_bg.wasm`)    | 3,049 KB | 916 KB  |
| Scanner, SIMD128 (`scanner_wasm_simd_bg.wasm`) | 3,020 KB | 906 KB  |
| Scanner, threaded (`scanner-wasm-threads-pkg/scanner_wasm_bg.wasm`) | 3,157 KB | 944 KB |
| OCR, SIMD128 (`scanner_ocr_wasm_bg.wasm`)     | 3,248 KB | 697 KB  |

The target for the scanner module is under 2 MB compressed. The app loads only one scanner build,
and loads the OCR module only for text recognition. 1 KB is 1,000 bytes.
