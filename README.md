# fastscan

A local-first document scanning PWA. A Rust engine, compiled to WebAssembly, turns photos of
paper documents into flat, clean page images and PDFs in the browser. Processing runs on the
device. Sync is optional and uses storage that you select.

## Documentation

- [Technical specification](docs/specifications/technical-specification.md)
- [Project status and known limits](docs/status.md)
- [Benchmarks](docs/benchmarks.md)
- [Decision records](docs/decisions/README.md)
- [OCR models](models/README.md) and [vision experiments](models/vision/README.md)
- [Real photo fixtures](fixtures/real/README.md) and [fuzzing](fuzz/README.md)

## Setup

[mise](https://mise.jdx.dev/) installs the pinned tools and the git hooks. Builds share one
cache across worktrees through [mr boxington](https://mr-boxington.jdx.dev/).

```sh
mise install
pnpm install
mise run build-wasm    # build the scanner and OCR modules in packages/
mise run fetch-models  # optional: OCR and UVDoc models for local development
pnpm dev               # web app at http://localhost:5173
```

## Development

```sh
mise run test          # Rust, WASM and web unit tests
mise run lint          # all checks
mise run fmt           # all formatters
mise run bless-goldens # rewrite the visual regression goldens
mise run eval          # measure the engine on fixtures/real/
mise run fuzz          # fuzz the decoder, the PDF writer and the PDF reader
pnpm --filter @fastscan/web test:pwa # browser behavior tests
```

`mise tasks` lists all tasks. Lint and format checks are in `hk.pkl` and run as git hooks, not in
CI. CI runs the tests and the WASM build. [criv](https://github.com/TudorAndrei/criv) checks the
links between the decision records and the code.

The behavior specifications are Gherkin files: `crates/scanner-features/features/` for the engine
and `apps/web/features/` for the web app.

## Structure

| Path | Contents |
| ---- | -------- |
| `apps/web` | Offline Svelte 5 PWA; a push to `main` deploys it to GitHub Pages |
| `crates/scanner-engine` | Pipeline facade over the core, vision, geometry, quality, enhance, codecs, PDF and extraction crates |
| `crates/scanner-ocr`, `scanner-ocr-paddle` | OCR interface and the PaddleOCR backend |
| `crates/scanner-wasm`, `scanner-ocr-wasm` | Browser modules for the scanner and for OCR and UVDoc |
| `crates/scanner-cli` | `fastscan` command-line tool |
| `crates/scanner-eval` | `fastscan-eval`: measurements on real photos |
| `crates/scanner-testkit`, `scanner-features` | Synthetic photos, regression tests and Gherkin tests |
| `models` | Model manifest, export tools and vision experiments |

The specification describes [each crate](docs/specifications/technical-specification.md).

## CLI

The `fastscan` tool runs the same engine natively. The deploy uses it to download the OCR models.

```sh
cargo run --release -p scanner-cli -- --help
cargo run --release -p scanner-cli -- scan photo.jpg -o page.jpg --mode auto
cargo run --release -p scanner-cli -- pdf p1.jpg p2.jpg -o doc.pdf --paper a4
cargo run --release -p scanner-cli -- models download
```

## Using the web app

For an open book, select **Split book** in the crop editor. Check **Left** and
**Right** and move the corners if necessary. **Save 2 pages** saves the left page
first. Both pages use the same filter, rotation and page size. Each page keeps
its own copy of the photo so that you can edit it later. If the binding is unclear,
the editor starts with a center split. **Single page** restores the original crop.

For a crumpled or curved page, use the optional [UVDoc model](models/vision/uvdoc/README.md#export-the-model-for-the-web-app).
Select **Flatten with UVDoc** in the crop editor. The first use downloads
the model. For offline use, select **Settings → Page flattening → Download
UVDoc model** before you disconnect. Check the text and edges before saving.
For a book, apply the correction to each side separately. The app keeps the
correction when you remove the model.

Automatic capture checks motion and print when the page fills the frame.
Check that all text is visible before saving. Use the shutter if automatic
capture misses a page. See the [camera tests](models/vision/bench/README.md).

Sync has no deploy settings. Each user sets up their own sync target in Settings → Sync: a
WebDAV folder URL with an app password, or the client ID of their own Google Cloud OAuth client
or the app key of their own Dropbox app. Settings shows the redirect URI to register and the
setup steps (spec section 13.4). Thus the Content Security Policy allows connections to any
HTTPS host (`connect-src 'self' https:`); an injected script could send data to any HTTPS host
(spec section 15.1).
