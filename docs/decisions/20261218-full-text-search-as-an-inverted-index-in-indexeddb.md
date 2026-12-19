---
id: DEC-20261218-full-text-search-as-an-inverted-index-in-indexeddb
kind: decision
title: Full-text search as an inverted index in IndexedDB
status: accepted
date: 2026-12-18
governs:
  - apps/web/src/storage/search.ts
  - apps/web/src/search/text.ts
targets:
  symbols:
    - 'apps/web/src/storage/search.ts#fn:searchIndex'
    - 'apps/web/src/storage/search.ts#fn:indexPage'
    - 'apps/web/src/storage/search.ts#fn:rebuildIndex'
    - 'apps/web/src/search/text.ts#fn:fold'
---

# Full-text search as an inverted index in IndexedDB

## Context

Users search the library by title, tags and recognized text, in languages with diacritics. Users
often type words without diacritics. All data is local.

## Decision

- Schema version 4 adds a `search` store: one entry per document (title and tags) and one per page
  with recognized text. Each entry holds the distinct words of its text, folded to lower case and
  without diacritics ("Știință" becomes "stiinta").
- A multi-entry `terms` index on these words is the inverted index. A word prefix is one key
  range.
- Each change of a title, tags or page text, each delete and each backup import writes its
  entries in the same transaction as the records.
- The index is derived data. `rebuildSearchIndex` makes it again from the records; a search that
  finds an entry without a record starts a rebuild.

## Consequences

- No search library and no server. Search is case- and diacritic-insensitive.
- Measured with 1,000 pages of 250 words in `fake-indexeddb` (slower than a browser): a rare word
  about 1 ms, a prefix that matches every page about 0.4 s, a full rebuild about 0.6 s.
- No ranking by relevance or phrase search is recorded in the spec.

## Alternatives considered

- A JavaScript full-text search library: not recorded as evaluated.

## Sources

Technical specification section 13.2; `apps/web/src/storage/search.ts`; commit `5d7a4e7`.
