# iOS simulator results, 2026-12-19

The tests of the [device test plan](device-test-plan.md) that an iOS simulator can do. A
simulator is not a phone: it has no camera, it uses the CPU and the memory of the host Mac, and
it does not apply the memory limit of a phone. Thus a pass here does not replace a test on a
physical device.

## Setup

| Item | Value |
| ---- | ----- |
| Simulator | iPhone 17, iOS 26.5 (runtime 23F77) |
| Browser | Safari 26.5 (user agent `Version/26.5 Mobile/15E148`) |
| Host | Apple M5, 10 cores, 24 GB, macOS 27.2 |
| Build | `mise run build-wasm`, `mise run fetch-models`, `pnpm build`, `vite preview` on `localhost:4173` |
| Photos | Added with `xcrun simctl addmedia`: `fixtures/real/smartdoc/bg01-letter001-f0097.jpg` (1920 × 1080), `fixtures/real/cord/test-064.jpg`, and from them a 12 MP JPEG (4000 × 3000), a 64 MP JPEG (8000 × 8000), a PNG and a HEIC file |

The simulator opens `localhost` as a secure context, so the service worker, the cross-origin
isolation
(DEC-20261218-threaded-wasm-build-cross-origin-isolated-by-the-service-worker)
and the threaded build work without HTTPS. The photo picker of iOS 26.5 gives the original files
to the page; it converts HEIC to JPEG.

## Results

Result values: pass, fail, fixed (failed, then passed after a fix on this branch), partial, not
possible (the simulator cannot do the test).

### Functional tests

| ID  | Result | Notes |
| --- | ------ | ----- |
| F1  | fixed | First start in Safari showed "Could not open your documents: Unable to open cursor". iOS Safari 26.5 fails every `nextunique` IndexedDB cursor. Fix: commit "fix(web): list tags without a nextunique cursor". After the fix, the library shows. Settings shows "Threads (4)". |
| F2  | pass | Share, Add to Home Screen, Open as Web App. The app opens full screen with its icon and name. The Home Screen app has its own storage: the documents of the Safari tab are not in it. |
| F3  | fixed | Offline (server stopped), the installed app opens with its documents. A photo import then waited forever at "Importing 1 of 1". Cause: the pool workers of the threaded build do not load offline (see bug 2). Fix: commit "fix(web): fall back to SIMD when the worker pool does not start". After the fix, the import saves the page offline; Settings shows "SIMD". |
| F4  | partial | Cancel on the camera prompt shows "Camera access is blocked. Allow the camera in your browser settings, or import a photo." and "Import a photo" works. The live view after a later permission needs a camera: not possible. |
| F5–F7 | not possible | Need a camera. |
| F8  | pass | Corner drag, rotate right (90°), B&W filter, Save page. The saved page has the new corners, rotation and filter. |
| F9  | partial | A document with 3 pages and one with 2 pages stay after the app restarts. Reorder and delete of pages: not done. |
| F10 | pass | Export PDF of 3 pages (406 KB). The iOS share sheet opens. Markup shows the pages in order. |
| F11 | partial | The share sheet receives the PDF. Share to another app and JPEG share: not done. |
| F12 | pass | JPEG, PNG and HEIC from the photo library import into one document (3 pages). Safari gives the HEIC photo to the page as JPEG. |
| F13 | not possible | Android only. |
| F14 | pass | Download models: done in less than 2 s on `localhost`. With "Recognize text" on, the page text view shows the text. Confidence 37 % on the 1920 × 1080 letter photo. The document type is "Handwritten note" for a printed letter and a printed paper: a classification error, not a device error. |
| F15–F16 | not done | Backup and sync need files in the Files app and real accounts. |
| F17 | not possible | Needs a camera. |
| F18 | not done | |

### Performance and memory

| ID  | Result | Notes |
| --- | ------ | ----- |
| P1  | not possible | Needs a camera. |
| P3  | fail | OCR of an A4 text page (2480 × 3508, 60 lines, `apps/web/scripts/bench-ocr.ts`): 15.6 s median in Safari. Target: under 3 s. See "OCR fit". |
| P5  | not done | The simulator has no Network panel in this setup. The desktop sizes are in spec section 12.3. |
| P6  | pass (simulator) | The 64 MP photo (8000 × 8000) imports, the corners are correct, and the page saves. The browser does not reload. Peak memory below. |
| P2, P4, P7–P9 | not done | P9 (threads) works on the simulator: "Threads (4)". |

### Storage

| ID  | Result | Notes |
| --- | ------ | ----- |
| S1  | not done | Needs the Safari Web Inspector. |
| S2  | pass | In the Safari tab, "Keep data on this device" shows "The browser did not allow it. Install the app or use it more often, then try again." In the Home Screen app, the request is granted: "Kept on this device: Yes". |
| S3–S6 | not done | |

### Accessibility

agent-device cannot turn on VoiceOver in the simulator. The accessibility tree that it reads is
the tree that VoiceOver uses, so these results are a check of names and roles only.

