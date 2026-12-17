# **Technical specification — Rust WASM Document Scanner**

**Version:** 0.1.0\
**Product:** Local-first document scanning PWA\
**Core language:** Rust\
**Execution target:** WebAssembly + native\
**Reference products:** CamScanner, Adobe Scan, Microsoft Lens

## **1. Product overview**

Build a cross-platform, offline-first document scanning application that transforms photographs of physical documents into high-quality, searchable digital documents.

The application will use a specialized computer vision engine written in Rust and compiled to WebAssembly. All document processing, OCR and PDF generation should execute locally on the user's device.

The scanning engine must remain independent of browser APIs, allowing it to be distributed as:

- A browser-compatible WASM module.
- A native command-line application.
- An embeddable scanning SDK.
- A native mobile or desktop library.
- A server-side document processing library.

The PWA will be the first application built on top of this engine.

## **2. Product requirements**

### **2.1 Functional requirements**

| Feature                               | Priority |
| ------------------------------------- | -------- |
| Live camera preview                   | P0       |
| Real-time document boundary detection | P0       |
| Automatic document capture            | P0       |
| Manual corner adjustment              | P0       |
| Perspective correction                | P0       |
| Image enhancement                     | P0       |
| Multi-page document scanning          | P0       |
| PDF export                            | P0       |
| Offline functionality                 | P0       |
| Local document management             | P0       |
| OCR                                   | P1       |
| Searchable PDF generation             | P1       |
| Full-text document search             | P1       |
| Shadow removal                        | P1       |
| Document classification               | P2       |
| Receipt data extraction               | P2       |
| Curved book page correction           | P2       |
| External storage synchronization      | P2       |
| Handwriting recognition               | P3       |

P0 represents MVP requirements. P1 represents requirements for the first stable release.

### **2.2 Non-functional requirements**

- No mandatory backend infrastructure.
- No mandatory user registration.
- No external transmission of scanned documents.
- Full offline functionality after initial installation and required model downloads.
- Support for Android, iOS and desktop browsers.
- Deterministic image processing where possible.
- Memory-efficient processing of high-resolution photographs.
- Portable, independently testable Rust core.
- No proprietary runtime dependencies.

## **3. System architecture**

## **Progressive Web Application**

TypeScript · React · Vite

Camera

Scanner UI

Document library

PDF viewer

Settings

Search

Typed SDK · Transferable buffers

### **Web Worker Pool**

**Vision worker**

Real-time detection

**Processing worker**

Full-resolution images

**OCR worker**

Text recognition

**Export worker**

PDF generation

## **Rust Scanner Engine**

WebAssembly · SIMD · wasm-bindgen

scanner-core

scanner-vision

scanner-geometry

scanner-enhance

scanner-quality

scanner-codecs

scanner-ocr

scanner-pdf

Platform-independent Rust libraries

**IndexedDB**

Metadata and search indexes

**OPFS**

Images, PDFs and models

The architecture separates browser integration from computational workloads. Rust owns image processing and document generation; the frontend owns application state, persistence and user interaction.

## **4. Technology stack**

### **4.1 Rust dependencies**

