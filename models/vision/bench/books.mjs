// Feed the WASM decoder the original encoded images. Only the scorer reads the labels.
import assert from "node:assert/strict";
import { createReadStream, readFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { Scanner, initSync } from "../../../packages/scanner-wasm-pkg/scanner_wasm.js";

initSync({
  module: readFileSync(
    new URL("../../../packages/scanner-wasm-pkg/scanner_wasm_bg.wasm", import.meta.url),
  ),
});
if (process.argv.length < 3) throw Error("Pass one or more Folio NDJSON files");
const scanner = new Scanner(null);
for (const file of process.argv.slice(2)) {
  const ids = new Set();
  let detected = 0,
    accepted = 0,
    centered = 0,
    proposed = 0;
  for await (const line of createInterface({ input: createReadStream(file) })) {
    const { id, width, height, x, y, pixels } = JSON.parse(line);
    assert(!ids.has(id));
    ids.add(id);
    assert.equal(x.length, 3);
    assert.equal(y.length, 3);
    const photo = scanner.decode(Buffer.from(pixels, "base64"));
    assert.equal(photo.width, width);
    assert.equal(photo.height, height);
    const pages = scanner.detectBook(photo);
    photo.free();
    const centerPass = x.every((u) => Math.abs(u - 0.5) <= 0.02);
    if (centerPass) centered++;
    if (!pages) {
      if (centerPass) proposed++;
      continue;
    }
    const [left, right] = pages;
    const a = left.topRight,
      b = left.bottomRight;
    assert.deepEqual(a, right.topLeft);
    assert.deepEqual(b, right.bottomLeft);
    detected++;
    const errors = x.map((u, i) =>
      Math.abs((a.x + ((b.x - a.x) * (y[i] * height - a.y)) / (b.y - a.y)) / width - u),
    );
    if (Math.max(...errors) <= 0.02) {
      accepted++;
      proposed++;
    }
  }
  assert(ids.size > 0);
  console.log(JSON.stringify({ file, images: ids.size, detected, accepted, centered, proposed }));
}
scanner.free();
