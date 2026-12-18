# 0006. Web Workers for engine calls

- Status: Accepted
- Spec list: ADR-005
- Sources: spec sections 3 and 11; `apps/web/src/workers/`

## Context

Detection, rectification, enhancement, PDF generation and OCR take from milliseconds to seconds.
On the main thread they would block the camera preview and the UI.

## Decision

- All scanner engine calls run in one scanner Web Worker. The WASM methods are synchronous; the
  worker makes them asynchronous for the UI through Comlink (`ScannerApi` in
  `apps/web/src/lib/contracts.ts`).
- Pixel buffers cross with `postMessage` as transferable buffers. The worker keeps decoded photos
  in memory by `photoId`, so the UI sends a full-resolution photo only once.
- Text recognition runs in a second worker (ADR 0008).

## Consequences

- The UI stays responsive during processing.
- Calls in one worker run one at a time. A long job delays the next call in the same worker; this
  is why OCR has its own worker.
- A job is cancelled by terminating the worker (the OCR queue does this for replaced or deleted
  pages).

## Alternatives considered

- Running WASM on the main thread: not recorded as evaluated.
