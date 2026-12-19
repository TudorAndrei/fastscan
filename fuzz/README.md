# Fuzzing

[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) targets for the code that reads untrusted
input:

| Target   | What it feeds                         | What must hold                                            |
| -------- | ------------------------------------- | --------------------------------------------------------- |
| `decode` | Arbitrary bytes to `scanner_codecs::decode` | No panic; output within the limits; size matches `probe` |
| `pdf`    | Arbitrary pages and options to `scanner_pdf::write_pdf` | No panic; every PDF parses with lopdf, one page per input, finite non-empty `MediaBox` |
| `pdf_edit` | Arbitrary bytes to `page_count`, `split_pdf` and `merge_pdfs` | No panic; every split part and merged PDF parses again, with the expected page count |

```sh
mise run fuzz              # each target for 60 s
mise run fuzz 300          # each target for 300 s
mise run fuzz 600 pdf      # one target (decode, pdf or pdf_edit)
```

libFuzzer needs nightly Rust. The `fuzz` task installs a pinned nightly and cargo-fuzz for
itself only (`tools` in `mise.toml`); every other task stays on the pinned stable toolchain.
This directory is its own Cargo workspace with its own `Cargo.lock`, so the main workspace,
Clippy and cargo-deny do not see it.

`seeds/<target>/` holds the small checked-in starting inputs. libFuzzer writes the inputs it
finds to `corpus/<target>/` and crashes to `artifacts/<target>/`; neither is committed.
Reproduce a crash with `cargo fuzz run <target> <file>` (same nightly), then add a regular
test for it before the fix.
