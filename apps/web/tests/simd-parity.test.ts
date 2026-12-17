// The SIMD128 and baseline WASM builds must give the same bytes for the same input.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import type { EnhanceMode, Quadrilateral } from "../src/lib/types";

// Odd sizes, so the SIMD kernels also run their scalar tails.
const WIDTH = 301;
const HEIGHT = 211;
const CORNERS: Quadrilateral = {
  topLeft: { x: 40.5, y: 20.25 },
  topRight: { x: 270, y: 31 },
  bottomRight: { x: 281.75, y: 190 },
  bottomLeft: { x: 25, y: 178.5 },
};
const MODES: EnhanceMode[] = ["auto", "grayscale", "blackAndWhite"];

/** A page with a lighting gradient, text lines and deterministic noise, as RGBA. */
function photo(): Uint8Array {
  const rgba = new Uint8Array(WIDTH * HEIGHT * 4);
  let seed = 12345;
  for (let y = 0; y < HEIGHT; y++) {
    for (let x = 0; x < WIDTH; x++) {
      seed = (seed * 1103515245 + 12345) >>> 0;
      const noise = (seed >>> 24) % 17;
      const page = x > 30 && x < 285 && y > 18 && y < 192;
      const ink = page && y % 13 < 2 && x % 7 < 5;
      const base = page ? (ink ? 35 : 250 - Math.floor((90 * x) / WIDTH)) : 60;
      const i = (y * WIDTH + x) * 4;
      rgba[i] = Math.min(255, base + noise);
      rgba[i + 1] = Math.max(0, base - 8 + noise);
      rgba[i + 2] = Math.max(0, base - 20 + noise);
      rgba[i + 3] = 255 - (x % 3);
    }
  }
  return rgba;
}

/** Runs the pipeline steps with one build and returns every output. */
async function outputs(file: string): Promise<{ glue: object; results: unknown[] }> {
  // A fresh copy of the glue module, so each build gets its own instance.
  vi.resetModules();
  const wasm = await import("$wasm/scanner_wasm.js");
  const path = fileURLToPath(
    new URL(`../../../packages/scanner-wasm-pkg/${file}`, import.meta.url),
  );
  wasm.initSync({ module: readFileSync(path) });

  const scanner = new wasm.Scanner(undefined);
  const rgba = photo();
  const image = wasm.RasterImage.fromRgba(WIDTH, HEIGHT, rgba);
  const results: unknown[] = [
    scanner.detect(WIDTH, HEIGHT, rgba),
    scanner.assessQuality(WIDTH, HEIGHT, rgba),
  ];
  for (const interpolation of ["bilinear", "bicubic"]) {
    const flat = scanner.rectify(image, CORNERS, { interpolation });
    results.push(flat.data());
    for (const mode of MODES) {
      const options = { mode, brightness: 0.1, contrast: 0.2, sharpen: 1.5 };
      const enhanced = scanner.enhance(flat, options);
      results.push(enhanced.data());
      enhanced.free();
    }
    flat.free();
  }
  const thumb = scanner.thumbnail(image, 64);
  results.push(thumb.data());
  thumb.free();
  image.free();
  scanner.free();
  return { glue: wasm, results };
}

describe("SIMD build", () => {
  it("gives the same bytes as the baseline build", async () => {
    const { glue: baselineGlue, results: baseline } = await outputs("scanner_wasm_bg.wasm");
    const { glue: simdGlue, results: simd } = await outputs("scanner_wasm_simd_bg.wasm");
    // Each build ran in its own instance of the glue.
    expect(simdGlue).not.toBe(baselineGlue);
    expect(simd.length).toBe(baseline.length);
    simd.forEach((value, i) => expect(value, `output ${i}`).toEqual(baseline[i]));
  });
});
