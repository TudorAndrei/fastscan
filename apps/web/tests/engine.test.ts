import { insetGrid } from "./uvdoc-grid";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { beforeAll, describe, expect, it } from "vitest";
import * as wasm from "$wasm/scanner_wasm.js";
import { storedAspect } from "../src/lib/page";
import { ScannerCore } from "../src/workers/engine";
import { readPdfTextLayer } from "./pdf-text";
import type {
  EnhancementOptions,
  OcrResult,
  TextLine,
  PageProcessOptions,
  PdfOptions,
  Point,
  Quadrilateral,
} from "../src/lib/types";

const WIDTH = 1200;
const HEIGHT = 900;
const TRUE_CORNERS: Quadrilateral = {
  topLeft: { x: 250, y: 150 },
  topRight: { x: 950, y: 190 },
  bottomRight: { x: 910, y: 760 },
  bottomLeft: { x: 280, y: 720 },
};

const enhancement: EnhancementOptions = {
  mode: "original",
  brightness: 0,
  contrast: 0,
  sharpen: 0,
};

function options(overrides: Partial<PageProcessOptions> = {}): PageProcessOptions {
  return {
    corners: null,
    aspect: { type: "auto" },
    rotation: "none",
    enhancement,
    jpegQuality: 85,
    ...overrides,
  };
}

const pdfOptions: PdfOptions = {
  pageSize: { type: "a4" },
  marginPt: 0,
  dpi: 150,
  compression: { type: "jpeg", quality: 85 },
  title: "test",
  author: null,
  conformance: { type: "standard" },
  password: null,
};

/** True when `p` is inside the convex quad (edges clockwise in screen space). */
function inside(q: Quadrilateral, p: Point): boolean {
  const pts = [q.topLeft, q.topRight, q.bottomRight, q.bottomLeft];
  return pts.every((a, i) => {
    const b = pts[(i + 1) % pts.length] ?? a;
    return (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= 0;
  });
}

function syntheticRgba(width: number, height: number, quad: Quadrilateral): Uint8Array {
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const v = inside(quad, { x: x + 0.5, y: y + 0.5 }) ? 235 : 30;
      const o = (y * width + x) * 4;
      rgba[o] = v;
      rgba[o + 1] = v;
      rgba[o + 2] = v;
      rgba[o + 3] = 255;
    }
  }
  return rgba;
}

function cornerList(q: Quadrilateral): Point[] {
  return [q.topLeft, q.topRight, q.bottomRight, q.bottomLeft];
}

function expectCornersNear(
  actual: Quadrilateral,
  expected: Quadrilateral,
  tolerance: number,
): void {
  const a = cornerList(actual);
  cornerList(expected).forEach((e, i) => {
    const p = a[i];
    expect(p).toBeDefined();
    if (!p) return;
    expect(Math.hypot(p.x - e.x, p.y - e.y)).toBeLessThan(tolerance);
  });
}

function startsWith(bytes: Uint8Array, prefix: number[]): boolean {
  return prefix.every((b, i) => bytes[i] === b);
}

let core: ScannerCore;
let photoPng: Uint8Array;

beforeAll(() => {
  const wasmPath = fileURLToPath(
    new URL("../../../packages/scanner-wasm-pkg/scanner_wasm_bg.wasm", import.meta.url),
  );
  wasm.initSync({ module: readFileSync(wasmPath) });
  core = new ScannerCore(wasm);

  const encoder = new wasm.Scanner(undefined);
  const image = wasm.RasterImage.fromRgba(
    WIDTH,
    HEIGHT,
    syntheticRgba(WIDTH, HEIGHT, TRUE_CORNERS),
  );
  photoPng = encoder.encode(image, { type: "png" });
  image.free();
  encoder.free();
});