| ID  | Result | Notes |
| --- | ------ | ----- |
| A1  | partial | Each control in the tree has a name: "Settings", "Import photos", "Scan", each document with its title, page count, date and type. VoiceOver speech: not tested. |
| A4  | partial | The corners are buttons named "Top-left corner" and so on, 45 × 45 pt. The hint "Drag the corner, or use the arrow keys" is in the tree. |
| A5  | partial | The filters are switches with a selected state (Original, Auto, Grayscale, B&W). |
| A6  | partial | "Delete this document?" opens with the focus on Cancel (focus ring visible). |
| A8  | partial | With the largest iOS text size, no text is cut off, because the app does not follow the iOS text size. Safari page zoom changes the text size. |
| A9  | pass | Dark mode: all text is readable. Increase Contrast: not tested. |
| A11 | partial | Corner handles are 45 × 45 pt. Other controls: not measured. |
| A2, A3, A7, A10, A12 | not possible | Need VoiceOver, a camera, Reduce Motion or a hardware keyboard. |

## OCR fit (spec section 17, Phase 0)

`node apps/web/scripts/bench-ocr.ts <browser>` loads the OCR module and the models like the OCR
worker and recognizes a rendered A4 page (300 dpi, 60 lines of 40 px Arial). The desktop runs
had a load average of 5 to 6.

| Item | Measured | Target |
| ---- | -------- | ------ |
| OCR module (`scanner_ocr_wasm_bg.wasm`) | 3,248 KB, 697 KB gzip -9 | None in the spec. It is separate from the scanner module (section 8). |
| Models (detection, recognition, dictionary) | 12.9 MB, 11.9 MB gzip -9 (they do not compress) | None in the spec. |
| Module load, model fetch, engine start (local server) | 19–66 ms, 24–50 ms, 24–47 ms | None. On a phone network, the 12.6 MB download takes most of the time (about 10 s at 10 Mbit/s). |
| Recognition, Chromium 160 | 13.8 s median of 5 | Under 3 s |
| Recognition, Firefox 162 | 13.8 s median of 3 | Under 3 s |
| Recognition, WebKit 27.2 | 15.8 s median of 3 | Under 3 s |
| Recognition, iOS Safari 26.5 (simulator) | 15.6 s median of 3 | Under 3 s |
| Recognition, native CLI, same page | 4.1 s on 1 thread, 1.5 s on 10 threads | – |
| Character error rate | 0.043 in each browser | – |
| Peak memory, Safari tab (simulator, bench page) | 513 MB process footprint | Section 12.3: "OCR memory has a separate budget"; no number |
| Peak memory, native CLI | 415 MB RSS | – |

Result: the OCR module and the models work in every browser, offline after the download, and
give the same text. The OCR does not meet the 3 s target in a browser: the WASM build runs on
one thread and is about 3.5 times slower than the native build on one thread. A phone CPU is
slower than the M5 host, so a phone will take longer.

## Mobile memory (spec section 17, Phase 0)

The memory is the physical footprint of the simulator's WebContent process (the page, the
scanner worker with its 4 pool threads and the OCR worker), read with `footprint` on the host
every 0.25 s. The Home Screen app ran the Threads (4) build. A simulator does not stop a process
at the memory limit of a phone, so these numbers show the memory need, not whether a phone has
the memory.

| Step | Peak process footprint |
| ---- | ---------------------- |
| App idle after start | 85–92 MB |
| Import of the 64 MP photo (decode, detection, crop screen) | 397 MB |
| Model download and SHA-256 check | 503 MB |
| Save of the 64 MP page (full-size scan) and OCR of the page | 646 MB |
| OCR bench page alone (A4 page), new Safari process | 513 MB |

`performance.measureUserAgentSpecificMemory` is not available in Safari (it needs Chromium and
cross-origin isolation), so the host process footprint is the only measurement.

## Bugs found

1. Fixed: iOS Safari 26.5 fails `nextunique` cursors with "UnknownError: Unable to open cursor".
   The library did not open on iOS. `listTags` now visits every key and removes duplicates.
2. Fixed in part: offline, Safari does not send the requests of the pool workers (workers that a
   worker starts) through the service worker. They cannot load their script, and
   `initThreadPool` never settles. The import waited forever. The worker now stops the wait after
   10 s and uses the SIMD build. Open: offline, Safari runs the SIMD build only, and the first
   scan waits up to 10 s. A full fix must let the pool workers load offline (for example, a
   blob URL for the pool worker script, or a precache that a nested worker can read).
3. Open: OCR of a full A4 page takes 14–16 s in the browser. The target is 3 s.
4. Open: the document type is "Handwritten note" for printed pages.
5. Open, low: the app does not follow the iOS text size setting.

## Needs a physical device

The camera tests (F4 after permission, F5–F7, F17, P1, P2), the real memory limits of a phone
(P6–P9), the phone CPU speed (P2–P4), storage eviction (S4), the screen reader tests with
VoiceOver and TalkBack (A1–A7), Reduce Motion (A10), the hardware keyboard (A12), and all
Android tests (D3–D5, F13).
