# fastscan

> Scan paper documents and books to searchable PDF/A in your browser. Offline, local-first PWA
> with edge detection and on-device OCR. Nothing leaves your device.

fastscan is a local-first document scanning Progressive Web App powered by a Rust engine compiled
to WebAssembly. Photos of paper documents and book pages are processed directly in the browser
without uploading files to a backend server.

## Capabilities

- Automatic page edge detection, capture quality checks, auto-capture, and perspective correction.
- Curved book page flattening and split-book scanning, with an optional on-device UVDoc model.
- On-device OCR text recognition using PaddleOCR PP-OCRv5 models verified by SHA-256 digest.
- Multi-page PDF and PDF/A-2b export with invisible searchable text layer and optional AES-256
  password encryption.
- Rule-based document classification and receipt field extraction, plus folders, tags, and
  full-text search.
- Offline storage in IndexedDB and OPFS with complete ZIP backup export and import.
- Optional user-configured sync directly to a WebDAV server, Google Drive OAuth client, or Dropbox
  app.

## Privacy and Architecture

- No backend server, no user accounts, no tracking cookies, and no analytics.
- Runs in Web Workers using multithreaded (COOP/COEP via service worker), SIMD128, or baseline
  WebAssembly builds.
- Dual-licensed under MIT or Apache-2.0.

## Links

- [Source Repository](https://github.com/TudorAndrei/fastscan)
- [Technical Specification](https://github.com/TudorAndrei/fastscan/blob/main/docs/specifications/technical-specification.md)
- [Decision Records](https://github.com/TudorAndrei/fastscan/blob/main/docs/decisions/README.md)
- [Security Review](https://github.com/TudorAndrei/fastscan/blob/main/docs/security/review-2026-12.md)
