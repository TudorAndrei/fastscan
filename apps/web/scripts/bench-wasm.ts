// Micro-benchmark of one scanner WASM build in V8 (the engine of Chromium).
// Usage: node scripts/bench-wasm.ts <path to scanner_wasm*_bg.wasm>
// Run it once per build and compare the medians; each run loads one module.

import { readFileSync } from "node:fs";
import { performance } from "node:perf_hooks";
import * as wasm from "../../../packages/scanner-wasm-pkg/scanner_wasm.js";

const wasmPath = process.argv[2];
if (!wasmPath) throw new Error("usage: bench-wasm.ts <module.wasm>");
wasm.initSync({ module: readFileSync(wasmPath) });

/** A light page with a shadow gradient on a dark desk, as RGBA. */
function page(width: number, height: number): Uint8Array {
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const inside =
        x > width / 8 && x < (width * 7) / 8 && y > height / 10 && y < (height * 9) / 10;
      const text = inside && y % 40 < 3 && x % 9 < 6;
      const base = inside ? (text ? 40 : 235 - Math.floor((60 * x) / width)) : 50;
      const i = (y * width + x) * 4;
      rgba[i] = base;
      rgba[i + 1] = base - 3;
      rgba[i + 2] = base - 10;
      rgba[i + 3] = 255;
    }
  }
  return rgba;
}

/** Minimum and median wall time in ms; the minimum is least affected by other load. */
function time(fn: () => void, runs: number): [number, number] {
  fn(); // warm-up: tier-up and first allocation
  const times: number[] = [];
  for (let i = 0; i < runs; i++) {
    const start = performance.now();
    fn();
    times.push(performance.now() - start);
  }
  times.sort((a, b) => a - b);
  return [times[0] ?? Number.NaN, times[Math.floor(times.length / 2)] ?? Number.NaN];
}

const scanner = new wasm.Scanner(undefined);
const frame = page(640, 480);
const [w, h] = [4000, 3000];
const photo = wasm.RasterImage.fromRgba(w, h, page(w, h));
const full = {
  topLeft: { x: 0, y: 0 },
  topRight: { x: w, y: 0 },
  bottomRight: { x: w, y: h },
  bottomLeft: { x: 0, y: h },
};
const flat = scanner.rectify(photo, full, undefined);

const results = {
  detect_640x480: time(() => scanner.detect(640, 480, frame), 40),
  quality_640x480: time(() => scanner.assessQuality(640, 480, frame), 40),
  rectify_12mp: time(() => scanner.rectify(photo, full, undefined).free(), 11),
  enhance_auto_12mp: time(() => scanner.enhance(flat, undefined).free(), 11),
};
console.log(`${"".padEnd(20)} ${"min ms".padStart(8)} ${"median".padStart(8)}`);
for (const [name, [min, median]] of Object.entries(results)) {
  console.log(`${name.padEnd(20)} ${min.toFixed(1).padStart(8)} ${median.toFixed(1).padStart(8)}`);
}
