# Technical specification: Rust WASM document scanner

| Field            | Value                                         |
| ---------------- | --------------------------------------------- |
| Version          | 0.2.0                                         |
| Product          | fastscan, a local-first document scanning PWA |
| Core language    | Rust                                          |
| Execution target | WebAssembly and native                        |
| Reference apps   | CamScanner, Adobe Scan, Microsoft Lens        |

Status markers in this document:

- **Done**: in the code on `main`.
- **Planned**: a requirement that the code does not meet yet.
- **Out of scope**: not part of the product; no work is planned.

## 1. Product overview

fastscan turns photos of paper documents into flat, clean, searchable digital documents.

A computer-vision engine in Rust does all processing. It compiles to WebAssembly for the browser
and to native code for the CLI. Document processing, OCR and PDF generation run on the user's
device.

The product is the PWA in `apps/web`. The engine has no browser dependencies, so the same code
runs as:

- A browser WASM module, the engine of the PWA (done).
- A native command-line tool for development, tests, benchmarks and evaluation (done).

## 2. Product requirements

### 2.1 Functional requirements

P0 is the MVP. P1 is the first stable release.

The Gherkin features are the list of done requirements (section 16.1): engine behavior in
`crates/scanner-features/features/`, browser behavior in `apps/web/features/`. A requirement is
done only when its scenarios pass. This document does not repeat them.

The table below has only the requirements that have no feature file:

| Feature                   | Priority | Status  | Behavior specification           |
| ------------------------- | -------- | ------- | -------------------------------- |
| Local document management | P0       | Done    | `apps/web/tests/storage.test.ts` |

### 2.2 Non-functional requirements

- No mandatory backend infrastructure.
- No mandatory user registration.
- No transmission of scanned documents off the device, except to storage that the user connects
  for synchronization (section 13.4) and to exports and shares that the user starts.
- Full offline operation after installation and after the required model downloads.
- Deterministic image processing where possible.
- Memory-efficient processing of high-resolution photos.
- A portable Rust core that can be tested without a browser.
- No proprietary runtime dependencies.
- Accessibility: WCAG 2.2 level AA on every screen, from the first release (section 14.2).
- Loading performance: the Core Web Vitals targets in section 12.3.
- Browser support: the matrix in section 2.3.

### 2.3 Browser support

The minimum versions come from the platform features that the app needs. They are proposed values;
confirm them on physical devices in Phase 4.

| Browser                     | Minimum version | Limiting feature                                         |
| --------------------------- | --------------- | -------------------------------------------------------- |
| Chrome, Edge (desktop)      | 102             | OPFS, `wasm-unsafe-eval` in CSP, module workers          |
| Chrome (Android)            | 102             | As desktop; share target and install need Chromium       |
| Safari (macOS), iOS Safari  | 16.4            | Module workers, OPFS, `wasm-unsafe-eval`                 |
| Firefox (desktop, Android)  | 114             | Module workers in a Web Worker                           |

Capability fallbacks (DEC-20261223-simd128-and-threaded-scanner-wasm-builds-without-a-baseline-build and
DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker):

- No OPFS: the app stores binary files in IndexedDB (done).
- No `ImageCapture.takePhoto()`: the app captures from a canvas (done).
- No share target or file handlers (Safari, Firefox): the user imports photos with a file input.
- No cross-origin isolation or no shared WebAssembly memory: the scanner uses the SIMD build
  (section 11.2, done).
- No WebAssembly SIMD128: the scanner reports an error. Every browser in the table has SIMD128.

## 3. System architecture

The architecture separates browser integration from computation. Rust owns image processing and
document generation. The frontend owns application state, persistence and user interaction.

Container view (C4 level 2):

```mermaid
flowchart TB
    user([User])

    subgraph device [User's device]
        subgraph pwa [PWA: Svelte 5, TypeScript, Vite]
            ui[UI screens<br/>library, camera, crop, edit, document, settings]
            camera[Camera module<br/>getUserMedia, ImageCapture, canvas]
            client[Scanner client<br/>Comlink proxy]
            store[Document store<br/>idb wrapper]
        end

        subgraph worker [Scanner Web Worker]
            api[ScannerApi<br/>Comlink endpoint]
            wasm[scanner-wasm<br/>wasm-bindgen module]
        end

        sw[Service worker<br/>Workbox precache, share target]
        idb[(IndexedDB<br/>metadata)]
        opfs[(OPFS<br/>images, PDFs, models)]
    end

    pages[GitHub Pages<br/>static hosting]

    user --> ui
    ui --> camera
    ui --> client
    ui --> store
    client -- "postMessage, transferable buffers" --> api
    api --> wasm
    store --> idb
    store --> opfs
    sw -- "precached app shell and WASM" --> ui
    pages -- "HTTPS, first load and updates" --> sw
```

The Rust engine inside `scanner-wasm` is a set of platform-independent crates (section 5.1). Only
`scanner-wasm` depends on browser bindings.

All engine calls run in one Web Worker. The engine methods are synchronous; the worker makes them
asynchronous for the UI. Text recognition runs in a separate OCR worker with its own WASM module
(`scanner-ocr-wasm`), so that a long recognition job does not block live detection (done).

## 4. Technology stack

### 4.1 Rust dependencies

