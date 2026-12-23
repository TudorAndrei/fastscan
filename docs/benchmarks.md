# Benchmarks

`cargo bench -p scanner-engine` on synthetic input, native release build, one thread (the
`parallel` feature is off). Measured on 2026-12-19 on an Apple M5 (10 cores, 24 GB, macOS 27.2.1,
Rust 1.100.1). The machine was not idle: the load average was 2.4 at the start and 4.5 at the
end of the run. The table shows the Criterion median; the 2026-12-18 run is in brackets.

| Operation                  | Measured | Spec target |
| -------------------------- | -------- | ----------- |
| Detection, 640 × 480       | 10.5 ms with the color planes, measured 2026-12-19 (9.2 ms without them) | < 33 ms |
| Quality, 640 × 480         | 1.1 ms (1.1 ms) | < 15 ms |
| Detection with full-resolution corner refinement, 12 MP | 16.6 ms with the color planes, measured 2026-12-19 (19.4 ms without them) | none |
| Rectification, 12 MP       | 98.1 ms (94.7 ms) | < 500 ms |
| Auto enhancement, 12 MP    | 199 ms, 181–227 ms in this run (125 ms) | < 750 ms |
| Curved book page, 12 MP photo (4.6 MP page) | 45.7 ms, 41.0 ms without correction (41.7 ms, 38.6 ms) | none |
| Curved page that fills a 12 MP photo, from its text lines (measured 2026-12-19) | 137 ms (111 ms without correction) | none |

Peak memory: `crates/scanner-testkit/tests/memory.rs` measures 8.4 bytes per photo pixel for a
whole scan (about 101 MB for 12 MP; the target is under 150 MB).
`crates/scanner-wasm/tests/largest_images.rs` runs the web app's photo path on 64 MP photos in
the WASM builds: the peak heap is 664–673 MiB, and the linear memory 745–867 MiB, inside the
threaded build's 1 GiB (spec section 12.2). A 10-page PDF of 12 MP JPEG pages takes 4 ms in the
SIMD build (target under 3 s).

`apps/web/scripts/bench-wasm.ts` measures one scanner module in V8 (Node.js); the spec gives the
curved page results (section 6.6). `apps/web/scripts/bench-browser.ts` compares the builds in
Chromium, Firefox and WebKit (Playwright) on the same machine. Median for a 12 MP photo,
rectification and auto enhancement, in Chromium 160 on 2026-12-19 (load average 7 to 9): 670 ms
SIMD128, 425 ms with 4 threads (spec section 11.2 has all browsers of the 2026-12-18 run). The
scripts now time full `scan` calls, so do not compare new results directly with these values.
WASM timings in a browser on a phone are not measured yet.

Release WASM sizes after `mise run build-wasm` (gzip -9, 2026-12-23):

| Module | Size | gzip -9 |
| ------ | ---- | ------- |
| Scanner, SIMD128 (`scanner-wasm-pkg/scanner_wasm_bg.wasm`) | 2,971 KB | 903 KB |
| Scanner, threaded (`scanner-wasm-threads-pkg/scanner_wasm_bg.wasm`) | 3,125 KB | 941 KB |
| OCR, SIMD128 (`scanner-ocr-wasm-pkg/scanner_ocr_wasm_bg.wasm`) | 3,299 KB | 708 KB |

The target for the scanner module is under 2 MB compressed. The app loads only one scanner build,
and loads the OCR module only for text recognition. 1 KB is 1,000 bytes.
