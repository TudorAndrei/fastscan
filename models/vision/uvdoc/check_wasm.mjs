// Run from the repository root after build-wasm and export_onnx.py.
// Supply a benchmark folder and an output folder to also render the textures.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { initSync, predictUvdoc } from "../../../packages/scanner-ocr-wasm-pkg/scanner_ocr_wasm.js";
import * as api from "../../../packages/scanner-wasm-pkg/scanner_wasm.js";

const [folder, data, output] = process.argv.slice(2);
if (!folder || Boolean(data) !== Boolean(output)) {
  throw new Error("Usage: node check_wasm.mjs EXPORT [UVDoc_benchmark OUTPUT]");
}
const read = (file) => new Uint8Array(readFileSync(join(folder, file)));
const weights = read("uvdoc.onnx");
assert.equal(
  createHash("sha256").update(weights).digest("hex"),
  "d4e9d2544a6d04e8a0734aa519367f99d740366c1bdbc5be3a8e9faac01086f6",
);
initSync({ module: readFileSync("packages/scanner-ocr-wasm-pkg/scanner_ocr_wasm_bg.wasm") });
const grid = predictUvdoc(weights, new Float32Array(read("input.f32").buffer));
const expected = new Float32Array(read("grid.f32").buffer);
assert.equal(grid.length, 2 * 45 * 31);
assert.equal(expected.length, grid.length);
const max = Math.max(...grid.map((v, i) => Math.abs(v - expected[i])));
console.log(JSON.stringify({ maxAbsoluteGridError: max }));
assert(max <= 1e-4);

if (data) {
  api.initSync({ module: readFileSync("packages/scanner-wasm-pkg/scanner_wasm_bg.wasm") });
  const scanner = new api.Scanner(null);
  mkdirSync(output, { recursive: true });
  const files = readdirSync(join(data, "img"))
    .filter((f) => f.endsWith(".png"))
    .sort();
  assert.equal(files.length, 50);
  for (const file of files) {
    const photo = scanner.decode(readFileSync(join(data, "img", file)));
    const { width, height } = photo;
    const corners = {
      topLeft: { x: 0, y: 0 },
      topRight: { x: width, y: 0 },
      bottomRight: { x: width, y: height },
      bottomLeft: { x: 0, y: height },
    };
    const input = scanner.uvdocInput(photo, corners);
    photo.free();
    const prediction = predictUvdoc(weights, input);
    const texture = scanner.decode(readFileSync(join(data, "warped_textures", file)));
    const enhancement = { mode: "original", sharpen: 0, contrast: 0, brightness: 0 };
    const result = scanner.scanUvdoc(texture, { corners, enhancement }, prediction);
    const page = result.takeImage();
    assert.equal(page.width, width);
    assert.equal(page.height, height);
    writeFileSync(join(output, file), scanner.encode(page, { type: "png" }));
    writeFileSync(join(output, file + ".f32"), prediction);
    page.free();
    texture.free();
  }
  scanner.free();
}
