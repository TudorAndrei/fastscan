// Micro-benchmark of the SIMD128 scanner WASM build in V8 (the engine of Chromium).
// Usage: node scripts/bench-wasm.ts <path to scanner_wasm_bg.wasm>
// Run it on the modules of two commits and compare the medians; each run loads one module.

import { readFileSync } from "node:fs";
import { performance } from "node:perf_hooks";
import * as wasm from "../../../packages/scanner-wasm-pkg/scanner_wasm.js";
import { bookPage, page } from "./bench-images.js";

const wasmPath = process.argv[2];
if (!wasmPath) throw new Error("usage: bench-wasm.ts <module.wasm>");
wasm.initSync({ module: readFileSync(wasmPath) });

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
// "original" rectifies and copies the page; "auto" rectifies and enhances it.
const scanFull = (mode: string) => scanner.scan(photo, { corners: full, enhancement: { mode } });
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

// Live frames come in time order, as in the camera screen.
let timestamp = 0;
const results = {
  analyze_640x480: time(() => scanner.analyzeFrame(640, 480, frame, (timestamp += 100)), 40),
  scan_original_12mp: time(() => scanFull("original").free(), 11),
  scan_auto_12mp: time(() => scanFull("auto").free(), 11),
  // 6.75 MP of page; the difference is the curved page correction.
  scan_book_12mp_off: time(() => scanBook("off").free(), 11),
  scan_book_12mp_on: time(() => scanBook("on").free(), 11),
};
console.log(`${"".padEnd(20)} ${"min ms".padStart(8)} ${"median".padStart(8)}`);
for (const [name, [min, median]] of Object.entries(results)) {
  console.log(`${name.padEnd(20)} ${min.toFixed(1).padStart(8)} ${median.toFixed(1).padStart(8)}`);
}
