// Full-text search index (spec section 2.1). One entry per document (title and tags) and one
// per page with recognized text. Each entry holds the distinct folded words of its text, and a
// multi-entry IndexedDB index on them is the inverted index: a word prefix is one key range.
//
// The entries are derived data. Every change to a title, tags or page text writes its entry in
// the same transaction as the record, and `rebuildSearchIndex` makes them again from the records.

import type { IDBPObjectStore, IDBPTransaction, StoreNames } from "idb";
import type { DocumentRecord, PageRecord } from "../lib/types";
import { snippet, terms, type Snippet } from "../search/text";
import type { FastscanDB, FastscanDatabase } from "./db";

/** `pageId` is "" for the entry of the document title and tags. */
export interface SearchEntry {
  documentId: string;
  pageId: string;
  terms: string[];
}

export interface PageHit {
  pageId: string;
  /** 0-based page position. */
  position: number;
  snippet: Snippet;
}

export interface SearchHit {
  document: DocumentRecord;
  /** The title, split at the first match; undefined when the title does not match. */
  title?: Snippet;
  /** Tags that match a query word. */
  tags: string[];
  /** Pages whose text matches, best first. */
  pages: PageHit[];
}

type SearchStore<Mode extends IDBTransactionMode> = IDBPObjectStore<
  FastscanDB,
  ArrayLike<StoreNames<FastscanDB>>,
  "search",
  Mode
>;

export function documentEntry(document: DocumentRecord): SearchEntry {
  return {
    documentId: document.id,
    pageId: "",
    terms: terms([document.title, ...document.tags].join(" ")),
  };
}

/** The entry of a page, or undefined when it has no recognized words. */
export function pageEntry(page: PageRecord): SearchEntry | undefined {
  const words = page.ocr ? terms(page.ocr.text) : [];
  if (words.length === 0) return undefined;
  return { documentId: page.documentId, pageId: page.id, terms: words };
}

export async function indexDocument(
  store: SearchStore<"readwrite" | "versionchange">,
  document: DocumentRecord,
): Promise<void> {
  await store.put(documentEntry(document));
}

export async function indexPage(
  store: SearchStore<"readwrite" | "versionchange">,
  page: PageRecord,
): Promise<void> {
  const entry = pageEntry(page);
  if (entry) await store.put(entry);
  else await store.delete([page.documentId, page.id]);
}

export async function unindexPage(
  store: SearchStore<"readwrite" | "versionchange">,
  page: Pick<PageRecord, "id" | "documentId">,
): Promise<void> {
  await store.delete([page.documentId, page.id]);
}

/** Every entry of a document: arrays sort after strings, so `[id, []]` ends the range. */
function documentRange(documentId: string): IDBKeyRange {
  return IDBKeyRange.bound([documentId], [documentId, []]);
}

export async function unindexDocument(
  store: SearchStore<"readwrite" | "versionchange">,
  documentId: string,
): Promise<void> {
  await store.delete(documentRange(documentId));
}

/** Clears the index and makes it again from the stored records. Returns the entry count. */
export async function rebuildIndex(
  tx: IDBPTransaction<FastscanDB, ArrayLike<StoreNames<FastscanDB>>, "readwrite" | "versionchange">,
): Promise<number> {
  const store = tx.objectStore("search");
  await store.clear();
  let count = 0;
  let documents = await tx.objectStore("documents").openCursor();
  while (documents) {
    await store.put(documentEntry(documents.value));
    count++;
    documents = await documents.continue();
  }
  let pages = await tx.objectStore("pages").openCursor();
  while (pages) {
    const entry = pageEntry(pages.value);
    if (entry) {
      await store.put(entry);
      count++;
    }
    pages = await pages.continue();
  }
  return count;
}

/** Most page hits that a result lists. */
export const MAX_PAGE_HITS = 20;

/** Matches per document: whether the title/tags entry matched, and which pages. */
interface Matches {
  record: boolean;
  pages: Set<string>;
}

/**
 * Finds the documents where every query word starts a word of the title, the tags or the
 * recognized text. Case and diacritics do not matter. Results with a title match come first,
 * then the most recently updated. `onStale` is called when an entry has no record.
 */
export async function searchIndex(
  db: FastscanDatabase,
  query: string,
  onStale?: () => void,
): Promise<SearchHit[]> {
  const queryTerms = terms(query);
  if (queryTerms.length === 0) return [];
  const tx = db.transaction(["search", "documents", "pages"]);
  const index = tx.objectStore("search").index("terms");

  // Per query word, the documents it matches; a document must match every word.
  let found: Map<string, Matches> | undefined;
  for (const term of queryTerms) {
    const keys = await index.getAllKeys(IDBKeyRange.bound(term, `${term}\uffff`));
    const current = new Map<string, Matches>();
    for (const [documentId, pageId] of keys) {
      if (found && !found.has(documentId)) continue;
      const matches = current.get(documentId) ?? { record: false, pages: new Set<string>() };
      if (pageId === "") matches.record = true;
      else matches.pages.add(pageId);
      current.set(documentId, matches);
    }
    if (found) {
      for (const [documentId, matches] of current) {
        const previous = found.get(documentId);
        if (!previous) continue;
        // Keep every source that matched some word, so snippets show all of them.
        matches.record ||= previous.record;
        for (const pageId of previous.pages) matches.pages.add(pageId);
      }
    }
    found = current;
    if (found.size === 0) return [];
  }

  const hits: SearchHit[] = [];
  let stale = false;
  for (const [documentId, matches] of found ?? []) {
    const document = await tx.objectStore("documents").get(documentId);
    if (!document) {
      stale = true;
      continue;
    }
    const pages: (PageHit & { score: number })[] = [];
    for (const pageId of matches.pages) {
      const page = await tx.objectStore("pages").get(pageId);
      const text = page?.ocr?.text;
      const cut = text === undefined ? undefined : snippet(text, queryTerms);
      if (!page || !cut) {
        stale = true;
        continue;
      }
      const words = new Set(terms(text ?? ""));
      const score = queryTerms.filter((term) => [...words].some((w) => w.startsWith(term))).length;
      pages.push({ pageId, position: page.position, snippet: cut, score });
    }
    pages.sort((a, b) => b.score - a.score || a.position - b.position);
    const title = matches.record ? snippet(document.title, queryTerms, 200) : undefined;
    const tags = matches.record
      ? document.tags.filter((tag) => snippet(tag, queryTerms) !== undefined)
      : [];
    hits.push({
      document,
      ...(title ? { title } : {}),
      tags,
      pages: pages.slice(0, MAX_PAGE_HITS).map(({ score: _score, ...hit }) => hit),
    });
  }
  await tx.done;
  if (stale) onStale?.();
  return hits.sort(
    (a, b) =>
      Number(b.title !== undefined) - Number(a.title !== undefined) ||
      b.document.updatedAt.getTime() - a.document.updatedAt.getTime(),
  );
}
