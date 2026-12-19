// Pure scanner core: implements ScannerApi on top of an initialised WASM module.
// The worker entry (scanner.worker.ts) loads the module; tests use initSync.

import type * as Wasm from "$wasm/scanner_wasm.js";
import { ENGINE_TRAP_ERROR, type LiveFrame } from "../lib/contracts";
import type {
  Classification,
  DewarpReport,
  DocumentCandidate,
  EnhancementOptions,
  FrameAnalysis,
  LoadedPhoto,
  OcrResult,
  PagePreview,
  PageProcessOptions,
  PageRenderOptions,
  PdfOptions,
  PreviewOptions,
  ProcessedPage,
  Quadrilateral,
  ReceiptData,
  Rotation,
} from "../lib/types";

/** The part of a scanner build's JS glue that the core uses; every build has it. */
export type WasmModule = Pick<typeof Wasm, "Scanner">;

/** Longest side of a page thumbnail. */
export const THUMBNAIL_MAX_SIDE = 320;
const THUMBNAIL_JPEG_QUALITY = 75;
const PREVIEW_JPEG_QUALITY = 85;
/** Loaded photos beyond this count are released, oldest first. */
export const MAX_LOADED_PHOTOS = 4;
/**
 * Loaded photos beyond this many pixels in total are released, oldest first, except the newest.
 * A 64 MP photo needs about 700 MB of WASM memory to process (spec section 12.2), and the
 * threaded build has 1 GiB in all, so an older photo must not stay next to it.
 */
export const MAX_LOADED_PIXELS = 64_000_000;

/** Metadata returned by the WASM `ScanOutput.metadata` getter. */
interface ScanMetadata {
  corners: Quadrilateral;
  rotation: Rotation;
  dewarp: DewarpReport;
  enhancement: EnhancementOptions;
  width: number;
  height: number;
  engineVersion: string;
}

/** Rethrows any thrown value as a plain `Error` with the original message. */
function toError(err: unknown): Error {
  if (err instanceof WebAssembly.RuntimeError) {
    const trap = new Error(`the scanner engine stopped: ${err.message}`);
    trap.name = ENGINE_TRAP_ERROR;
    return trap;
  }
  if (err instanceof Error) return new Error(err.message);
  return new Error(typeof err === "string" ? err : String(err));
}

function guard<T>(fn: () => T): T {
  try {
    return fn();
  } catch (err) {
    throw toError(err);
  }
}

function scaleQuad(q: Quadrilateral, sx: number, sy: number): Quadrilateral {
  const p = (pt: { x: number; y: number }) => ({ x: pt.x * sx, y: pt.y * sy });
  return {
    topLeft: p(q.topLeft),
    topRight: p(q.topRight),
    bottomRight: p(q.bottomRight),
    bottomLeft: p(q.bottomLeft),
  };
}

/** Synchronous scanner core; every method mirrors a ScannerApi method. */
export class ScannerCore {
  readonly #wasm: WasmModule;
  readonly #scanner: Wasm.Scanner;
  /** Insertion order is load order, so the first key is the oldest photo. */
  readonly #photos = new Map<string, Wasm.RasterImage>();
  /** Downscaled copies for previews, by photo id; made on the first preview. */
  readonly #previewSources = new Map<string, { maxSide: number; image: Wasm.RasterImage }>();

  constructor(wasm: WasmModule) {
    this.#wasm = wasm;
    this.#scanner = guard(() => new wasm.Scanner(undefined));
  }

  get engineVersion(): string {
    return this.#wasm.Scanner.engineVersion;
  }

  get loadedPhotoCount(): number {
    return this.#photos.size;
  }

