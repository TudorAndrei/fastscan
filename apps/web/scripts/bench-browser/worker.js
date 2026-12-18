// Benchmark worker for bench-browser.ts: loads one scanner build, like the app's scanner worker,
// and times the 12 MP operations. The server maps /packages/ to the repository's packages/.

import { bookPage, page } from "../bench-images.js";

const PACKAGES = {
  baseline: ["/packages/scanner-wasm-pkg/scanner_wasm.js", "scanner_wasm_bg.wasm"],
  simd: ["/packages/scanner-wasm-pkg/scanner_wasm.js", "scanner_wasm_simd_bg.wasm"],
  threads: ["/packages/scanner-wasm-threads-pkg/scanner_wasm.js", "scanner_wasm_bg.wasm"],
};

/**
 * Minimum and median wall time in ms; the minimum is least affected by other load.
 * @param {() => void} fn
 * @param {number} runs
 * @returns {[number, number]}
 */
function time(fn, runs) {
  fn(); // warm-up: tier-up and first allocation
  const times = [];
  for (let i = 0; i < runs; i++) {
    const start = performance.now();
    fn();
    times.push(performance.now() - start);
  }
  times.sort((a, b) => a - b);
  return [times[0], times[Math.floor(times.length / 2)]];
}

self.onmessage = async ({ data: { build, threads, runs } }) => {
  try {
    const [glue, module] = PACKAGES[build];
    const wasm = await import(glue);
    await wasm.default({ module_or_path: new URL(module, new URL(glue, location.origin)) });
    if (threads > 0) await wasm.initThreadPool(threads);

    const scanner = new wasm.Scanner(undefined);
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
    const scanBook = (dewarp) =>
      scanner.scan(book, { corners: bookCorners, dewarp, enhancement: { mode: "original" } });
    // The whole page step of the app: rectify and auto enhancement of a 12 MP photo.
    const scanAuto = () => scanner.scan(photo, { corners: full, enhancement: { mode: "auto" } });

    // The pages of every build must be the same bytes (row jobs do not depend on the order).
    const outputs = [scanAuto(), scanBook("on")];
    const digests = [];
    for (const output of outputs) {
      const image = output.takeImage();
      const bytes = image.data();
      image.free();
      digests.push(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)).toHex());
    }

    postMessage({
      digest: digests.join(" "),
      results: {
        rectify_12mp: time(() => scanner.rectify(photo, full, undefined).free(), runs),
        enhance_auto_12mp: time(() => scanner.enhance(flat, undefined).free(), runs),
        scan_auto_12mp: time(() => scanAuto().free(), runs),
        scan_book_12mp_on: time(() => scanBook("on").free(), runs),
      },
    });
  } catch (error) {
    postMessage({ error: String(error) });
  }
};
