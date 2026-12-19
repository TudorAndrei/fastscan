---
id: DEC-20261218-skrifa-and-subsetter-with-a-noto-sans-subset-for-the-pdf-text-layer
kind: decision
title: skrifa and subsetter with a Noto Sans subset for the PDF text layer
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-pdf/src/**/*.rs'
  - deny.toml
policy:
  patterns:
    - id: no-ttf-parser-in-pdf-writer
      language: rust
      rule: |
        kind: identifier
        regex: '^ttf_parser$'
      message: The PDF text layer parses fonts with skrifa; ttf-parser is unmaintained (RUSTSEC-2026-0192).
targets:
  symbols:
    - 'crates/scanner-pdf/src/text.rs#type:TextFont'
    - 'crates/scanner-pdf/src/lib.rs#type:SearchablePage'
---

# skrifa and subsetter with a Noto Sans subset for the PDF text layer

## Context

The searchable PDF draws OCR words invisibly over the page image. Copy and search must return the
correct Unicode text, including Romanian ș and ț. The PDF writer must read font metrics and embed
a font subset. The first plan in the spec listed `ttf-parser` for font parsing.

## Decision

- Parse the font with `skrifa` (fontations) and subset it with `subsetter`. The PDF writer does
  not use `ttf-parser`, as [[match:DEC-20261218-skrifa-and-subsetter-with-a-noto-sans-subset-for-the-pdf-text-layer/no-ttf-parser-in-pdf-writer]] requires.
- Embed Noto Sans Regular (SIL OFL 1.1), stored as a 22 KB subset (`NotoSans-Latin.ttf`) with the
  characters of the OCR languages. Each PDF embeds a further subset with only the glyphs it uses,
  with a CIDToGIDMap and a ToUnicode map. The text uses rendering mode 3 (invisible).

## Consequences

- No unmaintained font parser is in the shipped engine. `ttf-parser` is still in `Cargo.lock`
  through `ab_glyph`, a dev-dependency of `scanner-ocr-paddle` that renders test text;
  `deny.toml` ignores RUSTSEC-2026-0192 for that test-only use.
- Text in scripts outside the subset (for example Greek or Cyrillic) has no glyphs.

## Alternatives considered

- `ttf-parser`: rejected. RUSTSEC-2026-0192 (2026-06-28) marks it unmaintained, with no patched
  version, and names `skrifa` as the alternative. The repository does not record whether the
  advisory was known when the choice was made; the commits only show the change from the planned
  `ttf-parser` to `skrifa`.

## Sources

Technical specification sections 4.1 and 9.2; `crates/scanner-pdf/src/text.rs`,
`crates/scanner-pdf/assets/README.md`; `deny.toml`; commits `6d00aa2`, `bdfe964`.