| Library                                                            | Responsibility                        | Status           |
| ------------------------------------------------------------------ | ------------------------------------- | ---------------- |
| [image](https://github.com/image-rs/image)                         | Image codecs and representation       | Done             |
| [imageproc](https://github.com/image-rs/imageproc)                 | Computer vision primitives            | Done             |
| [nalgebra](https://github.com/dimforge/nalgebra)                   | Linear algebra and homography         | Done             |
| [pdf-writer](https://github.com/typst/pdf-writer)                  | Low-level PDF generation              | Done             |
| [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen)       | WASM bindings                         | Done             |
| [serde](https://github.com/serde-rs/serde)                         | Option and metadata serialization     | Done             |
| [thiserror](https://github.com/dtolnay/thiserror)                  | Typed errors                          | Done             |
| [clap](https://github.com/clap-rs/clap)                            | CLI arguments                         | Done             |
| [criterion](https://github.com/bheisler/criterion.rs)              | Native benchmarks                     | Done             |
| [proptest](https://github.com/proptest-rs/proptest)                | Property-based tests                  | Done             |
| [cucumber](https://github.com/cucumber-rs/cucumber)                | Executable behavior specifications    | Done (dev only)  |
| [rten](https://github.com/robertknight/rten)                       | Neural network inference (OCR)        | Done             |
| [rten-imageproc](https://github.com/robertknight/rten)             | Text detection contours (OCR)         | Done             |
| [sha2](https://github.com/RustCrypto/hashes)                       | OCR model digest checks (CLI)         | Done             |
| [lopdf](https://github.com/J-F-Liu/lopdf)                          | PDF merge, split and encryption       | Done             |
| [skrifa](https://github.com/googlefonts/fontations)                | Font parsing for the text layer       | Done             |
| [subsetter](https://github.com/typst/subsetter)                    | Font subsetting for the text layer    | Done             |
| [rayon](https://github.com/rayon-rs/rayon)                         | Optional parallel processing          | Done             |
| [wasm-bindgen-rayon](https://github.com/RReverser/wasm-bindgen-rayon) | Optional WASM multithreading       | Done             |

Add dependencies one at a time. Do not add two image processing libraries that do the same work.
`scanner-vision` has its own area downscaling, so `fast_image_resize` and `photon` are not needed.

OpenCV is not a dependency. Pure Rust keeps the build simple, the binary small and the toolchain
free of C++.

### 4.2 Frontend dependencies

| Component            | Technology                                     |
| -------------------- | ---------------------------------------------- |
| Language             | TypeScript                                     |
| UI framework         | Svelte 5 (runes)                               |
| Build system         | Vite                                           |
| Styling              | Plain CSS with design tokens (`src/app.css`)   |
| PWA integration      | vite-plugin-pwa (Workbox `generateSW`)         |
| Worker communication | Comlink                                        |
| Metadata storage     | IndexedDB through `idb`                        |
| Binary storage       | OPFS, with an IndexedDB fallback               |
| PDF preview          | The browser's PDF viewer (export and share)    |
| Unit tests           | Vitest, fake-indexeddb                         |
| Browser tests        | Playwright, Lighthouse CI                      |

## 5. Repository structure

A Cargo workspace next to a pnpm workspace. mise pins every tool, including the Rust toolchain, so
there is no `rust-toolchain.toml`.

```text
fastscan/
├── Cargo.toml              workspace, lints, release profiles
├── mise.toml               tools and tasks (build-wasm, test, lint, fmt)
├── hk.pkl                  git hooks: pre-commit, commit-msg, pre-push
├── deny.toml               cargo-deny policy
├── pnpm-workspace.yaml
├── crates/
│   ├── scanner-core/
│   ├── scanner-vision/
│   ├── scanner-geometry/
│   ├── scanner-enhance/
│   ├── scanner-quality/
│   ├── scanner-codecs/
│   ├── scanner-ocr/
│   ├── scanner-ocr-paddle/ PP-OCRv5 backend on rten
│   ├── scanner-extract/    document classification and receipt extraction from OCR results
│   ├── scanner-pdf/
│   ├── scanner-engine/     also holds the Criterion benchmarks
│   ├── scanner-wasm/
│   ├── scanner-ocr-wasm/   separate OCR module for the OCR worker
│   ├── scanner-cli/
│   ├── scanner-eval/       real-photo evaluation (`fastscan-eval`), section 16.3
│   └── scanner-features/   Gherkin features and Cucumber step definitions
├── apps/
│   └── web/
│       ├── src/
│       │   ├── camera/     getUserMedia, frame mapping
│       │   ├── components/
│       │   ├── lib/        contracts, types, router, settings
│       │   ├── scanner/    worker client
│       │   ├── screens/
│       │   ├── storage/    IndexedDB, OPFS, document store
│       │   └── workers/    scanner worker
│       ├── tests/          Vitest
│       ├── features/       Gherkin features and playwright-bdd steps
│       └── public/
├── fixtures/
│   ├── golden/             visual regression goldens of the synthetic photos
│   ├── real/               real photos with expected output; dataset manifest (section 16.2)
│   └── datasets/           full datasets from `fastscan-eval fetch`, not committed
├── models/                 OCR model manifest (URL, size, SHA-256); the files are not committed
├── packages/
│   ├── scanner-wasm-pkg/   generated by `mise run build-wasm`, not committed
│   └── scanner-ocr-wasm-pkg/
└── docs/
    ├── decisions/          decision records, checked by criv (section 18)
    └── specifications/
```

### 5.1 Crate responsibilities

| Crate              | Responsibility                                             |
| ------------------ | ---------------------------------------------------------- |
| `scanner-core`     | Image buffers and views, geometry types, errors, limits    |
| `scanner-vision`   | Document detection and corner smoothing                    |
| `scanner-geometry` | Homography, curved page correction, interpolation, page aspects, rotation |
| `scanner-enhance`  | Filters and illumination correction                        |
| `scanner-quality`  | Blur, glare and exposure checks; auto-capture state machine|
| `scanner-codecs`   | Bounded image decoding, encoding and thumbnails            |
| `scanner-ocr`      | OCR interface and result types                             |
| `scanner-ocr-paddle` | OCR backend: PaddleOCR PP-OCRv5 models on rten           |
| `scanner-extract`  | Rule-based document classification and receipt extraction |
| `scanner-pdf`      | PDF generation                                             |
| `scanner-engine`   | Pipeline facade                                            |
| `scanner-wasm`     | Browser WASM interface                                     |
| `scanner-ocr-wasm` | Browser WASM interface to OCR, a separate module           |
| `scanner-cli`      | `fastscan` command-line tool                               |
| `scanner-features` | Executable behavior specifications (tests only)            |

Only `scanner-wasm` and `scanner-ocr-wasm` depend on browser bindings.

## 6. Document scanning pipeline

1. Acquire a camera frame.
2. Downscale it for real-time analysis.
3. Detect document boundaries.
4. Evaluate capture quality and stability.
5. Capture a high-resolution photo.
6. Refine the document boundaries.
7. Apply the perspective transformation, and correct a curved page when asked (section 6.6).
8. Correct illumination and enhance the image.
9. Run OCR when enabled.
10. Persist the processed page and its metadata.
11. Generate and export the PDF.

### 6.1 Camera acquisition

The browser layer uses:

- `navigator.mediaDevices.getUserMedia()`
- `MediaStreamTrack.getCapabilities()`
- `MediaStreamTrack.applyConstraints()`
- `ImageCapture.takePhoto()` where supported
- Canvas capture as the fallback

The camera prefers the rear camera and exposes resolution, zoom, focus and torch controls where the
device supports them.

Live detection runs on a frame downscaled to at most 640 px on the longest side. It does not depend
on the resolution of the final photo.

### 6.2 Document boundary detection

The first implementation uses classical computer vision.

| Stage                 | Algorithm                          |
| --------------------- | ---------------------------------- |
| Downscaling           | Area interpolation                 |
| Color conversion      | Luminance and two color difference planes (B − Y, R − Y) |
| Noise reduction       | Gaussian blur                      |
| Edge detection        | Canny on the luminance, and Canny on the strongest gradient of the three planes |
| Region detection      | Otsu threshold of the luminance; Otsu thresholds of each color plane, both polarities |
| Edge connection       | Morphological closing              |
| Contour extraction    | Border following                   |
| Polygon approximation | Douglas–Peucker, and the largest quadrilateral in the convex hull |
| Corner refinement     | Line fit along each edge           |
| Candidate filtering   | Convex quadrilateral detection; shape that a page can have |
| Candidate ranking     | Edge support, color contrast across each side, shape and area; penalty for a side on the frame border |
| Temporal smoothing    | Exponential moving average         |

A white page on a pale desk often has almost the same luminance as the desk, but a different
color. Thus the color planes find pages that the luminance does not find. The engine drops each
candidate with a confidence below 0.35.

The engine returns several ranked candidates when it finds them. Each candidate has its four
corners, a confidence, an area ratio and a geometry score, all in `0.0..=1.0`.

For still photos the detector retries at a 320-pixel limit if the first confidence is below
0.85 or there is no candidate. It skips a retry that would use the same or a finer scale.
The higher score wins. If the first score is below 0.5 and the second pass finds no page,
the editor starts with the whole photo. The selected scale sets the search radius for
full-resolution edge refinement. The live detector runs only once per frame.

### 6.3 Automatic capture

The camera uses `AutoCapture::observe_preview`. A reliable outline must pass the
confidence and area limits. Without this outline, the scanner can keep the full
frame for review. It checks the [page classifier](../../models/vision/README.md#automatic-capture)
and small dark strokes that can disappear in the thumbnail. Neither check can
recover text outside the frame.

| Metric               | Default                                     |
| -------------------- | ------------------------------------------- |
| Detection confidence | At least 85%                                |
| Document stability   | 500 ms                                      |
| Corner displacement  | At most 2% of the frame diagonal            |
| Document area        | At least 30% of the frame                   |
| Blur                 | Laplacian variance at least 100             |
| Glare                | Block highlights above 5% of the frame or at least 0.2% near print |
| Full frame           | Page score of at least 0.8 or distributed fine print |
| Motion               | At most 3% of thumbnail pixels change by 16 gray levels or more. Above 1%, no tile in a 4 × 4 grid may contain more than 25% of the changed pixels. |
| Exposure             | Mean gray level from 0.15 to 0.95           |
| Capture cooldown     | 1 second                                    |

A gap above 500 ms restarts the stability check. After a photo, the scanner waits
for a change in at least 15% of the thumbnail pixels or coarse signature cells.
The signature check compensates for a change in mean brightness. Canceling a
photo allows a retake. A manual shutter press remains available during cooldown.

The glare check uses 8 × 8 tiles. It checks clipped areas against nearby paper
and print. Evenly bright paper can pass. The raw `glareRatio` remains the fraction
of pixels at gray level 250 or higher. These values need calibration on phones.
See the [capture decision](../decisions/20261219-local-capture-quality-scoring-and-editable-book-spreads.md).

### 6.4 Perspective correction

The geometry module computes a homography between the document quadrilateral and a rectangular
output plane.

$$
\begin{bmatrix} x' \\ y' \\ w' \end{bmatrix} = H \begin{bmatrix} x \\ y \\ 1 \end{bmatrix}
$$

The final pixel coordinates are:

$$
u = \frac{x'}{w'}, \qquad v = \frac{y'}{w'}
$$

The implementation uses normalized coordinates, inverse mapping, bilinear interpolation, optional
bicubic interpolation, automatic output size estimation and bounds validation.

The paper shapes and page rotation are in `scanning/perspective_correction.feature`.

### 6.5 Photo import

The behavior is in `apps/web/features/import.feature`. Mechanism:

- **Share target**: the service worker receives the `multipart/form-data` POST. It rejects a POST
  whose referrer has another origin, keeps the accepted files with their receive time in a
  temporary cache, and opens the library. The library reads the cache at each start, deletes a
  share older than 1 hour, and asks the user; it deletes the cache when the user answers.
- **File handlers**: desktop Chromium gives the files through `window.launchQueue`.
- **File input**: for browsers without a share target or file handlers.

Imported photos go through steps 6 to 10 of the pipeline.

### 6.6 Curved page correction

The behavior is in `scanning/curved_pages.feature`. `scanner_geometry::rectify_page` does the
correction. `ScanOptions.dewarp` is `off` (the default), `auto` or `on`; `auto` corrects only
when the page edges, found or given by the text lines, bend by at least 0.6% of the page height. The web editor stores the
setting per page. The CLI has `--dewarp off|auto|on`.

The web editor can also use [UVDoc](../../models/vision/uvdoc/README.md).
The crop editor downloads the verified model on first use. Settings can
download it and the shared runtime before offline use. The model stays
separate from OCR and from the app shell. A worker runs it on the selected
crop at 488 × 712 pixels. The result has two 45 × 31 planes of normalized
source coordinates, x then y. The renderer rejects invalid or folded cells.
It combines the grid with the perspective transform before rotation and
enhancement. This path stores the grid with the crop and reports zero for
the cylinder curvature estimate. The model is unnecessary for later renders.

Method: the page is a generalized cylinder whose rulings (the straight lines on the paper from the
top to the bottom edge) stay straight, after Cao, Ding and Liu (ICDAR 2003), with the page edges
as input instead of text lines.

1. The homography of the four corners defines a plane frame. In that frame each ruling is a
   vertical line, and points along a ruling project affinely.
2. The top and bottom edges are found across the straight sides: at 64 positions, the strongest
   step from paper to darker background within 12% of the page height, compared over windows of
   1/16 of the search range so that text strokes do not win. Beyond the step, the profile must
   stay below halfway between the background and the paper, so that a text line is not an edge.
3. Each edge offset is fitted with `s (1 - s) (a + b s + c s^2)`, zero at the corners, by least
   squares that drop samples beyond three median residuals (four passes). Half of the positions
   must remain, or the plain homography is used.
4. Output columns are rulings; output rows interpolate linearly from the top to the bottom edge.
   Text lines become straight whatever the camera. With straight edges the mapping is the
   homography (tested).
5. The ruling length and the camera distance from the homography (assumed focal length 0.75 of
   the longer image side) give the height of each ruling. The columns are spaced by arc length,
   which removes the squeeze near the spine, and the page is as wide as the unrolled paper.

When the top or bottom edge is not found, for example because the page fills the photo, the
text lines give both edges (DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines,
`dewarp/lines.rs`):

1. On each ruling, a paper line at height fraction `v` lies at `(1 - v) T(s) + v B(s) + c` in
   the plane frame. So every text line is a mix of the same top and bottom edge curves `T` and
   `B`, also when these edges are outside the photo.
2. The plane frame is sampled at 640 pixels on its longer side and binarized: ink is darker than
   0.8 of the mean over a square of 1/20 of the working height.
3. In each of 48 vertical strips, the rows with ink form one band per text line; the ink-weighted
   centre row of a band is a point on its line. Bands more than twice the median height (rules,
   pictures) are dropped. The points are linked from strip to strip along each line's slope,
   within 0.3 of the line spacing; a line can skip three strips and must have 12 points.
4. One linear least-squares fit gives `T` and `B`: per edge the pinned bend of step 3 above and a
   tilt, because these edges do not run through the corners. The offset `c` of each line is
   eliminated, so the system is 8 × 8. Three passes drop points beyond three median residuals.
   At least six lines that cover 30% of the page height are necessary.
5. The remap and the arc-length spacing are those of steps 4 and 5 above. The curvature for
   `auto` is the bend only, so a tilted flat page is not corrected.

Text-line optimizers (for example Zucker's cubic-sheet "page dewarp") also estimate the camera
pose, but optimize hundreds of parameters with a nonlinear solver. The boundary model solves a
3 × 3 linear system per edge, the text-line model one 8 × 8 system, and the remap costs one
projective division per pixel, like the homography.

Measured on synthetic photos of a curved grid page (`scanner_testkit::curved`, 640 × 480):

| Scene                 | Line bend, before → after | Column position error, before → after |
| --------------------- | ------------------------- | ------------------------------------- |
| Spine left            | 3.94 px → 0.36 px         | 5.1% → 0.6% of the page width         |
| Spine right, oblique  | 5.60 px → 0.41 px         | 4.0% → 0.4% of the page width         |
| Flat page (reference) | 0.33 px                   |                                       |

At 4000 × 3000 the column position error goes from 5.3% to 0.6%. Cost on a 12 MP photo: native
38.6 ms without and 44.5 ms with correction (4.6 MP page); WASM in Node.js, a scan of a 6.75 MP
page goes from 302 to 327 ms (SIMD128).

Measured on a synthetic 480 × 640 photo of a page that fills the frame, printed with text and
thin rules (`scanner_testkit::curved::filled_frame_scenes`), with the whole photo as the page:

| Scene                          | Rule bend, before → after | Column position error, before → after |
| ------------------------------ | ------------------------- | ------------------------------------- |
| Curved page, lift 14 mm        | 14.65 px → 0.45 px        | 2.03% → 0.27% of the page width       |
| Flat page (`auto`, unchanged)  | curvature 0.03%           |                                       |

With a lift of 10 mm and 18 mm the bend goes from 10.71 px to 0.35 px and from 19.01 px to
0.65 px. At 3000 × 4000 the column position error is 0.29%. Cost on that 12 MP photo, native,
one thread: 111 ms without and 137 ms with correction; the corrected page is also 7% wider. The
text-line analysis itself takes about 5 ms at 480 × 640 and at 3000 × 4000, because its working
image has a fixed size.

Limitations:

- The top and bottom page edges must be visible against a darker background, or the page must
  hold at least six text lines that cover 30% of its height.
- For a page that fills the photo, the photo sides must be about parallel to the spine, because
  the model takes them as rulings. The text-line model does not use a found top or bottom edge
  when only one of them is visible.
- **Split book** proposes two crops with shared binding endpoints. It searches for
  a straight dark or bright line in a 192 × 128 view of the spread. If the search
  fails, the user adjusts a center split. The user can change each outline.
  Each crop gets its own page correction. The app saves the pages in left-to-right
  order in one metadata transaction and starts OCR after the transaction succeeds.
- Corner detection on a strongly curved page can miss or misplace corners; the user adjusts them.
- On the 50 composite images of the UVDoc benchmark (section 16.2), auto
  mode applied the correction on 12 pages and raised their mean SSIM against the flat page
  from 0.423 to 0.426. Crumpled pages have creases, which the cylinder model does not model,
  and the evaluator does not read UVDoc corner labels. The single-scale score includes
  detection and shading errors. See the [UVDoc scoring methods](../research/scanner-public-research.md#separate-image-quality-from-geometry).

## 7. Image enhancement

Enhancement filters are non-destructive and composable. The enhancement modes are in
`scanning/enhancement.feature`, the editor in `apps/web/features/editor.feature`.

### 7.1 Supported filters

| Filter               | Algorithm                          | Status  |
| -------------------- | ---------------------------------- | ------- |
| Brightness           | Linear intensity adjustment        | Done    |
| Contrast             | Linear mapping                     | Done    |
| Grayscale            | Luminance conversion               | Done    |
| Black and white      | Sauvola adaptive thresholding      | Done    |
| Automatic contrast   | Histogram normalization            | Done    |
| Local contrast       | CLAHE                              | Done    |
| Sharpening           | Unsharp masking                    | Done    |
| Noise reduction      | Median filtering                   | Done    |
| Shadow removal       | Background illumination estimation | Done    |
| White balance        | Color normalization                | Done    |
| Background whitening | Adaptive background correction     | Done    |

The default (auto) pipeline estimates the illumination field, normalizes the document background,
adjusts contrast and applies mild sharpening.

### 7.2 Non-destructive editing

The behavior is in `scanning/enhancement.feature` ("A page keeps what is needed to process it
again"). The stored fields are in `PageRecord` (section 13.1).

## 8. OCR engine

Status: done. `scanner-ocr` defines the interface and the result types. `scanner-ocr-paddle` is
the backend: the **PaddleOCR PP-OCRv5** models (`PP-OCRv5_mobile_det` and
`latin_PP-OCRv5_mobile_rec`, Apache-2.0) on the **rten** runtime, which loads the ONNX files
directly. The browser runs it in the OCR worker through `scanner-ocr-wasm`, a separate module built
with WASM SIMD128; the CLI runs it with `fastscan ocr`.

ocrs is not used: its recognition alphabet is ASCII only, so it cannot read the diacritics of the
required languages.

The OCR pipeline has these steps: text line detection (DBNet probability map, threshold, contours,
minimum-area box, unclip), recognition (each line resized to 48 px high, greedy CTC decoding with
the 836-character Latin dictionary), reading-order reconstruction (lines into blocks, blocks top to
bottom and left to right) and coordinate mapping. Word boxes come from the CTC column positions;
word confidence is the mean probability of its characters. Lines are cropped as axis-aligned boxes,
so the input is the rectified page.

```rust
pub enum Language { English, Romanian, German, French, Spanish, Italian } // #[non_exhaustive]

pub struct OcrResult {
    pub text: String,
    pub blocks: Vec<TextBlock>,
    pub language: Option<Language>,
    pub confidence: Option<f32>, // 0.0..=1.0
}

pub struct TextBlock { pub text: String, pub bounds: BoundingBox, pub lines: Vec<TextLine> }
pub struct TextLine  { pub text: String, pub bounds: BoundingBox, pub words: Vec<TextWord> }
pub struct TextWord  { pub text: String, pub bounds: BoundingBox, pub confidence: Option<f32> }
```

`BoundingBox` values are in pixels of the processed page image.

### 8.1 OCR requirements

The engine must support offline inference, bounding boxes, reading order, incremental multi-page
processing and cancellable jobs.

The first languages are English, Romanian, German, French, Spanish and Italian. This list is a
product requirement.

Verified: the Latin dictionary has every letter of these languages, including ă, â, î, ș and ț and
the cedilla forms ş and ţ. When Romanian is in `OcrOptions::languages`, the engine replaces ş and
ţ with ș and ț. On rendered text (Arial, 40 px, one line per language), the character error rate is
1.1 %; the errors are dropped ț letters, where the model gives the CTC blank a higher probability.
On 10 real receipt photos of CORD v2 (section 16.2), CER is 0.138 and WER 0.268 with OCR on the
photo, and 0.418 and 0.513 with OCR on the scanned page: a wrong detection crops the receipt.
`mise run eval` measures it; an ignored regression test keeps it.

### 8.2 OCR interface

PaddleOCR PP-OCRv5 is the only OCR engine (DEC-20261219-no-ocr-fallback-engine-and-no-ml-document-detection). The OCR interface is
backend-agnostic:

```rust
pub trait OcrEngine {
    fn recognize(
        &mut self,
        image: &ImageView<'_>,
        options: &OcrOptions,
        cancel: &CancellationToken,
    ) -> Result<OcrResult, ScannerError>;
}
```

### 8.3 Model delivery and integrity

Models are not in the main WASM module. The app downloads them on demand and stores them in OPFS.

- The app ships a versioned model manifest, `models/manifest.json`. Each entry has the model name,
  version, URL, byte size and SHA-256 digest (done). The URLs name fixed upstream commits.
- The app computes the SHA-256 digest of each download with `crypto.subtle.digest` before it stores
  the file, and again before it loads a stored file.
- The handling of a damaged file is in `apps/web/features/models.feature`.
- Models come from the same origin as the app, so the CSP needs no new `connect-src` host. The
  deploy downloads them with `fastscan models download`, which checks the same manifest (done).

## 9. PDF generation

The engine writes PDFs with `pdf-writer`. `lopdf` merges, splits and encrypts existing PDFs.

### 9.1 Supported functionality

Multi-page PDFs, paper sizes, metadata, the text layer, merging, splitting, passwords and PDF/A
are in `export/pdf_export.feature`. This table has only the functions without a feature file:

| Feature               | Priority | Status       |
| --------------------- | -------- | ------------ |
| Image compression     | P0       | Done         |
| Page margins          | P0       | Done         |

JPEG pages go into the PDF without a second encoding. Lossless Flate compression is available, for
example for black-and-white pages.

### 9.2 Searchable PDF structure

The behavior is in `export/pdf_export.feature` and `apps/web/features/ocr.feature`.

The PDF engine must handle coordinate transformation, embedded fonts, Unicode character mapping,
page rotation and image compression.

The OCR boxes are in pixels of the processed page image. The writer maps them through the same
layout as the image (scale to fit inside the margins, centred, paper turned for landscape pages).
`crates/scanner-pdf/tests/text_positions.rs` reads the PDF back and checks that each word covers
its box for A4 with margins, turned paper, height-limited fits, fit-image pages and custom sizes.

Claim PDF/A compliance only after an independent validator accepts the file. `mise run
validate-pdfa` writes PDF/A-2b samples (`crates/scanner-pdf/examples/pdfa_samples.rs`: JPEG
pass-through, raw pixels as JPEG and as Flate, gray, RGB and RGBA images, and the OCR text layer)
and checks them with veraPDF 1.30.4 (`--flavour 2b`). The pre-push hook (hk step `pdfa`) runs it.

## 10. Core Rust API

The public API has high-level operations and also gives access to each pipeline stage. All methods
take `&self`: the engine holds only its configuration, so one engine can serve many calls.

```rust
pub struct ScannerEngine { /* config: ScannerConfig */ }

impl ScannerEngine {
    pub const fn new(config: ScannerConfig) -> Result<Self, ScannerError>;
    pub fn detect(&self, image: &ImageView<'_>) -> Result<Vec<DocumentCandidate>, ScannerError>;
    pub fn assess_quality(&self, image: &ImageView<'_>) -> Result<ScanQuality, ScannerError>;
    pub fn rectify(
        &self,
        image: &ImageView<'_>,
        corners: &Quadrilateral,
        options: &RectifyOptions,
    ) -> Result<ImageBuffer, ScannerError>;
    pub fn enhance(
        &self,
        image: &ImageView<'_>,
        options: &EnhancementOptions,
    ) -> Result<ImageBuffer, ScannerError>;
    pub fn scan(&self, image: &ImageView<'_>, options: &ScanOptions)
        -> Result<ScannedPage, ScannerError>;
    pub fn decode(&self, bytes: &[u8]) -> Result<ImageBuffer, ScannerError>;
    pub fn export_pdf(&self, pages: &[PdfPage<'_>], options: &PdfOptions)
        -> Result<Vec<u8>, ScannerError>;
}

pub struct ScanOptions {
    pub corners: Option<Quadrilateral>, // None runs detection
    pub rectify: RectifyOptions,
    pub rotation: Rotation,             // None, Clockwise90, Half, CounterClockwise90
    pub enhancement: EnhancementOptions,
}

pub struct ScannedPage {
    pub corners: Quadrilateral,
    pub rotation: Rotation,
    pub enhancement: EnhancementOptions,
    pub image: ImageBuffer,
    pub engine_version: &'static str,
}
```

The live auto-capture state (`AutoCapture`, `CornerSmoother`) is separate from the engine, because
it belongs to one camera session.

### 10.1 Image representation

```rust
pub enum PixelFormat { Gray8, Rgb8, Rgba8 }

/// Owned, validated pixels. The fields are private.
pub struct ImageBuffer { width: u32, height: u32, format: PixelFormat, data: Vec<u8> }

/// Borrowed pixels with a row stride, for example a canvas frame.
pub struct ImageView<'a> { /* width, height, stride, format, data: &'a [u8] */ }
```

`ImageBuffer::try_new` and `ImageView::try_new` validate the dimensions, stride and buffer length
before any pixel access. Invalid input gives `ScannerError::InvalidImage(ImageDefect)`. Engine
methods take an `ImageView`, so callers can pass borrowed memory without a copy.

### 10.2 Geometry types

```rust
pub struct Point { pub x: f32, pub y: f32 }

/// Corners in source-image pixels, clockwise from the top-left.
pub struct Quadrilateral {
    pub top_left: Point,
    pub top_right: Point,
    pub bottom_right: Point,
    pub bottom_left: Point,
}

pub struct DocumentCandidate {
    pub corners: Quadrilateral,
    pub confidence: f32,     // 0.0..=1.0
    pub area_ratio: f32,     // document area / frame area
    pub geometry_score: f32, // 0.0..=1.0
}
```

`Quadrilateral::from_unordered` sorts four points into this order.

### 10.3 Error handling

```rust
#[non_exhaustive]
pub enum ScannerError {
    InvalidImage(ImageDefect),
    UnsupportedFormat,
    ImageTooLarge { width: u32, height: u32 },
    InvalidGeometry,
    DocumentNotFound,
    TransformationFailed,
    ModelNotLoaded,
    OcrFailed,
    EncodingFailed,
    PdfGenerationFailed,
    InvalidPdf,
    InvalidOptions(&'static str),
    ResourceLimitExceeded,
    Cancelled,
}

#[non_exhaustive]
pub enum ImageDefect { ZeroDimension, StrideTooSmall, BufferTooSmall, SizeOverflow }
```

Invalid user input returns a typed error. It never causes a panic. The workspace Clippy settings deny
`unwrap`, `expect`, `panic`, indexing and `as` casts in production code.

## 11. WebAssembly interface

`scanner-wasm` exposes the engine through `wasm-bindgen` as a `Scanner` class. Options and results
cross the boundary as plain objects with camelCase keys and `type`-tagged enums. Pixel data crosses
as `Uint8Array`. The class has only the methods that the app uses: live frames (`analyzeFrame`), still
photos (`detectPhoto`, `detectBook`, `scan`, `scanUvdoc`), codecs, PDF export and extraction. The
separate engine steps (detection, quality, rectification, enhancement) and the PDF changes (merge,
split, encryption of an existing file) are in the Rust API, which the CLI uses.

The application does not call the WASM module directly. The scanner Web Worker wraps it and exposes
this API through Comlink (`apps/web/src/lib/contracts.ts`):

```ts
export interface ScannerApi {
  /** Loads the WASM module once. Safe to call many times. */
  init(): Promise<{ engineVersion: string }>;
  /** RGBA frame, longest side at most 640 px; the buffer is transferred. */
  analyzeFrame(frame: LiveFrame): Promise<FrameAnalysis>;
  resetCapture(): Promise<void>;
  /** Decodes JPEG, PNG or WebP (EXIF orientation applied) and runs detection. */
  loadPhoto(bytes: Uint8Array): Promise<LoadedPhoto>;
  detectBook(photoId: string): Promise<[Quadrilateral, Quadrilateral] | null>;
  markCaptured(timestampMs: number): Promise<void>;
  /** Rectifies, rotates and enhances a loaded photo. */
  processPage(photoId: string, options: PageProcessOptions): Promise<ProcessedPage>;
  /** Fast preview from a downscaled copy of a loaded photo, for the enhancement editor. */
  previewPage(photoId: string, options: PreviewOptions): Promise<PagePreview>;
  /** Processes an original photo again at full resolution and encodes the page as PNG. */
  renderPng(original: Uint8Array, options: PageRenderOptions): Promise<Uint8Array>;
  releasePhoto(photoId: string): Promise<void>;
  /** Builds a PDF from processed JPEG pages, in order. */
  generatePdf(pages: Uint8Array[], options: PdfOptions): Promise<Uint8Array>;
}
```

The worker keeps decoded photos in memory by `photoId`, so the UI does not send a full-resolution
photo to the worker more than once.

### 11.1 Compilation targets

| Target                      | Purpose           |
| --------------------------- | ----------------- |
| `wasm32-unknown-unknown`    | Browser execution |
| `x86_64-unknown-linux-gnu`  | Native Linux      |
| `aarch64-unknown-linux-gnu` | ARM Linux         |
| `aarch64-apple-darwin`      | macOS ARM         |
| `x86_64-pc-windows-msvc`    | Windows           |

### 11.2 WASM build variants

| Variant  | Configuration                   | Status  |
| -------- | ------------------------------- | ------- |
| SIMD     | Single-threaded WASM SIMD128    | Done    |
| Parallel | SIMD and shared-memory threads  | Done    |
| Native   | Platform-specific optimizations | Done    |

The app must detect the browser's capabilities and load the matching build.

`mise run build-wasm` builds the SIMD module (`-C target-feature=+simd128`) and the threaded module
(below). The scanner worker validates a small module that uses a SIMD128 instruction; if the browser
rejects it, the worker reports that the browser does not support WebAssembly SIMD. The service
worker precaches both modules, so either one works offline. Settings shows the build in use.

Native builds can run per-row work on the rayon thread pool with the `parallel` feature of
`scanner-engine`. The CLI enables it.

The parallel build (DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker)
runs the same `parallel` feature in the browser:

- Toolchain: `mise run build-wasm-threads` (part of `build-wasm`) uses a pinned nightly Rust
  (`nightly-2026-12-15`, with `rust-src`) only for this task, like the fuzz task. It builds with
  `-C target-feature=+atomics,+bulk-memory,+simd128`, `-Z build-std=panic_abort,std` and linker
  arguments for a shared, imported memory with a 1 GiB maximum and the TLS exports. The
  workspace stays on the pinned stable Rust.
- Thread pool: `wasm-bindgen-rayon` starts the rayon pool as nested module Web Workers of the
  scanner worker (`initThreadPool`). The pool has `navigator.hardwareConcurrency - 1` threads, at
  most 4; with fewer than 2 threads the worker uses the SIMD build.
- Glue: the threaded module imports shared memory, so it has its own JS glue in
  `packages/scanner-wasm-threads-pkg`. The worker imports that glue only when it uses the build.
- Cross-origin isolation: `SharedArrayBuffer` needs COOP and COEP, which GitHub Pages cannot
  send (section 15.1). The service worker (`src/sw.ts`, vite-plugin-pwa `injectManifest`) adds
  `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` to
  every response that it serves, from the precache or from the network. `credentialless` is not
  used, because Safari does not support it.
- One-time reload: a page that loaded before the service worker controlled it is not isolated.
  `public/isolate.js`, a classic same-origin script in `<head>`, reloads the page once when a
  service worker takes control (the first visit, or an update from a worker without the
  headers), or 500 ms after load when an active worker did not serve the page (a hard reload;
  Chromium drops a navigation that starts right after such a load). A `sessionStorage` flag
  allows one reload per tab session, so the reload cannot loop. Without service worker support
  or `sessionStorage` the script does nothing.
- Fallback: the scanner worker loads the threaded build only when `crossOriginIsolated` is true,
  SIMD128 validates and the pool has at least 2 threads. Else it loads the SIMD build. If the threaded module or its pool fails to start, for example because the
  browser cannot reserve the shared memory, the worker loads the SIMD build. Settings shows the
  build in use, for example "Threads (4)".
- Tests: `mise run test-wasm-threads` runs the wasm-bindgen tests against the threaded build in
  Node.js (no pool workers, so rayon runs the jobs on the calling thread). The browser behavior
  is in `apps/web/features/engine-build.feature`. `apps/web/scripts/bench-browser.ts` checks
  that all builds make the same page bytes.

Effects of COOP and COEP on the app:

- OCR models and all app files are same-origin, so `require-corp` does not block them.
- Sync requests to WebDAV, Google Drive and Dropbox are CORS requests, which COEP allows.
- OAuth sign-in is a top-level navigation (`location.assign`), not a popup, so COOP
  `same-origin` does not break it.
- `blob:` URLs (previews, downloads) and the camera are not affected.

All browser features run in the isolated app.

Speed in a browser, from `apps/web/scripts/bench-browser.ts` on 12 MP synthetic photos (Apple
M5, 10 cores, macOS 27.2, 2026-12-18, Playwright browsers, median of 7 runs; the machine had a
load average of about 3). "Scan, auto" is rectification and auto enhancement of the full photo,
the page step of the app; "book page" is the curved page correction. The script now times the page
step with and without the enhancement, because the WASM module no longer exports the single steps
of the first two columns. Do not compare the new "original" scan with the "Rectify" column: the
scan also copies the page.

| Browser                 | Build       | Rectify | Auto enhancement | Scan, auto | Book page |
| ----------------------- | ----------- | ------- | ---------------- | ---------- | --------- |
| Chromium 160            | SIMD        | 442 ms  | 207 ms           | 654 ms     | 329 ms    |
| Chromium 160            | Threads (4) | 165 ms  | 211 ms           | 371 ms     | 171 ms    |
| Firefox 162             | SIMD        | 408 ms  | 222 ms           | 637 ms     | 316 ms    |
| Firefox 162             | Threads (4) | 127 ms  | 223 ms           | 353 ms     | 153 ms    |
| WebKit 27.2 (Playwright) | SIMD       | 401 ms  | 214 ms           | 621 ms     | 314 ms    |
| WebKit 27.2 (Playwright) | Threads (4) | 151 ms  | 213 ms           | 364 ms     | 163 ms    |

Rectification and the curved page correction scale with the threads; auto enhancement does not,
because only a small part of it runs per row on the pool. With 8 threads, "Scan, auto" was
318 ms in Chromium, only 14% faster than with 4. Phones are not measured yet.

## 12. Performance and memory management

The engine prefers low memory use and predictable latency to maximum throughput.

### 12.1 Image memory budget

Uncompressed buffer size is `width × height × channels` bytes.

| Camera resolution | Gray (1 B/px) | RGB (3 B/px) | RGBA (4 B/px) |
| ----------------- | ------------- | ------------ | ------------- |
| 3 MP              | 3 MB          | 9 MB         | 12 MB         |
| 8 MP              | 8 MB          | 24 MB        | 32 MB         |
| 12 MP             | 12 MB         | 36 MB        | 48 MB         |
| 24 MP             | 24 MB         | 72 MB        | 96 MB         |
| 48 MP             | 48 MB         | 144 MB       | 192 MB        |

Example: three concurrent 12 MP RGBA buffers use 144 MB. This excludes OCR models, runtime
overhead, browser copies and other allocations.

The default limits are 16,384 px per side and 64 MP per image (`scanner_core::Limits`).

### 12.2 Optimization requirements

- Reuse scratch buffers.
- Keep copies between JavaScript and WASM to a minimum; transfer buffers to the worker.
- Use grayscale buffers for detection.
- Process one full-resolution page at a time, and release intermediate buffers promptly.
- Apply SIMD to the hot loops. The SIMD build uses SIMD128 row kernels (`scanner_core::simd`) for
  convolution (Gaussian blur), color normalization (illumination) and sharpening. The SIMD and
  scalar paths are written to give the same bytes; native builds use the scalar path. Interpolation, grayscale
  conversion, thresholding and histograms stay scalar: a SIMD interpolation path was not faster in
  V8, and the other loops are a small part of the profile.
- Support tiled processing for large images where the algorithm permits it.
- The threaded build (section 11.2) runs per-row work on at most 4 pool threads. The pool
  workers share one WebAssembly memory, so threads add little memory (a stack and per-thread
  scratch rows each), but the shared memory has a fixed 1 GiB maximum. The memory of the
  SIMD build has no maximum, so it can grow to the browser's wasm32 limit (at most
  4 GiB). A browser that cannot reserve the shared memory gets the SIMD build.
- The scanner worker keeps at most 4 decoded photos and at most 64 MP in total; it releases the
  oldest first, never the newest. Thus a 64 MP photo is alone in memory while it is processed.
- A WebAssembly trap (for example a failed allocation) leaves the module unusable. The worker
  reports it as `EngineTrapError`; the client then stops the worker, starts a new one at the next
  call, and shows "The scanner ran out of memory or stopped" (`src/scanner/client.ts`). The app
  does not reload.

The largest accepted photos fit the threaded build. `crates/scanner-wasm/tests/largest_images.rs`
runs the web app's photo path (decode, detection, scan with auto enhancement, JPEG encode,
thumbnail) in both WASM builds in Node.js, and fails on a trap. Measured on 2026-12-19:

| Photo                    | Peak heap | Linear memory after the run |
| ------------------------ | --------- | --------------------------- |
| 8,000 × 8,000 (64 MP)    | 664 MiB   | 745 MiB                     |
| 16,384 × 3,906 (64 MP)   | 673 MiB   | 867 MiB                     |

The single-threaded and threaded builds give the same numbers; in Node.js the threaded build has
no pool workers, so the per-thread stacks and scratch rows of a browser are not in them. The test
fails when the peak is more than 12.5 bytes per photo pixel (the budget of section 12.3) or more
than 768 MiB (three quarters of the shared memory). Phone memory is not measured yet
(`docs/testing/device-test-plan.md`, tests P6 to P9).

### 12.3 Performance targets

Engine targets. Evaluate them on representative mid-range Android and iOS devices. The native
numbers in the README are lab results on a desktop CPU.

| Operation                     | Target                |
| ----------------------------- | --------------------- |
| Scanner WASM download         | Under 2 MB compressed |
| Live detection resolution     | 640 × 480             |
| Document detection            | Under 33 ms           |
| Quality assessment            | Under 15 ms           |
| 12 MP perspective correction  | Under 500 ms          |
| 12 MP image enhancement       | Under 750 ms          |
| Single-page OCR               | Under 3 seconds       |
| 10-page PDF generation        | Under 3 seconds       |
| Vision processing peak memory | Under 150 MB          |
| Live detection frequency      | 15–30 FPS             |

OCR memory has a separate budget, because it depends on the model size.

Web targets, at the 75th percentile of field data:

| Metric                          | Target       | Check                         |
| ------------------------------- | ------------ | ----------------------------- |
| Largest Contentful Paint (LCP)  | 2.5 s or less | Field data (`web-vitals`)    |
| Interaction to Next Paint (INP) | 200 ms or less | Field data (`web-vitals`)   |
| Cumulative Layout Shift (CLS)   | 0.1 or less  | Field data (`web-vitals`)     |
| Lighthouse performance          | 0.9 or more  | Lighthouse CI, pre-push hook  |
| Lighthouse accessibility        | 1.0          | Lighthouse CI, pre-push hook  |
| Lighthouse best practices       | 1.0          | Lighthouse CI, pre-push hook  |

The app has no analytics (section 15), so field data must come from an opt-in, local-only report
or from test devices.

Desktop measurements, 2026-12-19, Apple M5 (10 cores, 24 GB, macOS 27.2.1). The machine was
not idle (load average 2.4 to 8.7). Phones are not measured yet; the device test plan
(`docs/testing/device-test-plan.md`, section 5) has the steps.

| Operation                     | Target                | Measured on the desktop                                  | Met on the desktop |
| ----------------------------- | --------------------- | -------------------------------------------------------- | ------------------ |
| Scanner WASM download         | Under 2 MB compressed | 906–943 KB gzip -9, by build                             | Yes                |
| Document detection            | Under 33 ms           | 10.5 ms native                                           | Yes                |
| Quality assessment            | Under 15 ms           | 1.1 ms native                                            | Yes                |
| 12 MP perspective correction  | Under 500 ms          | 98 ms native; 466 ms SIMD, 198 ms 4 threads (Chromium)   | Yes                |
| 12 MP image enhancement       | Under 750 ms          | 199 ms native; 213 ms SIMD, 224 ms 4 threads (Chromium)  | Yes                |
| 10-page PDF generation        | Under 3 seconds       | 4 ms (10 JPEG pages of 12 MP, SIMD build in Node.js)     | Yes                |
| Vision processing peak memory | Under 150 MB          | 8.4 bytes per photo pixel native (101 MB for 12 MP); 10.9 in WASM at 64 MP | Yes |
| Single-page OCR               | Under 3 seconds       | 13.8 s Chromium, 15.8 s WebKit; 4.1 s native, 1 thread (A4, 60 lines) | No |
| Live detection frequency      | 15–30 FPS             | Needs a phone camera                                     | –                  |

The native numbers come from `cargo bench -p scanner-engine` (Criterion median, one thread),
the browser numbers from `apps/web/scripts/bench-browser.ts` (median of 7 runs), the memory from
`crates/scanner-testkit/tests/memory.rs` and `crates/scanner-wasm/tests/largest_images.rs`.
Native auto enhancement varied from 181 to 227 ms in this run because of the load; on
2026-12-18 it was 125 ms. The OCR numbers come from `apps/web/scripts/bench-ocr.ts` (an A4 page at
300 dpi with 60 text lines; median of 3 to 5 runs) and `fastscan ocr` on the same page. The OCR
WASM module runs on one thread. PDF generation embeds JPEG pages without a new encode, so it does not
depend on the page size.

## 13. Local storage architecture

IndexedDB holds structured metadata. OPFS holds binary files. When OPFS is not available, binary
files go into an IndexedDB object store.

```text
OPFS/
├── documents/
│   └── {document-id}/
│       ├── pages/
│       │   └── {page-id}/
│       │       ├── original.jpg
│       │       ├── processed.jpg        processed-{revision}.jpg after a reprocess
│       │       └── thumbnail.jpg        thumbnail-{revision}.jpg after a reprocess
│       └── exports/
│           └── document.pdf
├── models/
│   ├── PP-OCRv5_mobile_det.onnx
│   ├── latin_PP-OCRv5_mobile_rec.onnx
│   └── ppocrv5_latin_dict.txt
└── temporary/
```

### 13.1 Data model

```ts
type Rotation = "none" | "clockwise90" | "half" | "counterClockwise90";
type DocumentType =
  | "receipt" | "invoice" | "contract" | "businessCard" | "book" | "handwrittenNote" | "other";

interface DocumentRecord {
  id: string;
  title: string;
  createdAt: Date;
  updatedAt: Date; // strictly increasing per change
  pageIds: string[]; // in page order
  tags: string[]; // trimmed, unique ignoring case, at most 20 of up to 40 characters
  folderId?: string; // at most one folder
  documentType?: DocumentType; // set by classification after OCR, or by the user
  documentTypeSource?: "auto" | "user"; // "user": classification does not change it
  documentTypeConfidence?: number; // 0..1, for an "auto" type
  receipt?: ReceiptData; // receipt fields, see section 13.5
  receiptSource?: "auto" | "user"; // "user": extraction does not change it
}

interface FolderRecord {
  id: string;
  name: string; // unique ignoring case, up to 80 characters
  createdAt: Date;
}

interface PageRecord {
  id: string;
  documentId: string;
  position: number;

  originalImagePath: string;
  processedImagePath: string;
  thumbnailPath: string;

  width: number;
  height: number;

  corners: Quadrilateral; // source-photo pixels
  rotation: Rotation;
  enhancement: EnhancementOptions;
  aspect?: PageAspect; // absent in pages stored before it was recorded
  dewarp?: "off" | "auto" | "on" | { uvdoc: number[] }; // absent means "off"

  ocr?: OcrResult; // set after processing when OCR is on; cleared when the page is processed again
  engineVersion: string;
}
```

Closed sets of values are union types or enums, never free strings. Values that come from outside
the code (stored JSON, form controls, WASM results) are parsed once where they enter, and invalid
values fall back to a default or give an error. Free strings are only for open sets: ids, titles,
tags and paths.

### 13.2 Consistency and recovery

The storage layer must support atomic metadata transactions, recovery after an interrupted write,
orphaned-file cleanup, schema migrations and storage quota monitoring.

Done:

- Each metadata change is one IndexedDB transaction.
- A new page writes its files first and its metadata last, so an interruption leaves only orphaned
  files. A cleanup pass deletes files that no metadata refers to.
- Schema migrations are additive and run in order in the `upgrade` handler.
- Timestamps are stored as `Date` values, which IndexedDB keeps and indexes natively. Schema
  version 2 converts the ISO 8601 strings of version 1.
- The settings screen shows the storage estimate and can request persistent storage. The app
  asks only when the user selects "Keep data on this device"
  (DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone).
- Eviction detection (DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone,
  `src/storage/health.ts`, `features/storage.feature`): at start-up, before the orphan clean-up, the
  app compares the metadata with the stored files. When pages refer to files that are gone, or when
  files of documents stay without any metadata, it shows a message with an "Open settings" action,
  and Settings shows "Stored files: Missing" with the advice to restore a backup. When the metadata
  is gone, the start-up clean-up does not run, so the files stay until the user decides.
- Storage quota: a write that fails because the quota is used up rejects with
  `StorageFullError` ("The storage on this device is full. Nothing was saved."), and rolls back:
  a new page deletes its files, a journaled operation deletes its `writes` and removes its entry.
  A backup import that stops after some documents rejects with `PartialImportError`, which says
  how many documents it restored; those documents stay.
- Operations that change or delete existing files (reprocess a page, delete a page, delete a
  document) go through a recoverable operation journal (`src/storage/journal.ts`), because
  IndexedDB and OPFS do not share transactions. Synchronization adds the kind `replaceDocument`
  (section 13.4). Schema version 3 adds the `journal` and `folders` stores and
  the `folderId` and `tags` (multi-entry) indexes on documents, and repairs `tags` of older records.
- Schema version 4 adds the full-text search index (`src/storage/search.ts`): a `search` store
  with one entry per document (title and tags) and one per page with recognized text, keyed by
  `[documentId, pageId]`. Each entry holds the distinct words of its text without case and
  diacritics ("Știință" becomes "stiinta"), and a multi-entry `terms` index on them is the
  inverted index: a word prefix is one key range. The migration indexes the stored records. Each
  change of a title, tags or page text, each delete and each backup import writes its entries in
  the same transaction as the records. The index is derived data: `rebuildSearchIndex` makes it
  again from the records, and a search that finds an entry without a record starts a rebuild.
  Measured with 1,000 pages of 250 words in `fake-indexeddb` (slower than a browser): a rare word
  takes about 1 ms, a prefix that matches every page about 0.4 s, and a full rebuild about 0.6 s.

Journal format:

```ts
interface JournalEntry {
  id: string; // operation id
  kind: "replacePage" | "deletePage" | "deleteDocument" | "replaceDocument";
  createdAt: string; // ISO 8601
  /** Files that the operation writes; deleted on rollback. */
  writes: string[];
  /** Files that the operation deletes; deleted on roll-forward. */
  deletes: string[];
  /** Metadata to apply in the final transaction. */
  metadata: unknown;
  /** True once the metadata transaction has committed. */
  committed: boolean;
}
```

Rules for the journal:

1. Store the entry in IndexedDB before the first file change.
2. Write the new files. They always have new paths, so no file that metadata refers to changes: a
   reprocessed page writes `processed-{revision}.jpg` and `thumbnail-{revision}.jpg`.
3. In one transaction, apply the metadata and mark the entry committed.
4. Delete the old files, then remove the entry.
5. At start-up, before any other storage operation, for each remaining entry: if the metadata
   transaction did not commit, delete the `writes` files; if it did, delete the `deletes` files.
   An entry whose files cannot be deleted stays for the next start.

An error that is not an interruption (for example a full disk) rolls back at once. Unit tests
interrupt each operation at each step and check that start-up recovery leaves exactly the files
that the metadata refers to. `tests/storage-health.test.ts` fills a storage quota during a new
page, a reprocessed page and a backup import, and checks the same.

Not tested yet: eviction and full storage on phones, and Safari's deletion of the data of sites
without user interaction for 7 days (device test plan, section 6).

### 13.3 Backup format

Browser storage is not guaranteed to be permanent. Users must be able to export a complete backup
and import it again. Status: done (Settings → Backups, `src/storage/backup.ts`, `features/backup.feature`).

A backup is one ZIP file with the extension `.fastscan.zip`:

```text
manifest.json
folders.json
documents/{document-id}/document.json
documents/{document-id}/pages/{page-id}/page.json
documents/{document-id}/pages/{page-id}/original.jpg
documents/{document-id}/pages/{page-id}/processed.jpg
```

The entries are stored without compression (JPEG does not compress further), with UTF-8 names and
no ZIP64, so `src/storage/zip.ts` reads and writes them without a third-party library. Timestamps
in the JSON files are ISO 8601 strings in UTC; import parses them into `Date` values.
`manifest.json` has the format name `fastscan-backup`, the format version (1), the app and engine
versions, the creation time, and for each file its path, byte size and SHA-256 digest.
`folders.json` holds the `FolderRecord` list, `document.json` a `DocumentRecord` and `page.json` a
`PageRecord`; import ignores the stored file paths. Thumbnails are not in the backup; the app makes
them again on import.

An archive is untrusted input. Before import changes stored data, it checks:

- Limits: archive at most 2 GB, 50 000 entries, central directory 16 MB, each JSON file 1 MB, each
  image 64 MB, 5 000 documents, 1 000 pages per document, 1 000 folders.
- Structure: every offset and size is inside the archive, entries do not overlap, no encryption or
  compression, no duplicate names, and every name matches the layout above with ids of
  `[A-Za-z0-9_-]{1,64}`.
- The archive holds exactly the manifest and the files it lists, with the listed sizes, and every
  SHA-256 digest matches.
- Every record parses: closed sets (rotation, enhancement mode, document type) are valid, numbers
  are finite, tags are normalized, ids match their directories, and each document lists exactly
  its pages.

The import behavior is in `apps/web/features/backup.feature`. When a document id or one of its
page ids is already stored, the user can also import a copy with new ids. A folder merges with
a stored folder that has the same id or the same name. Each document is written like a new page:
files first, metadata last in one transaction.

### 13.4 Synchronization

Status: done for WebDAV (for example Nextcloud), Google Drive and Dropbox. The behavior is in
`apps/web/features/sync.feature`. It runs against a fake WebDAV server, `oauth2-mock-server` for
the sign-in (it checks PKCE S256) and small in-memory Drive v3 and Dropbox v2 APIs
(`features/steps/fake-drive.ts`, `fake-dropbox.ts`). Playwright routes the real provider hosts to
them, so the app code does not change for the tests. Tests with real accounts are manual: do the
scenarios of the feature file with each provider on two devices.

Synchronization is optional. The app has no backend: the browser calls the storage provider
directly. Nothing leaves the device until the user connects a provider in Settings → Sync. Then
the app syncs at start, when the device comes online, when the app becomes visible again, every
ten minutes, and when the user selects "Sync now". Offline, changes wait; the next run finds them.

Code: `src/sync/` (engine, layout, state, providers, OAuth, controller) and
`src/storage/replica.ts` (the local side). The engine uses only two interfaces, so each provider
is one adapter:

```ts
interface RemoteStore {
  list(): Promise<{ path: string; etag: string; size: number }[]>; // recursive
  get(path: string): Promise<{ data: Blob; etag: string }>;
  put(path: string, data: Blob, ifMatch?: string | null): Promise<string>; // new etag
  delete(path: string, ifMatch?: string): Promise<void>;
}
```

`ifMatch` is a string (write only if the etag is equal), `null` (write only if the file does not
exist) or absent (always write). The etag is the WebDAV ETag, the Drive `version` or the Dropbox
`rev`. `LocalReplica` reads and writes documents with the storage rules of section 13.2.

Remote layout: the backup layout (section 13.3) as a folder, with one manifest per document:

```text
folders.json                                        FolderRecord[]
documents/{document-id}/manifest.json               backup manifest of this document's files
documents/{document-id}/document.json
documents/{document-id}/pages/{page-id}/page.json
documents/{document-id}/pages/{page-id}/original.jpg
documents/{document-id}/pages/{page-id}/processed.jpg
tombstones/{document-id}.json                       { format: "fastscan-tombstone", version: 1, documentId, deletedAt }
```

The JSON files have sorted keys, so two devices with the same document make the same bytes and
digests. A synced folder is also a restore source: a new device that connects to it gets every
document, and each document directory with its manifest is a valid one-document backup.

Algorithm, per document (the unit of change):

1. List the remote files. Merge `folders.json` three ways (a rename here wins over the remote
   name; a folder that one side deleted is deleted).
2. Compare three versions: local (`updatedAt`), remote (manifest etag) and the base, which is
   the version both sides had after the last sync. The base is in a separate IndexedDB database
   (`fastscan-sync`), so the document database schema does not change.
3. Only local changed: upload. Files that are already remote with the same digest are skipped.
   The manifest is written last, with `ifMatch` = base etag. It is the commit point.
4. Only remote changed: download. Files with a digest that is already local are not downloaded.
5. Both changed: if the files are equal, only record the base. Otherwise this is a conflict. The
   local version is kept as a copy "Title (conflict copy)" with new ids, the document id gets the
   remote version, and Settings → Sync lists the conflict. Nothing is silently overwritten.
6. Deletions: a local deletion writes a tombstone, then deletes the manifest with `ifMatch`, then
   the other files. A remote deletion deletes the local document only if it did not change. A
   deletion never wins over a change: the changed version stays or comes back, and the user sees
   a note. A tombstone also lets a device finish an interrupted deletion. Any device deletes a
   tombstone after 90 days.
7. At most 3 documents at the same time. A transient error (network, HTTP 408, 425, 429, 5xx)
   is tried again up to 5 times with exponential backoff and jitter, or after `Retry-After`. A
   refused sign-in stops the run. Another error stops only that document; the next run tries again.

Every download is untrusted input. The engine reads the manifest (at most 1 MB), refuses any
listed path outside the document's directory, downloads the files, and builds a one-document
backup archive. Then the backup checks (section 13.3: limits, structure, digests, records) run
before anything is stored. A file that does not match its digest means that another device is
writing the document; the engine waits for the next run.

Interruptions: the work list comes from stored state, so the next run resumes. An interrupted
upload has no manifest yet, so other devices do not see it; the next run skips the files that
are already there. An interrupted download changes nothing. A replaced local document goes
through the operation journal (`replaceDocument`, section 13.2). A conflict copy is made at most
once per pair of versions; only an interruption between the copy and its record can make a
second copy, and that loses no data.

Limits:

- Recognized text (OCR) is derived data and does not change `updatedAt` (section 13.2). It syncs
  with the next change of the document.
- Google Drive has no conditional writes. The adapter reads the file's version just before a
  conditional write. Two writes in that short time can still overwrite each other; the digests
  in the manifest make this visible, and the next run repairs it.
- Files without a manifest and without a tombstone (an upload that another device did not
  finish) stay until that device finishes the upload.

#### Providers

Each user sets up their own sync target at run time, in Settings → Sync. The deployment registers no
OAuth app and has no provider build settings, because the project owner wants each user to set up
their own sync target (DEC-20261218-sync-targets-set-up-by-each-user-at-run-time). No client secret
is in the app.

| Provider     | The user enters                                    | API and access                                                     |
| ------------ | -------------------------------------------------- | ------------------------------------------------------------------ |
| WebDAV       | HTTPS folder URL, user name, app password          | PROPFIND (`Depth: infinity`, else level by level), GET, PUT, DELETE, MKCOL; Basic authentication with an app password |
| Google Drive | OAuth client ID of their own Google Cloud client   | Drive API v3, scope `drive.file` only; a "fastscan" folder in My Drive marked with an app property |
| Dropbox      | App key of their own Dropbox app                   | API v2, App folder access (`Apps/<app name>/`)                     |

The app stores the client ID and app key in the `fastscan-sync` IndexedDB database (the `meta`
store, key `oauthClients`), not in `localStorage`. They are not secret. A disconnect keeps them,
so the user can connect again; "Forget" deletes them. The connection record keeps the client ID
that its tokens belong to. When the user changes or forgets the client ID of the connected
provider, the app disconnects first (it revokes the tokens and deletes the sync state).

Input checks (`src/sync/config.ts`):

- Google client ID: `<digits>-<letters and digits>.apps.googleusercontent.com`.
- Dropbox app key: 8 to 32 lower-case letters and digits.
- WebDAV folder URL: `https://` only, with no user name or password in the URL, and no query or
  fragment. The user name and the app password go in their own fields. Plain HTTP is accepted
  only for an origin in the test-only build variable `VITE_SYNC_TEST_ORIGINS` (section 15.1).

Google Drive and Dropbox use the OAuth 2.0 authorization code flow with PKCE (S256) and no
client secret. The redirect URI is the app's own URL, for GitHub Pages
`https://<user>.github.io/<repository>/` (with the last slash). Settings shows the exact
redirect URI, with a copy button, and the setup steps below. The app keeps the PKCE verifier,
the state and the client ID in `sessionStorage`, checks the state on return and removes the code
from the address bar.

Setup (each user does it once, in their own account):

- Google: in Google Cloud Console, make a project and enable the Google Drive API. Configure the
  OAuth consent screen with the scope `.../auth/drive.file` and add the account as a test user.
  Make an OAuth client of type "Web application", add the app origin
  (`https://<user>.github.io`) to "Authorized JavaScript origins" and the redirect URI to
  "Authorized redirect URIs". Enter the client ID in Settings → Sync.
- Dropbox: in the Dropbox App Console, make an app with "Scoped access" and "App folder". Give
  it the permissions `files.metadata.read`, `files.content.read` and `files.content.write`. Add
  the redirect URI under OAuth 2 → Redirect URIs, and allow PKCE ("Allow public clients").
  Enter the app key in Settings → Sync.
- WebDAV: the server must allow CORS from the app's origin:
  methods `PROPFIND, GET, PUT, DELETE, MKCOL, OPTIONS`; request headers `Authorization,
  Content-Type, Depth, If-Match, If-None-Match`; exposed response header `ETag`; and it must
  answer the preflight `OPTIONS` request without authentication. Nextcloud does not send these
  headers for WebDAV by itself; add them in the reverse proxy (nginx `add_header`, Apache
  `Header always set`) for `/remote.php/dav/`. The user makes an app password in Nextcloud →
  Personal settings → Security, and enters the folder URL
  `https://<server>/remote.php/dav/files/<user>/fastscan/`.

Disconnect revokes the token at Google (`oauth2.googleapis.com/revoke`) and Dropbox
(`auth/token/revoke`), then deletes the credentials and the sync state on this device. A WebDAV
app password cannot be revoked through WebDAV; the user deletes it on the server. The
documents stay on the device and in the remote folder.

### 13.5 Classification and receipt data

`scanner-extract` classifies a document and reads receipt fields from the OCR results. It runs on
the device, uses no model and gives the same result for the same input.

- **Classification** adds the weights of the cues that match: words in the six OCR languages
  (`BON FISCAL`, `Rechnung`, `Facture`, `Contract`, `TOTAL`, `TVA`…), patterns (a column of
  amounts, e-mail addresses, phone numbers, prose rows, chapter headings), the page shape (a page
  at least twice as tall as wide is a till roll; a landscape card-sized page is a business card)
  and the mean word confidence (low confidence points to handwriting). The highest score wins if
  it is at least 1.5; otherwise the type is `other`. The result lists every matched cue.
- **Receipt extraction** finds the merchant, tax id (CIF/CUI, USt-IdNr., P.IVA, NIF, VAT No),
  date, time, currency (RON/lei, EUR/€, USD/$, GBP/£, CHF), subtotal, total, tax lines (class
  letter, rate, amount), payment method and items (description, quantity, unit price, amount).
  Amounts are exact decimal strings and parse `1.234,56`, `1,234.56`, `1'234.56` and `1234,56`.
  Each value keeps the word boxes it was read from and a confidence.

The engine behavior is in `extraction/classification.feature` and `extraction/receipts.feature`,
the web app behavior in `apps/web/features/classification.feature`.

The web app classifies a document in the scanner worker each time the OCR worker stores the
text of one of its pages, and reads the receipt fields when the type is `receipt`. A type the
user chose and fields the user edited are not changed by a later analysis. The receipt fields can
also be copied and exported as JSON. The data is stored on the `DocumentRecord` (no schema
change), and backup import validates it. The CLI has
`fastscan classify` and `fastscan receipt`, which take images or an `--ocr` JSON file.

## 14. User interface specification

The interface is mobile-first and also works on a desktop.

Main flow:

1. **Library**: the user starts a scan, or imports or opens a photo.
2. **Camera**: the frame shows the detected edges. The status text says "Hold steady" while the
   document stays still; the camera then captures the page.
3. **Crop**: the user drags the corners and can turn the page.
4. **Edit**: the user picks an enhancement mode and compares it with the original.
5. **Document**: the user reviews, reorders and deletes pages, and exports or shares the PDF.

### 14.1 Primary screens

The screen behavior that `apps/web/features/` checks is not repeated here: camera, editor
sliders and comparison, folders and tags, search, OCR viewer, PNG export, backups, models and
sync. This table has only the functions without a feature file:

| Screen             | Functionality                                  | Status |
| ------------------ | ---------------------------------------------- | ------ |
| Document library   | List by last change                            | Done   |
| Camera             | Flash                                          | Done   |
| Crop editor        | Corner adjustment, rotation                    | Done   |
| Enhancement editor | Mode selection                                 | Done   |
| Document editor    | Reorder, delete and add pages                  | Done   |
| Export             | PDF download, JPEG share, JPEG quality setting | Done   |
| Settings           | Defaults, storage                              | Done   |

### 14.2 Accessibility

Every screen meets WCAG 2.2 level AA from the first release:

- Every control works with a keyboard and has a visible focus indicator.
- Every control has an accessible name.
- The corner editor has a keyboard alternative: focus a corner and move it with the arrow keys
  (done).
- Auto-capture status changes are announced through a live region (done).
- Touch targets are at least 44 × 44 CSS pixels.
- Text and controls meet the contrast ratios in light and dark mode.
- Animations respect `prefers-reduced-motion`.

Lighthouse accessibility must stay at 1.0 (section 12.3). Lighthouse finds only part of the
problems, so also test with a screen reader on iOS and Android in Phase 4.

## 15. Security and privacy

All document data stays on the device unless the user starts an export, a share or a
synchronization.

Requirements:

- A strict Content Security Policy (section 15.1).
- All application code and dependencies served from the app's own origin.
- No third-party analytics.
- Model integrity verification (section 8.3).
- Safe handling of untrusted input (`safety/untrusted_input.feature`): file format validation and
  resource limits on every input, and protection against decompression bombs and unbounded
  allocations. The decoder reads the image header and checks the limits before it allocates
  pixel memory.

Isolate, document and review all Rust `unsafe` code. The only `unsafe` code is in
`scanner-core/src/simd.rs`: four SIMD128 loads and stores on 16-byte arrays, each with a `SAFETY`
comment (`undocumented_unsafe_blocks` is denied). WASM provides a sandbox, but it does not remove
application-level security risks.

The security review of December 2026 is in
[`docs/security/review-2026-12.md`](../security/review-2026-12.md): its findings, their status,
the fuzzing runs and the dependency audit.

Web Share Target: any web page can send a form to `share-target`. The service worker rejects a
form whose referrer has another origin, but a page can hide its referrer. The worker accepts only
JPEG, PNG and WebP photos of up to 64 MiB, at most 50 and 512 MiB in total per share
(`src/lib/share-cache.ts`). The app imports a share only after the user confirms it, so such a
form cannot add a document without the user; it cannot read data. The residual risks are in
finding F2 of the security review.

Optional encrypted storage can come later, with an explicit threat model and key-management design.

Sync credentials (section 13.4): OAuth tokens and WebDAV app passwords are stored only on the
device, in the `fastscan-sync` IndexedDB database, never in a URL or in logs. Threat model:

- Any script that runs on the app's origin can read them. The strict CSP (no inline or foreign
  scripts, section 15.1) and the absence of third-party code are the protection.
- A person with access to the unlocked device or the browser profile can read them. The device
  lock and the browser profile are the protection; the app does not encrypt them, because the
  key would have to be on the same device.
- Scopes are as small as the providers allow: Google `drive.file` (only the app's own files),
  Dropbox App folder, and a WebDAV app password that the user can revoke on the server.
- A refresh token lets a thief use the storage until the user disconnects or revokes the app in
  the provider's account settings.
- The remote storage is not trusted: everything downloaded is checked as untrusted input. The
  data at the provider is not end-to-end encrypted; the provider can read it.

### 15.1 Content Security Policy

The production build has this policy in a `<meta>` tag directly after `<meta charset>`:

```text
default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self';
img-src 'self' blob:; media-src 'self' blob:; connect-src 'self' https:; worker-src 'self';
manifest-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'
```

`src/lib/csp.ts` builds the policy. `connect-src` is `'self' https:`: the page can connect to its
own origin and to any HTTPS host. The reason is that the project owner wants each user to set up
their own sync target, and the deployment does not register OAuth apps (section 13.4,
DEC-20261218-sync-targets-set-up-by-each-user-at-run-time). The WebDAV server, and the Google and
Dropbox API hosts, are known only at run time, and a `<meta>` policy cannot change at run time.
GitHub Pages cannot send a different header per user.

Security trade-off: `connect-src https:` does not stop an injected script from sending data to
any HTTPS host. The policy still blocks inline, `eval` and foreign scripts (`script-src`), so a
script injection is the risk that it no longer limits, not one that it makes possible. Plain
HTTP, `ws:` and other schemes stay blocked. A deployment that does not need user-configured sync
can go back to an exact host list in `src/lib/csp.ts`.

Test builds only: `VITE_SYNC_TEST_ORIGINS` adds plain-HTTP origins on `localhost`, `127.0.0.1`
or `[::1]` (the fake WebDAV server of the tests, `http://127.0.0.1:4181`). The build fails on any
other value. Only `playwright.config.ts` sets it; production builds do not. The checked
behavior of the policy is in `apps/web/features/security.feature`.

The sign-in pages of Google and Dropbox open as top-level navigations, which `connect-src` does
not control.

GitHub Pages cannot send custom response headers. Thus a `<meta>` tag is the only way to set the
policy, and `frame-ancestors` and CSP violation reports are not available on the current host.
To get them, move to a host that can set headers.

COOP (`same-origin`) and COEP (`require-corp`), which the parallel WASM build needs, come from the
service worker: it adds them to every response that it serves (section 11.2). A page that the
service worker does not serve, such as the first visit before the one-time reload, is not
cross-origin isolated and uses the SIMD build. `public/isolate.js` is a same-origin file, so
`script-src 'self'` allows it.

## 16. Testing strategy

| Test category           | Tool or approach                                  | Status  |
| ----------------------- | ------------------------------------------------- | ------- |
| Behavior specifications | Gherkin features run by cucumber-rs (16.1)        | Done    |
| Rust unit tests         | cargo-nextest                                     | Done    |
| Property-based tests    | proptest                                          | Done    |
| Native benchmarks       | Criterion                                         | Done    |
| Web unit tests          | Vitest                                            | Done    |
| Browser behavior        | Gherkin features run by playwright-bdd (16.1)     | Done    |
| Web budgets             | Lighthouse CI                                     | Done    |
| WASM tests              | wasm-bindgen-test                                 | Done    |
| Mobile compatibility    | Physical Android and iOS devices (`docs/testing/device-test-plan.md`) | Planned |
| Visual regression       | Golden image comparisons                          | Done    |
| Memory regression       | Repeated scan stress tests; largest photos in WASM | Done    |
| Fuzzing                 | cargo-fuzz on the decoder, the PDF writer and the PDF reader | Done    |
| Dependency auditing     | cargo-deny                                        | Done    |
| PDF validation          | Independent PDF parsers                           | Done    |
| OCR evaluation          | CER and WER on real receipt photos (16.2)         | Done    |
| Real-photo evaluation   | `fastscan-eval` on public datasets (16.2, 16.3)   | Done    |

### 16.1 Behavior specifications

The behavior that users and reviewers must agree on is written in Gherkin in
`crates/scanner-features/features/`, one directory per product area. The directory is the list
of areas and feature files.

Rules:

- Each area is one Cucumber test target with its own World and one step file.
- Scenarios describe what the product does, not how the code does it.
- Steps return `Result`; a step without a match fails the run (`fail_on_skipped`).
- Unit, property and fuzz tests stay as plain `#[test]` functions.
- cargo-nextest cannot run Cucumber targets. `mise run test` and the pre-push hook run them with
  `cargo test -p scanner-features --tests`.

Browser behavior is in `apps/web/features/`, one feature file per area, run by playwright-bdd
against the production build.

`bddgen` turns the features into Playwright tests in `.features-gen/` (not committed). The step
definitions are in `apps/web/features/steps/`. The `page` fixture fails every scenario on a CSP
violation. Chromium's fake camera plays a generated still video
(`features/steps/fake-camera.ts`) of a page on a dark desk. Run them with `pnpm test:pwa`; the
pre-push hook runs them too.

A change to a P0 or P1 requirement starts with a change to its feature file.

### 16.2 Computer vision test dataset

The fixture dataset must include receipts, contracts, invoices, books, business cards, handwritten
notes and printed documents under different lighting conditions.

The variations must include perspective distortion, motion blur, glare, shadows, low contrast,
cluttered backgrounds, partially visible documents and several documents in one frame.

Status: partly done (DEC-20261219-real-photo-evaluation-with-public-datasets). The datasets and the
reasons for them are in `docs/research/real-photo-datasets.md`; `fixtures/real/README.md` gives the
sources and the attribution.

| Set                              | In git | Images | Expected output                     | Covers                                                    |
| -------------------------------- | ------ | -----: | ----------------------------------- | --------------------------------------------------------- |
| SmartDoc 2015 ch. 1 (CC BY 4.0)  | 30     | 24,889 | Corners, flat reference page        | Datasheets, letters, magazines, papers, patents, tax forms; perspective, motion and focus blur, low contrast, clutter, partly covered pages |
| CORD v2 (CC BY 4.0)              | 10     | 1,000  | Text                                | Receipts under shop lighting                              |
| UVDoc benchmark (no licence)     | 0      | 50     | Flat page                           | Curved and crumpled pages                                 |

The full SmartDoc and UVDoc sets download with `mise run eval-full smartdoc|uvdoc` (SHA-256 in
`fixtures/real/datasets.json`). Not covered yet: business cards, handwritten notes, several
documents in one frame, and invoices as a type of their own. The synthetic photos stay for the
golden image test.

### 16.3 Quality metrics

`fastscan-eval run` measures each sample (`mise run eval` on `fixtures/real/`, results in
`fixtures/real/RESULTS.md`). Measured on 2026-12-19, native release build, Apple M5:

| Metric                  | Purpose                      | How it is measured                                                    | Measured (full set)                  |
| ----------------------- | ---------------------------- | --------------------------------------------------------------------- | ------------------------------------ |
| Intersection over Union | Document boundary accuracy   | In photo pixels, and in the page frame (SmartDoc document-frame IoU)  | SmartDoc: 0.941; page frame 0.940, 89.2 % at 0.9 or more |
| Normalized corner error | Corner localization accuracy | Largest corner distance over the photo diagonal, corners renamed to match | SmartDoc: median 0.003           |
| Character error rate    | OCR accuracy                 | Edit distance over reference characters, whitespace normalized, rows top to bottom | CORD: 0.068 photo, 0.076 page |
| Word error rate         | OCR accuracy                 | The same over words                                                   | CORD: 0.170 photo, 0.206 page        |
| SSIM                    | Image regression comparison  | Luma against the flat reference at 598,400 pixels at most (DocUNet size); also the golden image test | SmartDoc: 0.521, true corners 0.558; UVDoc: 0.458 |
| False auto-capture rate | Capture reliability          | SmartDoc clips through `AutoCapture`; a capture with page-frame IoU below 0.9 is false | No capture in 24,889 frames |
| P50/P95 latency         | Processing responsiveness    | `detect_photo` and `scan` per photo                                   | SmartDoc (1080p): 15 / 22 ms         |
| Peak memory             | Resource efficiency          | Peak heap of the same steps (counting allocator); also the memory regression test | SmartDoc: 16 MiB       |

The receipt CER was 0.138 on the photo and 0.418 on the page before these OCR changes:

| Change                                                                                     | CER photo | CER page |
| ------------------------------------------------------------------------------------------ | --------: | -------: |
| Before                                                                                     | 0.138     | 0.418    |
| Exact convex hull for the line rectangle (the rten function lost lines with collinear points) | 0.123  | 0.418    |
| Crop of a tilted line along its own axes                                                   | 0.119     | 0.420    |
| Drop of lines with a mean score below 0.5 (PaddleOCR `drop_score`)                         | 0.110     | 0.407    |
| Box score in the rotated rectangle (PaddleOCR `box_score_fast`)                            | 0.102     | 0.281    |
| Contrast stretch of the detection input (5 % to black and to white, black point 0.4 or less) | 0.068   | 0.288    |

Most of the remaining photo errors are in the expected text, not in the OCR: CORD leaves out
printed text (for example `CUSTOMER INFO` and the dots before the amounts) and has some wrong
characters (`IVANGGO` for `MANGGO`). The page CER is higher than the photo CER because the page detection cuts some curled
receipts. The first color detector gave 0.161 page CER. The two-scale detector gives 0.076.

SmartDoc pages fill 5 % to 24 % of the frame, under the 30 % that automatic capture needs, so
the false auto-capture rate is not measured yet. The CORD values come from the 10 receipts in
`fixtures/real/`.

The first baseline (detection on luminance only) had these SmartDoc values: page-frame IoU 0.310,
16.5 % at 0.9 or more, median corner error 0.343, SSIM 0.475. On a pale desk, it took the desk
for the page. The color planes and the new candidate ranking (section 6.2) found most of these
pages. Page-frame IoU per SmartDoc background:

| Background | Frames | Page-frame IoU | Conditions                                         |
| ---------- | -----: | -------------: | -------------------------------------------------- |
| 1          | 633    | 0.975          | Wood desk                                          |
| 2          | 613    | 0.966          | Pale gray table                                    |
| 3          | 609    | 0.981          | Pale desk                                          |
| 4          | 430    | 0.961          | Pale desk at almost the same luminance as the page |
| 5          | 270    | 0.675          | Desk with other objects, a cable on the page, a second page under the page |

Remaining failures of detection:

- Clutter (background 5): a magazine or the stack of pages can get a higher score than the top
  page, and a cable across the page can split its outline.
- Pages that touch the photo border get a lower score, because a side on the border is usually a
  desk edge.
- A receipt that is curled or crumpled can give a wrong quadrilateral (CORD, UVDoc).

## 17. Development roadmap

| Phase | Name                      | Duration  | Scope                                                                          | Status      |
| ----- | ------------------------- | --------- | ------------------------------------------------------------------------------ | ----------- |
| 0     | Technical validation      | 1 week    | Rust WASM build, browser camera, image processing, OCR fit, memory use         | Done, except OCR speed; phone memory waits for devices |
| 1     | Scanning engine           | 2–3 weeks | Image buffers, detection, geometry, quality assessment, enhancement            | Done        |
| 2     | PWA scanning experience   | 2 weeks   | Camera UI, auto-capture, corner editor, multi-page documents, persistence      | Done        |
| 3     | PDF and OCR               | 2–3 weeks | Local OCR, model management, PDF generation, searchable text layer             | Done        |
| 4     | Production hardening      | 2 weeks   | Physical devices, performance, storage recovery, security                      | In progress |
| 5     | Advanced scanning         | 4–8 weeks | Curved pages, classification, structured data extraction                       | Done        |

Accessibility is not a Phase 4 item. Each phase must meet section 14.2.

Phase 0 status (checked on 2026-12-19, `docs/testing/simulator-results-2026-12-19.md`):

- OCR fit: the OCR module (697 KB gzip) and the models (11.9 MB gzip) load and work offline in
  Chromium, Firefox, WebKit and iOS Safari 26.5 (simulator), with the same text. The speed does
  not meet section 12.3: an A4 page with 60 text lines takes 13.8 to 15.8 s in a browser on an
  Apple M5, and 15.6 s in the iOS simulator. The target is 3 s. The native build takes 4.1 s on
  one thread. The OCR peak memory is about 500 MB (513 MB Safari process, 415 MB native).
- Mobile memory: in the iOS simulator, the installed app (Threads build) uses at most 397 MB to
  import a 64 MP photo and 646 MB to save it and recognize its text (process footprint). These
  numbers are below the 1 GiB shared memory of the threaded build. A simulator does not apply
  the memory limit of a phone, so the limit on a phone is not known yet (device test plan, P6
  to P9).

Phase 4 status (GitHub issue #7):

- Done: storage eviction detection and full-storage handling (section 13.2,
  DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone); the largest photos in
  every WASM build, the photo memory bound of the scanner worker and the recovery after a trap
  (section 12.2); the security review with its fixes (section 15); the desktop measurements of the
  performance targets (section 12.3); the device test plan (`docs/testing/device-test-plan.md`).
- Done in the iOS simulator (iPhone 17, iOS 26.5, Safari 26.5): the tests of the device test
  plan that need no camera, no screen reader and no phone memory limit
  (`docs/testing/simulator-results-2026-12-19.md`). They found two bugs, both fixed: the library
  did not open in iOS Safari 26.5 (a `nextunique` IndexedDB cursor fails), and an offline import
  waited forever (the pool workers of the threaded build do not load offline in Safari; the app
  now uses the SIMD build after 10 s).
- Waits for physical devices: the camera tests, VoiceOver and TalkBack, Android Chrome, the
  minimum versions of section 2.3, phone memory and the phone performance targets.

Estimated effort for one experienced engineer:

| Milestone                       | Cumulative effort |
| ------------------------------- | ----------------- |
| Technical prototype             | 1 week            |
| Working scanning engine         | 3–4 weeks         |
| Functional PWA MVP              | 5–6 weeks         |
| OCR-enabled application         | 7–9 weeks         |
| Production-ready application    | 9–11 weeks        |
| Advanced commercial alternative | 13–19 weeks       |

These estimates assume that existing libraries do much of the work. They do not promise feature
parity with Adobe Scan.

## 18. Architectural decisions

Status: done. The decision records are files in [`docs/decisions/`](../decisions/README.md), one
per decision, with context, decision, consequences and alternatives considered. Each record has
the ID `DEC-YYYYMMDD-slug`. [criv](https://github.com/TudorAndrei/criv) links each record to the
code that it governs (`governs:` globs and `targets:` symbols). `criv check` fails when a link no
longer resolves. Some records have ast-grep `policy:` patterns; `criv enforce` blocks a commit or
a push that breaks one. The hk hooks run both (`hk.pkl`).

| Decision record | Decision |
| --------------- | -------- |
| [DEC-20261218-claim-pdf-a-only-after-an-independent-validator-accepts-the-file](../decisions/20261218-claim-pdf-a-only-after-an-independent-validator-accepts-the-file.md) | Claim PDF/A only after an independent validator accepts the file |
| [DEC-20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges](../decisions/20261218-curved-book-pages-corrected-with-a-cylinder-model-from-the-page-edges.md) | Curved book pages corrected with a cylinder model from the page edges |
| [DEC-20261218-deterministic-rules-for-document-classification-and-receipt-extraction](../decisions/20261218-deterministic-rules-for-document-classification-and-receipt-extraction.md) | Deterministic rules for document classification and receipt extraction |
| [DEC-20261218-full-text-search-as-an-inverted-index-in-indexeddb](../decisions/20261218-full-text-search-as-an-inverted-index-in-indexeddb.md) | Full-text search as an inverted index in IndexedDB |
| [DEC-20261218-gherkin-features-as-the-executable-specification](../decisions/20261218-gherkin-features-as-the-executable-specification.md) | Gherkin features as the executable specification |
| [DEC-20261218-indexeddb-for-metadata-opfs-for-binary-files](../decisions/20261218-indexeddb-for-metadata-opfs-for-binary-files.md) | IndexedDB for metadata, OPFS for binary files |
| [DEC-20261218-local-first-operation-without-a-backend-hosted-on-github-pages](../decisions/20261218-local-first-operation-without-a-backend-hosted-on-github-pages.md) | Local-first operation without a backend, hosted on GitHub Pages |
| [DEC-20261218-non-destructive-image-editing](../decisions/20261218-non-destructive-image-editing.md) | Non-destructive image editing |
| [DEC-20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified](../decisions/20261218-ocr-models-downloaded-on-demand-from-the-same-origin-and-verified.md) | OCR models downloaded on demand from the same origin and verified |
| [DEC-20261218-ocr-with-paddleocr-pp-ocrv5-on-rten](../decisions/20261218-ocr-with-paddleocr-pp-ocrv5-on-rten.md) | OCR with PaddleOCR PP-OCRv5 on rten |
| [DEC-20261218-pdf-writer-to-write-pdfs-lopdf-to-change-and-to-check-them](../decisions/20261218-pdf-writer-to-write-pdfs-lopdf-to-change-and-to-check-them.md) | pdf-writer to write PDFs, lopdf to change and to check them |
| [DEC-20261218-provider-agnostic-synchronization-over-the-backup-layout](../decisions/20261218-provider-agnostic-synchronization-over-the-backup-layout.md) | Provider-agnostic synchronization over the backup layout |
| [DEC-20261218-pure-rust-computer-vision-dependencies](../decisions/20261218-pure-rust-computer-vision-dependencies.md) | Pure Rust computer vision dependencies |
| [DEC-20261218-recoverable-operation-journal-for-file-changes](../decisions/20261218-recoverable-operation-journal-for-file-changes.md) | Recoverable operation journal for file changes |
| [DEC-20261218-rust-engine-webassembly-in-the-browser-native-for-the-cli](../decisions/20261218-rust-engine-webassembly-in-the-browser-native-for-the-cli.md) | Rust engine, WebAssembly in the browser, native for the CLI |
| [DEC-20261218-separate-ocr-webassembly-module-and-ocr-worker](../decisions/20261218-separate-ocr-webassembly-module-and-ocr-worker.md) | Separate OCR WebAssembly module and OCR worker |
| [DEC-20261218-skrifa-and-subsetter-with-a-noto-sans-subset-for-the-pdf-text-layer](../decisions/20261218-skrifa-and-subsetter-with-a-noto-sans-subset-for-the-pdf-text-layer.md) | skrifa and subsetter with a Noto Sans subset for the PDF text layer |
| [DEC-20261218-svelte-5-for-the-pwa](../decisions/20261218-svelte-5-for-the-pwa.md) | Svelte 5 for the PWA |
| [DEC-20261218-sync-targets-set-up-by-each-user-at-run-time](../decisions/20261218-sync-targets-set-up-by-each-user-at-run-time.md) | Sync targets set up by each user at run time |
| [DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker](../decisions/20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker.md) | Threaded WASM build, cross-origin isolated by the service worker |
| [DEC-20261218-web-workers-for-engine-calls](../decisions/20261218-web-workers-for-engine-calls.md) | Web Workers for engine calls |
| [DEC-20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines](../decisions/20261219-curved-pages-without-visible-edges-corrected-from-their-text-lines.md) | Curved pages without visible edges corrected from their text lines |
| [DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone](../decisions/20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone.md) | Detect storage eviction and keep files whose metadata is gone |
| [DEC-20261219-no-ocr-fallback-engine-and-no-ml-document-detection](../decisions/20261219-no-ocr-fallback-engine-and-no-ml-document-detection.md) | No OCR fallback engine and no ML document detection |
| [DEC-20261219-real-photo-evaluation-with-public-datasets](../decisions/20261219-real-photo-evaluation-with-public-datasets.md) | Real-photo evaluation with public datasets |
| [DEC-20261223-simd128-and-threaded-scanner-wasm-builds-without-a-baseline-build](../decisions/20261223-simd128-and-threaded-scanner-wasm-builds-without-a-baseline-build.md) | SIMD128 and threaded scanner WASM builds without a baseline build |

## 19. Implementation strategy

The most important decision: fastscan is **a local-first PWA whose document processing is a
portable Rust engine**. The engine runs as WebAssembly in the PWA, and natively in the CLI for
development, tests and evaluation. The engine has no browser dependencies, so it is tested without
a browser.

| Concern          | Choice                                   |
| ---------------- | ---------------------------------------- |
| Computer vision  | Rust, imageproc                          |
| Geometry         | nalgebra                                 |
| Image processing | image                                    |
| OCR              | PaddleOCR PP-OCRv5 on rten               |
| PDF generation   | pdf-writer                               |
| WASM bindings    | wasm-bindgen                             |
| Optimization     | SIMD128, rayon threads when isolated     |
| Concurrency      | Web Workers                              |
| Frontend         | Svelte 5, TypeScript                     |
| Storage          | OPFS and IndexedDB                       |
| Build            | Cargo, Vite, mise, hk                    |
| Deployment       | Static hosting (GitHub Pages)            |
| Backend          | None                                     |

### 19.1 Outstanding technical risks

| Risk                                                  | Severity |
| ----------------------------------------------------- | -------- |
| OCR accuracy on real photos and the ț recognition gap (receipt CER 0.068 on the photo, 0.076 on the scanned page) | High     |
| iOS camera capture quality and API restrictions       | High     |
| Mobile WASM memory limits (64 MP fits 1 GiB on desktop; phones not tested) | High |
| Robust document detection in difficult conditions (SmartDoc page-frame IoU 0.31) | High     |
| Searchable PDF Unicode text positioning               | Medium   |
| Browser storage eviction (detected and reported; phones not tested) | Low |
| WASM binary and model download sizes                  | Medium   |
| Cross-browser SIMD and threading behavior             | Medium   |
| No response headers on GitHub Pages                   | Medium   |

The severity of a risk that only devices can confirm changes after the device tests.