describe("ScannerCore", () => {
  it("loads a photo and finds the document corners in photo pixels", () => {
    const photo = core.loadPhoto(photoPng);
    expect(photo.width).toBe(WIDTH);
    expect(photo.height).toBe(HEIGHT);
    expect(photo.photoId).toMatch(/^[0-9a-f-]{36}$/);
    const best = photo.candidates[0];
    expect(best).toBeDefined();
    if (best) expectCornersNear(best.corners, TRUE_CORNERS, 10);
    core.releasePhoto(photo.photoId);
  });

  it("finds the binding and renders both pages from one photo", () => {
    const rgba = new Uint8Array(640 * 420 * 4).fill(255);
    for (let y = 0; y < 420; y++) {
      for (let x = 286; x < 296; x++) rgba.set([95, 95, 95, 255], 4 * (y * 640 + x));
    }
    const encoder = new wasm.Scanner(undefined);
    const image = wasm.RasterImage.fromRgba(640, 420, rgba);
    const { photoId } = core.loadPhoto(encoder.encode(image, { type: "png" }));
    image.free();
    encoder.free();
    const pages = core.detectBook(photoId);
    if (!pages) throw new Error("Missing book split");
    const [left, right] = pages;
    expect(left.topRight).toEqual(right.topLeft);
    expect(left.bottomRight).toEqual(right.bottomLeft);
    expect(Math.abs(left.topRight.x - 291)).toBeLessThan(12);
    const first = core.processPage(photoId, options({ corners: left }));
    const second = core.processPage(photoId, options({ corners: right }));
    expect(first.width).toBeLessThan(second.width);
    expect(first.height).toBe(second.height);
    core.releasePhoto(photoId);
    expect(() => core.detectBook(photoId)).toThrow("photo not loaded");
  });

  it("processes a page with detected corners into JPEG page and thumbnail", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const page = core.processPage(photoId, options());
    expect(startsWith(page.processed, [0xff, 0xd8])).toBe(true);
    expect(startsWith(page.thumbnail, [0xff, 0xd8])).toBe(true);
    expectCornersNear(page.corners, TRUE_CORNERS, 10);
    expect(page.rotation).toBe("none");
    expect(page.enhancement).toEqual(enhancement);
    expect(page.engineVersion).toBe(wasm.Scanner.engineVersion);
    expect(page.width).toBeGreaterThan(page.height);

    const thumb = core.loadPhoto(page.thumbnail);
    expect(Math.max(thumb.width, thumb.height)).toBe(320);
    core.releasePhoto(thumb.photoId);
    core.releasePhoto(photoId);
  });

  it("uses explicit corners and swaps width and height for a quarter turn", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const upright = core.processPage(photoId, options({ corners: TRUE_CORNERS }));
    const turned = core.processPage(
      photoId,
      options({ corners: TRUE_CORNERS, rotation: "clockwise90" }),
    );
    expectCornersNear(upright.corners, TRUE_CORNERS, 0.5);
    expect(turned.rotation).toBe("clockwise90");
    expect(turned.width).toBe(upright.height);
    expect(turned.height).toBe(upright.width);
    core.releasePhoto(photoId);
  });

  it("makes a downscaled preview that follows the adjustments", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const render = {
      corners: TRUE_CORNERS,
      aspect: { type: "auto" } as const,
      rotation: "none" as const,
    };
    const plain = core.previewPage(photoId, { ...render, enhancement, maxSide: 400 });
    const brighter = core.previewPage(photoId, {
      ...render,
      enhancement: { ...enhancement, brightness: 0.5 },
      maxSide: 400,
    });
    expect(startsWith(plain.image, [0xff, 0xd8])).toBe(true);
    expect(Math.max(plain.width, plain.height)).toBeLessThanOrEqual(400);
    expect(plain.width).toBeGreaterThan(plain.height);
    expect(brighter.width).toBe(plain.width);
    expect(brighter.image).not.toEqual(plain.image);
    core.releasePhoto(photoId);
    expect(() => core.previewPage(photoId, { ...render, enhancement, maxSide: 400 })).toThrow(
      /not loaded/,
    );
  });

  it("renders a stored page again as PNG at full resolution", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const stored = core.processPage(photoId, options({ corners: TRUE_CORNERS, rotation: "half" }));
    core.releasePhoto(photoId);
    const png = core.renderPng(photoPng, {
      corners: stored.corners,
      aspect: { type: "auto" },
      rotation: stored.rotation,
      enhancement: stored.enhancement,
    });
    expect(startsWith(png, [0x89, 0x50, 0x4e, 0x47])).toBe(true);
    const again = core.loadPhoto(png);
    expect(again.width).toBe(stored.width);
    expect(again.height).toBe(stored.height);
    core.releasePhoto(again.photoId);
  });

  it("renders a page with no stored page size at its first size", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const stored = core.processPage(
      photoId,
      options({ corners: TRUE_CORNERS, aspect: { type: "a4" }, rotation: "clockwise90" }),
    );
    core.releasePhoto(photoId);
    const png = core.renderPng(photoPng, {
      corners: stored.corners,
      aspect: storedAspect(stored),
      rotation: stored.rotation,
      enhancement: stored.enhancement,
    });
    const again = core.loadPhoto(png);
    expect(Math.abs(again.width - stored.width)).toBeLessThanOrEqual(1);
    expect(Math.abs(again.height - stored.height)).toBeLessThanOrEqual(1);
    core.releasePhoto(again.photoId);
  });

  it("uses the same UVDoc grid for the preview, saved page and PNG", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const corners = TRUE_CORNERS;
    const input = core.uvdocInput(photoId, corners);
    expect(input).toHaveLength(3 * 712 * 488);
    expect(input.every((v) => v >= 0 && v <= 1)).toBe(true);
    const plain = { ...options({ rotation: "clockwise90" }), corners };
    const corrected = { ...plain, dewarp: { uvdoc: insetGrid() } };
    const preview = core.previewPage(photoId, { ...corrected, maxSide: 400 });
    expect(preview.image).not.toEqual(core.previewPage(photoId, { ...plain, maxSide: 400 }).image);
    const page = core.processPage(photoId, corrected);
    expect(page.dewarp.applied).toBe(true);
    expect(page.width).toBeLessThan(page.height);
    expect(core.renderPng(photoPng, corrected)).not.toEqual(core.renderPng(photoPng, plain));
    expect(() => core.processPage(photoId, { ...plain, dewarp: { uvdoc: [0] } })).toThrow();
    core.releasePhoto(photoId);
  });

  it("corrects a curved page only when asked", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const off = core.processPage(photoId, options({ corners: TRUE_CORNERS }));
    const auto = core.processPage(photoId, options({ corners: TRUE_CORNERS, dewarp: "auto" }));
    const on = core.processPage(photoId, options({ corners: TRUE_CORNERS, dewarp: "on" }));
    core.releasePhoto(photoId);
    expect(off.dewarp).toEqual({ applied: false, curvature: 0 });
    // The synthetic page is flat: automatic correction leaves it to the perspective correction.
    expect(auto.dewarp.applied).toBe(false);
    expect(auto.dewarp.curvature).toBeLessThan(0.006);
    expect([auto.width, auto.height]).toEqual([off.width, off.height]);
    expect(on.dewarp.applied).toBe(true);
  });

  it("builds a PDF from processed pages", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const page = core.processPage(photoId, options());
    core.releasePhoto(photoId);
    const pdf = core.generatePdf([page.processed, page.processed], pdfOptions);
    expect(new TextDecoder().decode(pdf.subarray(0, 5))).toBe("%PDF-");
  });

  it("adds the stored OCR text as an invisible layer and keeps pages without text image-only", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const page = core.processPage(photoId, options());
    core.releasePhoto(photoId);
    const line = (text: string, x: number): TextLine => ({
      text,
      bounds: { x, y: 40, width: 200, height: 30 },
      words: [{ text, bounds: { x, y: 40, width: 200, height: 30 }, confidence: 0.9 }],
    });
    const ocr: OcrResult = {
      text: "Știință până",
      blocks: [
        {
          text: "Știință până",
          bounds: { x: 20, y: 40, width: 500, height: 30 },
          lines: [
            {
              ...line("Știință până", 20),
              words: [line("Știință", 20).words[0]!, line("până", 300).words[0]!],
            },
          ],
        },
      ],
      language: "romanian",
      confidence: 0.9,
    };
    const pdf = core.generateSearchablePdf(
      [page.processed, page.processed],
      [ocr, null],
      pdfOptions,
    );
    const layer = readPdfTextLayer(pdf);
    expect(layer.texts).toEqual(["Știință până"]);
    expect(layer.invisible).toBe(true);
  });

  it("builds a PDF/A-2b file and refuses PDF/A with a password", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const page = core.processPage(photoId, options());
    core.releasePhoto(photoId);
    const archival = { ...pdfOptions, conformance: { type: "pdfA2b" } } as const;
    const pdf = new TextDecoder("latin1").decode(core.generatePdf([page.processed], archival));
    expect(pdf).toContain("<pdfaid:part>2</pdfaid:part>");
    expect(pdf).toContain("/GTS_PDFA1");
    const password = { user: "secret", owner: null };
    expect(() => core.generatePdf([page.processed], { ...archival, password })).toThrow(
      /PDF\/A does not allow encryption/,
    );
  });

  it("encrypts a PDF with a password", () => {
    const { photoId } = core.loadPhoto(photoPng);
    const page = core.processPage(photoId, options());
    core.releasePhoto(photoId);
    const password = { user: "secret", owner: null };
    const pdf = new TextDecoder("latin1").decode(
      core.generatePdf([page.processed], { ...pdfOptions, password }),
    );
    expect(pdf).toContain("/AESV3");
  });

  it("rejects bytes that are not an image", () => {
    expect(() => core.loadPhoto(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]))).toThrow(Error);
  });

  it("rejects processing a released photo", () => {
    const { photoId } = core.loadPhoto(photoPng);
    core.releasePhoto(photoId);
    expect(() => core.processPage(photoId, options())).toThrow(/not loaded/);
  });

  it("keeps a bounded number of loaded photos, releasing the oldest", () => {
    const ids = Array.from({ length: 6 }, () => core.loadPhoto(photoPng).photoId);
    expect(core.loadedPhotoCount).toBe(4);
    expect(() => core.processPage(ids[0] ?? "", options())).toThrow(/not loaded/);
    ids.forEach((id) => core.releasePhoto(id));
    expect(core.loadedPhotoCount).toBe(0);
  });

  it("analyzes a live frame and returns a capture decision", () => {
    const w = 640;
    const h = 480;
    const quad: Quadrilateral = {
      topLeft: { x: 120, y: 80 },
      topRight: { x: 520, y: 90 },
      bottomRight: { x: 510, y: 400 },
      bottomLeft: { x: 130, y: 390 },
    };
    core.resetCapture();
    const result = core.analyzeFrame({
      width: w,
      height: h,
      rgba: syntheticRgba(w, h, quad),
      timestampMs: 0,
    });
    expect(Array.isArray(result.candidates)).toBe(true);
    expect(typeof result.quality.sharpness).toBe("number");
    expect(Array.isArray(result.quality.issues)).toBe(true);
    expect(["searching", "blocked", "holdSteady", "capture", "coolingDown"]).toContain(
      result.decision.type,
    );
    if (result.corners) expectCornersNear(result.corners, quad, 10);
  });

  it("keeps a full-frame page once when no outer edges are visible", () => {
    const rgba = new Uint8Array(640 * 480 * 4).fill(230);
    for (let i = 3; i < rgba.length; i += 4) rgba[i] = 255;
    for (let y = 24; y < 448; y += 24) {
      for (let x = 28; x < 550; x += 58) {
        for (let row = y; row < y + 5; row++) {
          for (let col = x; col < x + 44; col++) rgba.set([40, 40, 40, 255], 4 * (row * 640 + col));
        }
      }
    }
    const analyze = (timestampMs: number) =>
      core.analyzeFrame({ width: 640, height: 480, rgba, timestampMs });
    core.resetCapture();
    expect(analyze(0).decision.type).toBe("holdSteady");
    expect(analyze(250).decision.type).toBe("holdSteady");
    const result = analyze(500);
    expect(result.decision.type).toBe("capture");
    expect(result.corners).toBeNull();
    expect(analyze(2000).decision.type).toBe("coolingDown");
    core.resetCapture();
    expect(analyze(2100).decision.type).toBe("holdSteady");
    core.markCaptured(2200);
    expect(analyze(4000).decision.type).toBe("coolingDown");
    core.resetCapture();
  });

  it("rejects a live frame whose buffer does not match its size", () => {
    expect(() =>
      core.analyzeFrame({ width: 640, height: 480, rgba: new Uint8Array(16), timestampMs: 0 }),
    ).toThrow(Error);
  });
});
