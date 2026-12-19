---
id: DEC-20261218-deterministic-rules-for-document-classification-and-receipt-extraction
kind: decision
title: Deterministic rules for document classification and receipt extraction
status: accepted
date: 2026-12-18
governs:
  - 'crates/scanner-extract/src/**/*.rs'
targets:
  symbols:
    - 'crates/scanner-extract/src/classify.rs#fn:classify'
    - 'crates/scanner-extract/src/receipt.rs#fn:extract_receipt'
    - 'crates/scanner-extract/src/lib.rs#type:DocumentType'
    - 'crates/scanner-extract/src/lib.rs#type:ReceiptData'
---

# Deterministic rules for document classification and receipt extraction

## Context

After OCR, the app should know the document type (receipt, invoice, contract, business card, book,
handwritten note, other) and read receipt fields. This must run on the device, in the six OCR
languages, and be testable.

## Decision

`scanner-extract` uses rules, not an ML model:

- Classification adds the weights of matched cues: words in the six languages, patterns (a column
  of amounts, e-mail addresses, phone numbers, prose rows, chapter headings), page shape and the
  mean word confidence. The highest score wins if it is at least 1.5; otherwise the type is
  `other`. The result lists every matched cue.
- Receipt extraction reads merchant, tax id, date, time, currency, subtotal, total, tax lines,
  payment method and items. Amounts are exact (not floating point) and parse the common
  locale formats. Each value keeps its source word boxes and a confidence.

## Consequences

- The same input always gives the same result, and the result explains itself (matched cues).
- No model download, no added WASM size for a model, and no model licence.
- Accuracy depends on the rules and on OCR quality. It is tested on synthetic OCR pages
  (`scanner-testkit`), not on real documents.
- A type the user chose and fields the user edited are not changed by a later analysis.

## Alternatives considered

- An ML classifier or layout model: the spec's phase 5 lists "ML detection" and "classification";
  for classification and extraction, rules were chosen. The repository does not record a
  comparison with a model.

## Sources

Technical specification section 13.5; `crates/scanner-extract`; commit `ddd1c2b`.
