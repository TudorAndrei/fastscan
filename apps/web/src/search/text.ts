// Text folding for full-text search (spec section 2.1): case and diacritics do not matter,
// so "stiinta" finds "Știință" and "STRASSE" finds "Straße".

/** Letters that Unicode decomposition does not split into a base letter and a mark. */
const SPECIAL: Readonly<Record<string, string>> = {
  ß: "ss",
  ẞ: "ss",
  æ: "ae",
  Æ: "ae",
  œ: "oe",
  Œ: "oe",
  ø: "o",
  Ø: "o",
  đ: "d",
  Đ: "d",
  ł: "l",
  Ł: "l",
  ı: "i",
};

const MARKS = /\p{M}/gu;
const WORD_CHAR = /[\p{L}\p{N}]/u;

/** Folds one character: no case, no diacritics. Can return "" or more than one character. */
export function foldChar(char: string): string {
  const special = SPECIAL[char];
  if (special !== undefined) return special;
  return char.normalize("NFKD").replace(MARKS, "").toLowerCase();
}

/** Folds a string: no case, no diacritics. */
export function fold(text: string): string {
  let out = "";
  for (const char of text) out += foldChar(char);
  return out;
}

/** Folded words of `text`: letters and digits, in order, with repeats. */
export function words(text: string): string[] {
  return fold(text)
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word !== "");
}

/** Distinct folded words of `text`. */
export function terms(text: string): string[] {
  return [...new Set(words(text))];
}

/** A part of a text, with the matched words marked. */
export interface Snippet {
  /** Text before the match; starts with "…" when cut. */
  before: string;
  match: string;
  /** Text after the match; ends with "…" when cut. */
  after: string;
}

interface Folded {
  text: string;
  /** For each folded character, the index of its source character in the original. */
  source: number[];
}

function foldWithMap(text: string): Folded {
  let folded = "";
  const source: number[] = [];
  let index = 0;
  for (const char of text) {
    const part = foldChar(char);
    folded += part;
    for (let i = 0; i < part.length; i++) source.push(index);
    index += char.length;
  }
  return { text: folded, source };
}

/** Index of `term` at the start of a word in `folded`, from `from`, or -1. */
function findWordStart(folded: string, term: string, from = 0): number {
  for (let at = folded.indexOf(term, from); at !== -1; at = folded.indexOf(term, at + 1)) {
    if (at === 0 || !WORD_CHAR.test(folded.charAt(at - 1))) return at;
  }
  return -1;
}

/** End of the word that contains the folded index `at`. */
function wordEnd(folded: string, at: number): number {
  let end = at;
  while (end < folded.length && WORD_CHAR.test(folded.charAt(end))) end++;
  return end;
}

/**
 * Finds the first word in `text` that starts with one of the folded `queryTerms` and returns
 * it with up to `context` characters around it, cut at spaces. Undefined when nothing matches.
 */
export function snippet(text: string, queryTerms: string[], context = 60): Snippet | undefined {
  const folded = foldWithMap(text);
  let best = -1;
  let bestTerm = "";
  for (const term of queryTerms) {
    const at = findWordStart(folded.text, term);
    if (at !== -1 && (best === -1 || at < best)) {
      best = at;
      bestTerm = term;
    }
  }
  if (best === -1) return undefined;
  const end = wordEnd(folded.text, best + bestTerm.length);
  const start = folded.source[best] ?? 0;
  const stop = end < folded.source.length ? (folded.source[end] ?? text.length) : text.length;

  let from = Math.max(0, start - context);
  if (from > 0) {
    const space = text.indexOf(" ", from);
    from = space !== -1 && space < start ? space + 1 : from;
  }
  let to = Math.min(text.length, stop + context);
  if (to < text.length) {
    const space = text.lastIndexOf(" ", to);
    to = space > stop ? space : to;
  }
  const clean = (part: string): string => part.replace(/\s+/g, " ");
  return {
    before: (from > 0 ? "…" : "") + clean(text.slice(from, start)),
    match: clean(text.slice(start, stop)),
    after: clean(text.slice(stop, to)) + (to < text.length ? "…" : ""),
  };
}