  analyzeFrame(frame: LiveFrame): FrameAnalysis {
    return guard(
      () =>
        this.#scanner.analyzeFrame(
          frame.width,
          frame.height,
          frame.rgba,
          frame.timestampMs,
        ) as FrameAnalysis,
    );
  }

  markCaptured(timestampMs: number): void {
    this.#scanner.markCaptured(timestampMs);
  }

  resetCapture(): void {
    this.#scanner.resetCapture();
  }

  loadPhoto(bytes: Uint8Array): LoadedPhoto {
    const image = guard(() => this.#scanner.decode(bytes));
    let candidates: DocumentCandidate[];
    try {
      candidates = this.#detect(image);
    } catch (err) {
      image.free();
      throw toError(err);
    }
    const photoId = crypto.randomUUID();
    this.#photos.set(photoId, image);
    this.#evict();
    return { photoId, width: image.width, height: image.height, candidates };
  }

  detectBook(photoId: string): [Quadrilateral, Quadrilateral] | null {
    const image = this.#photos.get(photoId);
    if (!image) throw new Error(`photo not loaded: ${photoId}`);
    return guard(() => this.#scanner.detectBook(image) as [Quadrilateral, Quadrilateral] | null);
  }

  uvdocInput(photoId: string, corners: Quadrilateral): Float32Array {
    const image = this.#photos.get(photoId);
    if (!image) throw new Error(`photo not loaded: ${photoId}`);
    return guard(() => this.#scanner.uvdocInput(image, corners));
  }

  /** The preview, JPEG and PNG paths must apply the same grid before rotation. */
  #scan(image: Wasm.RasterImage, options: PageRenderOptions | PageProcessOptions): Wasm.ScanOutput {
    const scanOptions = {
      ...(options.corners ? { corners: options.corners } : {}),
      rectify: { aspect: options.aspect, interpolation: "bilinear" },
      rotation: options.rotation,
      enhancement: options.enhancement,
    };
    if (typeof options.dewarp === "object") {
      return this.#scanner.scanUvdoc(image, scanOptions, new Float32Array(options.dewarp.uvdoc));
    }
    return this.#scanner.scan(image, { ...scanOptions, dewarp: options.dewarp ?? "off" });
  }

  processPage(photoId: string, options: PageProcessOptions): ProcessedPage {
    const image = this.#photos.get(photoId);
    if (!image) throw new Error(`photo not loaded: ${photoId}`);

    return guard(() => {
      const output = this.#scan(image, options);
      let page: Wasm.RasterImage | undefined;
      let thumb: Wasm.RasterImage | undefined;
      try {
        const metadata = output.metadata as ScanMetadata;
        page = output.takeImage();
        const processed = this.#scanner.encode(page, {
          type: "jpeg",
          quality: options.jpegQuality,
        });
        thumb = this.#scanner.thumbnail(page, THUMBNAIL_MAX_SIDE);
        const thumbnail = this.#scanner.encode(thumb, {
          type: "jpeg",
          quality: THUMBNAIL_JPEG_QUALITY,
        });
        return {
          processed,
          thumbnail,
          width: metadata.width,
          height: metadata.height,
          corners: metadata.corners,
          rotation: metadata.rotation,
          enhancement: metadata.enhancement,
          dewarp: metadata.dewarp,
          engineVersion: metadata.engineVersion,
        };
      } finally {
        thumb?.free();
        // takeImage() consumes the ScanOutput; free it only when the image was not taken.
        if (page) page.free();
        else output.free();
      }
    });
  }

  /**
   * Makes a fast preview of a page from a downscaled copy of a loaded photo.
   * Corners are in full photo pixels; the preview applies the same steps as `processPage`.
   */
  previewPage(photoId: string, options: PreviewOptions): PagePreview {
    const photo = this.#photos.get(photoId);
    if (!photo) throw new Error(`photo not loaded: ${photoId}`);
    return guard(() => {
      const source = this.#previewSource(photoId, photo, options.maxSide);
      const output = this.#scan(source, {
        ...options,
        corners: scaleQuad(
          options.corners,
          source.width / photo.width,
          source.height / photo.height,
        ),
      });
      const page = output.takeImage();
      try {
        const image = this.#scanner.encode(page, { type: "jpeg", quality: PREVIEW_JPEG_QUALITY });
        return { image, width: page.width, height: page.height };
      } finally {
        page.free();
      }
    });
  }

  /** Reprocesses an original photo at full resolution and encodes the page as PNG. */
  renderPng(original: Uint8Array, options: PageRenderOptions): Uint8Array {
    return guard(() => {
      const photo = this.#scanner.decode(original);
      let page: Wasm.RasterImage | undefined;
      try {
        const output = this.#scan(photo, options);
        page = output.takeImage();
        return this.#scanner.encode(page, { type: "png" });
      } finally {
        page?.free();
        photo.free();
      }
    });
  }

  releasePhoto(photoId: string): void {
    const image = this.#photos.get(photoId);
    if (!image) return;
    this.#photos.delete(photoId);
    image.free();
    this.#previewSources.get(photoId)?.image.free();
    this.#previewSources.delete(photoId);
  }

  generatePdf(pages: Uint8Array[], options: PdfOptions): Uint8Array {
    return guard(() => this.#scanner.generatePdf(pages, options));
  }

  generateSearchablePdf(
    pages: Uint8Array[],
    ocr: (OcrResult | null)[],
    options: PdfOptions,
  ): Uint8Array {
    return guard(() => this.#scanner.generateSearchablePdf(pages, ocr, options));
  }

  classifyDocument(
    ocr: OcrResult[],
    firstPage: { width: number; height: number } | null,
  ): Classification {
    return guard(() => this.#scanner.classifyDocument(ocr, firstPage) as Classification);
  }

  extractReceipt(ocr: OcrResult[]): ReceiptData {
    return guard(() => this.#scanner.extractReceipt(ocr) as ReceiptData);
  }

  /** Detects candidates; corners are refined at full resolution, in photo pixels. */
  #detect(image: Wasm.RasterImage): DocumentCandidate[] {
    return this.#scanner.detectPhoto(image) as DocumentCandidate[];
  }

  #previewSource(photoId: string, photo: Wasm.RasterImage, maxSide: number): Wasm.RasterImage {
    const cached = this.#previewSources.get(photoId);
    if (cached?.maxSide === maxSide) return cached.image;
    cached?.image.free();
    this.#previewSources.delete(photoId);
    const image = this.#scanner.thumbnail(photo, maxSide);
    this.#previewSources.set(photoId, { maxSide, image });
    return image;
  }

  #evict(): void {
    const pixels = () => {
      let total = 0;
      for (const photo of this.#photos.values()) total += photo.width * photo.height;
      return total;
    };
    while (
      this.#photos.size > MAX_LOADED_PHOTOS ||
      (this.#photos.size > 1 && pixels() > MAX_LOADED_PIXELS)
    ) {
      const oldest = this.#photos.keys().next();
      if (oldest.done) return;
      this.releasePhoto(oldest.value);
    }
  }
}
