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

/**
 * A light page whose top and bottom edges bow by 4% of its height, like a page of an open
 * book, with text lines that follow the bow, as RGBA.
 */
function bookPage(width: number, height: number): Uint8Array {
  const rgba = new Uint8Array(width * height * 4);
  const [left, right] = [width / 8, (width * 7) / 8];
  const [top, bottom] = [height / 10, (height * 9) / 10];
  for (let x = 0; x < width; x++) {
    const t = (x - left) / (right - left);
    const bow = t >= 0 && t <= 1 ? 0.04 * (bottom - top) * 4 * t * (1 - t) : 0;
    for (let y = 0; y < height; y++) {
      const v = (y + bow * (1 - (2 * (y - top)) / (bottom - top)) - top) / (bottom - top);
      const inside = t > 0 && t < 1 && v > 0 && v < 1;
      const text = inside && v > 0.1 && v < 0.9 && (v * 60) % 1 < 0.3 && x % 9 < 6;
      const base = inside ? (text ? 40 : 230) : 50;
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
const book = wasm.RasterImage.fromRgba(w, h, bookPage(w, h));
const bookCorners = {
  topLeft: { x: w / 8, y: h / 10 },
  topRight: { x: (w * 7) / 8, y: h / 10 },
  bottomRight: { x: (w * 7) / 8, y: (h * 9) / 10 },
  bottomLeft: { x: w / 8, y: (h * 9) / 10 },
};
const scanBook = (dewarp: string) =>
  scanner.scan(book, { corners: bookCorners, dewarp, enhancement: { mode: "original" } });
const report = scanBook("on");
if (!(report.metadata as { dewarp: { applied: boolean } }).dewarp.applied) {
  throw new Error("the book page was not corrected");
}
report.free();

const results = {
  detect_640x480: time(() => scanner.detect(640, 480, frame), 40),
  quality_640x480: time(() => scanner.assessQuality(640, 480, frame), 40),
  rectify_12mp: time(() => scanner.rectify(photo, full, undefined).free(), 11),
  enhance_auto_12mp: time(() => scanner.enhance(flat, undefined).free(), 11),
  // 6.75 MP of page; the difference is the curved page correction.
  scan_book_12mp_off: time(() => scanBook("off").free(), 11),
  scan_book_12mp_on: time(() => scanBook("on").free(), 11),
};
console.log(`${"".padEnd(20)} ${"min ms".padStart(8)} ${"median".padStart(8)}`);
for (const [name, [min, median]] of Object.entries(results)) {
  console.log(`${name.padEnd(20)} ${min.toFixed(1).padStart(8)} ${median.toFixed(1).padStart(8)}`);
}