| Library                                                                                      | Responsibility                                   |
| -------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| [image](https://github.com/image-rs/image?utm_source=chatgpt.com)                            | Image representation and codecs                  |
| [imageproc](https://github.com/image-rs/imageproc?utm_source=chatgpt.com)                    | Computer vision primitives                       |
| [nalgebra](https://github.com/dimforge/nalgebra?utm_source=chatgpt.com)                      | Linear algebra and homography                    |
| [photon](https://github.com/silvia-odwyer/photon?utm_source=chatgpt.com)                     | Image enhancement reference and optional filters |
| [fast_image_resize](https://github.com/Cykooz/fast_image_resize?utm_source=chatgpt.com)      | Optimized image resizing                         |
| [rten](https://github.com/robertknight/rten?utm_source=chatgpt.com)                          | Neural network inference                         |
| [ocrs](https://github.com/robertknight/ocrs?utm_source=chatgpt.com)                          | Local OCR                                        |
| [pdf-writer](https://github.com/typst/pdf-writer?utm_source=chatgpt.com)                     | Low-level PDF generation                         |
| [lopdf](https://github.com/J-F-Liu/lopdf?utm_source=chatgpt.com)                             | PDF manipulation                                 |
| [ttf-parser](https://github.com/harfbuzz/ttf-parser?utm_source=chatgpt.com)                  | Font parsing                                     |
| [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen?utm_source=chatgpt.com)          | WASM bindings                                    |
| [serde](https://github.com/serde-rs/serde?utm_source=chatgpt.com)                            | Metadata serialization                           |
| [thiserror](https://github.com/dtolnay/thiserror?utm_source=chatgpt.com)                     | Typed errors                                     |
| [rayon](https://github.com/rayon-rs/rayon?utm_source=chatgpt.com)                            | Optional parallel processing                     |
| [wasm-bindgen-rayon](https://github.com/RReverser/wasm-bindgen-rayon?utm_source=chatgpt.com) | Optional WASM multithreading                     |
| [criterion](https://github.com/bheisler/criterion.rs?utm_source=chatgpt.com)                 | Native benchmarking                              |
| [proptest](https://github.com/proptest-rs/proptest?utm_source=chatgpt.com)                   | Property-based testing                           |

Dependencies should be introduced incrementally. In particular, avoid including multiple image processing libraries that duplicate functionality.

**OpenCV will not be a mandatory dependency.** The engine should prioritize pure Rust implementations to simplify compilation, reduce binary size and eliminate unnecessary C++ dependencies.

### **4.2 Frontend dependencies**

| Component            | Technology      |
| -------------------- | --------------- |
| Language             | TypeScript      |
| UI framework         | React           |
| Build system         | Vite            |
| Styling              | Tailwind CSS    |
| UI components        | shadcn/ui       |
| PWA integration      | vite-plugin-pwa |
| Worker communication | Comlink         |
| Metadata storage     | Dexie.js        |
| Binary storage       | OPFS            |
| PDF preview          | PDF.js          |
| Schema validation    | Zod             |

The frontend could alternatively be implemented using Gleam and Lustre without changing the Rust engine.

## **5. Repository structure**

Use a Cargo workspace alongside a frontend package workspace.

```
scanner/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── mise.toml
├── pnpm-workspace.yaml
│
├── crates/
│   ├── scanner-core/
│   ├── scanner-vision/
│   ├── scanner-geometry/
│   ├── scanner-enhance/
│   ├── scanner-quality/
│   ├── scanner-codecs/
│   ├── scanner-ocr/
│   ├── scanner-pdf/
│   ├── scanner-engine/
│   ├── scanner-wasm/
│   └── scanner-cli/
│
├── apps/
│   └── web/
│       ├── src/
│       │   ├── camera/
│       │   ├── scanner/
│       │   ├── documents/
│       │   ├── editor/
│       │   ├── storage/
│       │   ├── workers/
│       │   └── components/
│       └── public/
│
├── packages/
│   ├── scanner-sdk/
│   ├── scanner-worker/
│   └── scanner-types/
│
├── models/
│   ├── detection/
│   ├── recognition/
│   └── dewarping/
│
├── benchmarks/
├── fixtures/
│   ├── documents/
│   ├── receipts/
│   ├── books/
│   └── golden-images/
│
├── tests/
│   ├── integration/
│   ├── browser/
│   └── visual/
│
└── docs/
    ├── architecture/
    ├── algorithms/
    ├── specifications/
    └── adr/
```

### **5.1 Crate responsibilities**

| Crate              | Responsibility                                  |
| ------------------ | ----------------------------------------------- |
| `scanner-core`     | Shared types, buffers, errors and configuration |
| `scanner-vision`   | Document detection and segmentation             |
| `scanner-geometry` | Homography, interpolation and transformations   |
| `scanner-enhance`  | Filters and illumination correction             |
| `scanner-quality`  | Blur, glare and capture quality                 |
| `scanner-codecs`   | Image decoding, encoding and compression        |
| `scanner-ocr`      | Text detection and recognition                  |
| `scanner-pdf`      | PDF and searchable PDF generation               |
| `scanner-engine`   | Pipeline orchestration                          |
| `scanner-wasm`     | Browser-compatible WASM interface               |
| `scanner-cli`      | Native CLI and development utilities            |

Only `scanner-wasm` should depend on browser-specific bindings.

## **6. Document scanning pipeline**

1. Acquire camera frame
2. Downscale for real-time analysis
3. Detect document boundaries
4. Evaluate capture quality and stability
5. Capture high-resolution photograph
6. Refine document boundaries
7. Apply perspective transformation
8. Correct illumination and enhance image
9. Perform OCR when enabled
10. Persist processed page and metadata
11. Generate and export PDF

### **6.1 Camera acquisition**

The browser layer will use:

- `navigator.mediaDevices.getUserMedia()`
- `MediaStreamTrack.getCapabilities()`
- `MediaStreamTrack.applyConstraints()`
- `ImageCapture.takePhoto()` where supported
- Canvas-based capture as a fallback

The camera should prefer the rear-facing camera and expose resolution, zoom, focus and torch controls where supported.

The live detection stream should operate independently from the final image capture resolution.

### **6.2 Document boundary detection**

The initial implementation should use classical computer vision.

| Stage                 | Algorithm                          |
| --------------------- | ---------------------------------- |
| Downscaling           | Bilinear or area interpolation     |
| Grayscale conversion  | Weighted RGB conversion            |
| Noise reduction       | Gaussian blur                      |
| Edge detection        | Canny or Sobel                     |
| Edge connection       | Morphological closing              |
| Contour extraction    | Border following                   |
| Polygon approximation | Douglas–Peucker                    |
| Candidate filtering   | Convex quadrilateral detection     |
| Candidate ranking     | Area, geometry and edge confidence |
| Temporal smoothing    | Exponential moving average         |

The engine must return multiple ranked document candidates when appropriate.

Each candidate should contain its four corners, confidence score, area ratio and geometric quality.

### **6.3 Automatic capture**

Automatic capture should be implemented as a state machine.

Initial capture thresholds should be configurable.

| Metric               | Initial target               |
| -------------------- | ---------------------------- |
| Detection confidence | Above 85%                    |
| Document stability   | 500 ms                       |
| Corner displacement  | Below 2% of frame dimensions |
| Document area        | Above 30% of frame           |
| Blur                 | Calibrated threshold         |
| Glare                | Below configurable threshold |
| Capture cooldown     | 1 second                     |

These thresholds are starting assumptions and must be calibrated using real-world photographs.

### **6.4 Perspective correction**

The geometry module must calculate a homography between the detected quadrilateral and a rectangular output plane.

\\[ \begin{bmatrix} x'\\\y'\\\w' \end{bmatrix} = H \begin{bmatrix} x\\\y\\\1 \end{bmatrix} \\]

The final pixel coordinates are:

\\[ u=\frac{x'}{w'},\qquad v=\frac{y'}{w'} \\]

Implementation requirements include normalized coordinate handling, inverse mapping, bilinear interpolation, optional bicubic interpolation, automatic output dimension estimation and bounds validation.

Supported output aspect ratios should include automatic, A4, A3, US Letter, US Legal, business card and custom dimensions.

## **7. Image enhancement**

The enhancement engine must provide non-destructive, composable filters.

[Remove Shadow from Photo Online Free | AI Shadow Remover](https://images.openai.com/static-rsc-4/lCXbv4lv9JCd0iOLDM_1afz47GrjmEgdoAsSia2ApvMXEVI6Ge5fLXgCIGGMB2DnprXQRNCguw4BTe-yoMvkaRmjZhRKLWV5l_MSrRA6CaTyvz5VhY7m4jnCpomh2i3xeLK3UfluZVMYKTXEqAOnDxi1ZHNlxsnI7UFPMoY8gD0?purpose=inline)

**Original**

Preserves the captured photograph.

[12 Best freelance word document experts for hire in February 2026](https://images.openai.com/static-rsc-4/zhOwmYWjQnFA0F2ujS3tYSC5Q_-VngNwwXKTWx5fO_qZyRozUYihzmg0h7Va-wAPbn0oaNjAqFT_Ealnv9xCL97RFrIYedR1Z_2zcj8yDl_M7NNME1YVrNmFyBkjlQT8Io8NkNlXFcV1thSNoPObfp-WhG___E45m9U5Nd2t8WU?purpose=inline)

**Auto enhancement**

Corrects lighting and improves contrast.

[java - How do I print only text? - Stack Overflow](https://images.openai.com/static-rsc-4/yqQLv3UJfxvqrAiNAbmOLj-nzIJtUeF_ODcF7M8PtWnLmawHQ8kd9u2XWyFSg5o1GlDVpSwT7_eZ1BPFGA2YquzjRTVts6zw8x3zsCGN-fsJnBt_5NnrqpUUDbmjbiZMYGoayXSiYiC1hkI2k2iCxqYV43guVYsKkjmbQoHZrK4?purpose=inline)

**Grayscale**

Preserves tonal information.

[niblack_thresholding_demo](https://images.openai.com/static-rsc-4/oQWpMHv-yVGqPFsbP_69eAy_ddBtF2p4JNNSPzAKsBr1FEpLsR_r1GWrsJ8dFc8aUYG67ji7tTbDD9TvpAv2EEYUGLk5t3QSlC7BZDCpi8vPpLHJd70ItWfnbgipEYc6RjLljUZ_Gjsf8XxMkkSRP3jnQl7V6ZzBGrKO_3UOsXg?purpose=inline)

**Black and white**

High-contrast binary output.

### **7.1 Supported filters**

| Filter               | Algorithm                          |
| -------------------- | ---------------------------------- |
| Brightness           | Linear intensity adjustment        |
| Contrast             | Linear or nonlinear mapping        |
| Grayscale            | Luminance conversion               |
| Black and white      | Sauvola adaptive thresholding      |
| Automatic contrast   | Histogram normalization            |
| Local contrast       | CLAHE                              |
| Sharpening           | Unsharp masking                    |
| Noise reduction      | Median or Gaussian filtering       |
| Shadow removal       | Background illumination estimation |
| White balance        | Color normalization                |
| Background whitening | Adaptive background correction     |

The default enhancement pipeline should estimate the illumination field, normalize the document background, adjust contrast and apply mild sharpening.

### **7.2 Non-destructive editing**

The original image must never be overwritten by an enhancement operation.

Instead, each page stores the original image, detected corners, rotation, enhancement parameters, processed image and processing engine version.

This enables reprocessing without quality degradation.

## **8. OCR engine**

The preferred Rust-native implementation is **ocrs + rten**, subject to browser compatibility and recognition-quality validation.

The OCR pipeline consists of text region detection, line segmentation, recognition, reading-order reconstruction and coordinate mapping.

```
pub struct OcrResult {
    pub text: String,
    pub blocks: Vec<TextBlock>,
    pub language: Option<String>,
    pub confidence: Option<f32>,
}

pub struct TextBlock {
    pub text: String,
    pub bounds: BoundingBox,
    pub lines: Vec<TextLine>,
}

pub struct TextLine {
    pub text: String,
    pub bounds: BoundingBox,
    pub words: Vec<TextWord>,
}

pub struct TextWord {
    pub text: String,
    pub bounds: BoundingBox,
    pub confidence: Option<f32>,
}
```

### **8.1 OCR requirements**

The engine must support offline inference, bounding-box extraction, reading-order preservation, incremental multi-page processing and cancellable recognition jobs.

Initial language targets should include English, Romanian, German, French, Spanish and Italian.

The language list is a product requirement, not a claim that the default OCRS model already supports all these languages. Model coverage and accuracy must be verified, particularly for Romanian diacritics.

### **8.2 OCR fallback**

If OCRS does not meet the language or recognition requirements, use Tesseract WASM as an independent module.

The OCR interface must remain backend-agnostic.

```
pub trait OcrEngine {
    fn recognize(
        &mut self,
        image: &ImageBuffer,
        options: &OcrOptions,
    ) -> Result<OcrResult, ScannerError>;
}
```

Models should be downloaded on demand, versioned and stored in OPFS. They should not be embedded in the main scanner WASM binary.

## **9. PDF generation**

PDF generation should be implemented in Rust using `pdf-writer`, with `lopdf` available for subsequent manipulation.

### **9.1 Supported functionality**

| Feature               | Priority |
| --------------------- | -------- |
| Single-page PDF       | P0       |
| Multi-page PDF        | P0       |
| Custom page sizes     | P0       |
| Image compression     | P0       |
| Page margins          | P0       |
| Searchable text layer | P1       |
| Document metadata     | P1       |
| PDF merging           | P1       |
| PDF splitting         | P1       |
| Password protection   | P2       |
| PDF/A archival format | P2       |
| Digital signatures    | P3       |

### **9.2 Searchable PDF structure**

The scanned image remains visible. An invisible, correctly positioned Unicode text layer enables search, selection and copying.

The PDF engine must handle coordinate transformation, embedded fonts, Unicode character mapping, page rotation and image compression.

PDF/A compliance should only be claimed after validation with an independent validator such as veraPDF.

## **10. Core Rust API**

The public API should expose high-level operations while allowing consumers to access individual pipeline stages.

```
pub struct ScannerEngine {
    config: ScannerConfig,
}

impl ScannerEngine {
    pub fn new(
        config: ScannerConfig,
    ) -> Result<Self, ScannerError>;

    pub fn detect(
        &mut self,
        image: &ImageBuffer,
    ) -> Result<Vec<DocumentCandidate>, ScannerError>;

    pub fn assess_quality(
        &mut self,
        image: &ImageBuffer,
    ) -> Result<ScanQuality, ScannerError>;

    pub fn rectify(
        &mut self,
        image: &ImageBuffer,
        corners: Quadrilateral,
        options: &RectifyOptions,
    ) -> Result<ImageBuffer, ScannerError>;

    pub fn enhance(
        &mut self,
        image: &ImageBuffer,
        options: &EnhancementOptions,
    ) -> Result<ImageBuffer, ScannerError>;

    pub fn scan(
        &mut self,
        image: &ImageBuffer,
        options: &ScanOptions,
    ) -> Result<ScannedPage, ScannerError>;
}
```

### **10.1 Image representation**

```
pub enum PixelFormat {
    Gray8,
    Rgb8,
    Rgba8,
}

pub struct ImageBuffer {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub format: PixelFormat,
    pub data: Vec<u8>,
}
```

The engine must validate buffer dimensions, stride and format before accessing pixel data. Borrowed image views should also be supported to avoid unnecessary allocations.

### **10.2 Geometry types**

```
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub struct Quadrilateral {
    pub top_left: Point,
    pub top_right: Point,
    pub bottom_right: Point,
    pub bottom_left: Point,
}

pub struct DocumentCandidate {
    pub corners: Quadrilateral,
    pub confidence: f32,
    pub area_ratio: f32,
}
```

### **10.3 Error handling**

```
pub enum ScannerError {
    InvalidImage,
    UnsupportedFormat,
    ImageTooLarge,
    InvalidGeometry,
    DocumentNotFound,
    TransformationFailed,
    ModelNotLoaded,
    OcrFailed,
    EncodingFailed,
    PdfGenerationFailed,
    ResourceLimitExceeded,
    Cancelled,
}
```

Invalid user input must return typed errors rather than panic.

## **11. WebAssembly interface**

The WASM crate should expose the Rust engine through `wasm-bindgen`.

The JavaScript-facing SDK should hide raw WASM memory management from application code.

```
export interface ScannerEngine {
  initialize(config: ScannerConfig): Promise<void>;

  detect(
    image: ImageInput
  ): Promise<DocumentCandidate[]>;

  assessQuality(
    image: ImageInput
  ): Promise<ScanQuality>;

  rectify(
    image: ImageInput,
    corners: Quadrilateral
  ): Promise<ProcessedImage>;

  enhance(
    image: ImageInput,
    options: EnhancementOptions
  ): Promise<ProcessedImage>;

  recognize(
    image: ImageInput
  ): Promise<OcrResult>;

  generatePDF(
    pages: ScannedPage[],
    options: PdfOptions
  ): Promise<Uint8Array>;

  dispose(): void;
}
```

Asynchronous operations are provided by the worker-based SDK. The underlying Rust WASM operations may remain synchronous.

### **11.1 Compilation targets**

| Target                      | Purpose           |
| --------------------------- | ----------------- |
| `wasm32-unknown-unknown`    | Browser execution |
| `x86_64-unknown-linux-gnu`  | Native Linux      |
| `aarch64-unknown-linux-gnu` | ARM Linux         |
| `aarch64-apple-darwin`      | macOS ARM         |
| `x86_64-pc-windows-msvc`    | Windows           |

### **11.2 WASM build variants**

| Variant  | Configuration                   |
| -------- | ------------------------------- |
| Baseline | Single-threaded WASM            |
| SIMD     | WASM SIMD128                    |
| Parallel | SIMD + shared-memory threading  |
| Native   | Platform-specific optimizations |

The application must detect available browser capabilities and load the appropriate build.

Multithreading must remain optional because it introduces cross-origin isolation requirements and deployment constraints.

## **12. Performance and memory management**

The engine should prioritize low memory consumption and predictable processing latency over maximum theoretical throughput.

## **Image memory budget calculator**

Estimate uncompressed image buffer memory consumption.Camera resolution

3 megapixels

8 megapixels

12 megapixels

24 megapixels

48 megapixels

Pixel format

GrayRGBRGBA

Concurrent image buffers

**3**

Per image

# **48 MB**

Total buffer memory

# **144 MB**

Excludes OCR models, runtime overhead, browser copies and other allocations.

### **12.1 Optimization requirements**

The implementation should reuse scratch buffers, minimize JavaScript-to-WASM copying, use grayscale buffers for detection, process one full-resolution page at a time and release intermediate buffers promptly.

SIMD should be applied to grayscale conversion, convolution, thresholding, interpolation, histogram calculations and color normalization.

For particularly large images, enhancement operations should support tiled processing where algorithmically appropriate.

### **12.2 Performance targets**

| Operation                     | Target                |
| ----------------------------- | --------------------- |
| Initial scanner WASM download | Under 2 MB compressed |
| Live detection resolution     | 640 × 480             |
| Document detection            | Under 33 ms           |
| Quality assessment            | Under 15 ms           |
| 12 MP perspective correction  | Under 500 ms          |
| 12 MP image enhancement       | Under 750 ms          |
| Single-page OCR               | Under 3 seconds       |
| 10-page PDF generation        | Under 3 seconds       |
| Vision processing peak memory | Under 150 MB          |
| Live detection frequency      | 15–30 FPS             |

These are proposed acceptance targets, not measured benchmarks. They should be evaluated on representative mid-range Android and iOS devices.

OCR memory consumption should have a separate budget because it depends heavily on model size.

## **13. Local storage architecture**

Use IndexedDB for structured metadata and OPFS for binary assets.

```
OPFS/
├── documents/
│   └── {document-id}/
│       ├── pages/
│       │   └── {page-id}/
│       │       ├── original.jpg
│       │       ├── processed.jpg
│       │       └── thumbnail.webp
│       └── exports/
│           └── document.pdf
│
├── models/
│   ├── detection.rten
│   └── recognition.rten
│
└── temporary/
```

### **13.1 Data model**

```
interface Document {
  id: string;
  title: string;
  createdAt: string;
  updatedAt: string;
  pageIds: string[];
  tags: string[];
  folderId?: string;
  documentType?: string;
}

interface DocumentPage {
  id: string;
  documentId: string;
  position: number;

  originalImagePath: string;
  processedImagePath: string;
  thumbnailPath: string;

  width: number;
  height: number;

  corners: Quadrilateral;
  rotation: number;
  enhancement: EnhancementOptions;

  ocr?: OcrResult;
  engineVersion: string;
}
```

The storage layer must support atomic metadata transactions, interrupted-write recovery, orphaned-file cleanup, schema migrations and storage quota monitoring.

Since IndexedDB and OPFS do not share a transaction mechanism, cross-storage consistency should be implemented using a recoverable operation journal.

Browser storage is not guaranteed permanent. Users must be able to export complete document backups.

## **14. User interface specification**

The interface should be mobile-first, with responsive desktop support.

Hold steady

Capture

Adjust

Drag corners

Adjustment

Review

Auto enhance

Review and export

### **14.1 Primary screens**

| Screen             | Functionality                          |
| ------------------ | -------------------------------------- |
| Document library   | Search, folders, tags, sorting         |
| Camera             | Live preview, automatic capture, flash |
| Crop editor        | Corner adjustment, rotation            |
| Enhancement editor | Filters, sliders, comparison           |
| Document editor    | Reorder, delete and add pages          |
| OCR viewer         | Recognized text and copy               |
| Export dialog      | PDF, JPEG, PNG, quality settings       |
| Settings           | Models, storage, defaults, backups     |

## **15. Security and privacy**

All document data must remain local unless the user explicitly initiates an export or synchronization operation.

Security requirements include strict Content Security Policy, self-hosted application dependencies, no third-party analytics by default, model integrity verification, file format validation, resource limits and safe handling of malformed images and PDFs.

Rust `unsafe` code should be isolated, documented and reviewed. WASM provides sandboxing but does not eliminate application-level security risks.

The application must also protect against decompression bombs, oversized image dimensions, malicious model files and unbounded memory allocations.

Optional encrypted storage can be introduced later, with an explicit threat model and key-management design.

## **16. Testing strategy**

| Test category        | Tool or approach                 |
| -------------------- | -------------------------------- |
| Rust unit tests      | Cargo test                       |
| Property-based tests | Proptest                         |
| Native benchmarks    | Criterion                        |
| WASM tests           | wasm-bindgen-test                |
| Browser integration  | Playwright                       |
| Mobile compatibility | Physical Android and iOS devices |
| Visual regression    | Golden image comparisons         |
| Memory regression    | Repeated scan stress tests       |
| Fuzzing              | cargo-fuzz                       |
| Dependency auditing  | cargo-audit, cargo-deny          |
| PDF validation       | Independent PDF parsers          |
| OCR evaluation       | CER and WER                      |

### **16.1 Computer vision test dataset**

The fixture dataset should include receipts, contracts, invoices, books, business cards, handwritten notes and printed documents under different lighting conditions.

Test variations must cover perspective distortion, motion blur, glare, shadows, low contrast, cluttered backgrounds, partially visible documents and multiple documents within one frame.

### **16.2 Quality metrics**

| Metric                  | Purpose                      |
| ----------------------- | ---------------------------- |
| Intersection over Union | Document boundary accuracy   |
| Normalized corner error | Corner localization accuracy |
| Character error rate    | OCR accuracy                 |
| Word error rate         | OCR accuracy                 |
| SSIM                    | Image regression comparison  |
| False auto-capture rate | Capture reliability          |
| P50/P95 latency         | Processing responsiveness    |
| Peak memory             | Resource efficiency          |

## **17. Development roadmap**

Phase 0

**Technical validation**

1 week

Validate Rust WASM compilation, browser camera access, image processing, OCR compatibility and memory consumption.

Phase 1

**Scanning engine**

2–3 weeks

Implement image buffers, detection, geometry, quality assessment and enhancement.

Phase 2

**PWA scanning experience**

2 weeks

Camera UI, automatic capture, corner editor, multi-page documents and local persistence.

Phase 3

**PDF and OCR**

2–3 weeks

Local OCR, model management, PDF generation and searchable text layers.

Phase 4

**Production hardening**

2 weeks

Physical-device testing, performance optimization, storage recovery, security and accessibility.

Phase 5

**Advanced scanning**

4–8 weeks

ML-based detection, curved-page correction, document classification and structured data extraction.

Estimated development effort for one experienced engineer:

| Milestone                       | Cumulative effort |
| ------------------------------- | ----------------- |
| Technical prototype             | 1 week            |
| Working scanning engine         | 3–4 weeks         |
| Functional PWA MVP              | 5–6 weeks         |
| OCR-enabled application         | 7–9 weeks         |
| Production-ready application    | 9–11 weeks        |
| Advanced commercial alternative | 13–19 weeks       |

These estimates assume substantial reuse of existing libraries and do not guarantee feature parity with Adobe Scan.

## **18. Architectural decisions**

| ADR     | Decision                                            |
| ------- | --------------------------------------------------- |
| ADR-001 | Rust as the computational engine language           |
| ADR-002 | WebAssembly as the primary browser execution target |
| ADR-003 | Pure Rust computer vision dependencies preferred    |
| ADR-004 | Platform-independent Cargo workspace                |
| ADR-005 | Web Workers for computational workloads             |
| ADR-006 | SIMD optimization before multithreading             |
| ADR-007 | OPFS for binary storage                             |
| ADR-008 | IndexedDB for metadata                              |
| ADR-009 | Non-destructive image editing                       |
| ADR-010 | Replaceable OCR backend                             |
| ADR-011 | Local-first operation without a mandatory server    |
| ADR-012 | Optional, independently downloaded ML models        |
| ADR-013 | Native CLI for testing and SDK consumption          |
| ADR-014 | Capability-based browser fallbacks                  |

## **19. Final implementation strategy**

The most important architectural decision is to treat this project as **a portable Rust document processing SDK with a PWA as its first consumer**, rather than a web application that happens to use WASM.

The preferred implementation stack is:

```
Computer vision    Rust + imageproc
Geometry           nalgebra
Image processing   image + fast_image_resize
OCR                ocrs + rten
OCR fallback       Tesseract WASM
PDF generation     pdf-writer
WASM bindings      wasm-bindgen
Optimization       SIMD128
Concurrency        Web Workers
Frontend           React + TypeScript
Storage            OPFS + IndexedDB
Build              Cargo + Vite + mise
Deployment         Static hosting
Backend            None required
```

### **Outstanding technical risks**

The following must be resolved during Phase 0 before committing to the complete implementation:

| Risk                                                  | Severity |
| ----------------------------------------------------- | -------- |
| OCRS browser WASM compatibility and language coverage | High     |
| iOS camera capture quality and API restrictions       | High     |
| Mobile WASM memory limits                             | High     |
| Robust document detection in difficult conditions     | High     |
| Searchable PDF Unicode text positioning               | Medium   |
| Browser storage eviction                              | Medium   |
| WASM binary and model download sizes                  | Medium   |
| Cross-browser SIMD and threading behavior             | Medium   |

I have selected React and TypeScript as the frontend defaults, a pure Rust engine, local-only storage and no mandatory backend. These are proposed architectural decisions rather than requirements you explicitly specified.

The dependency combinations and performance targets have not yet been validated through an actual implementation.

&#x20;Create implementation-ready SPEC.md