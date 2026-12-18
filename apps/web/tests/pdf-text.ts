// Reads the text layer of a PDF that fastscan wrote: inflates the streams, reads the ToUnicode
// map of the embedded font and decodes the 2-byte strings that each content stream shows.
// It is only for fastscan's own output (one font, `(...) Tj` or `<...> Tj`), not a general
// PDF reader.

import { inflateSync } from "node:zlib";

export interface PdfTextLayer {
  /** Shown text of each content stream that has text, in file order. */
  texts: string[];
  /** True when every text object uses rendering mode 3 (invisible). */
  invisible: boolean;
}

const latin1 = new TextDecoder("latin1");

function streams(pdf: Uint8Array): string[] {
  const file = latin1.decode(pdf);
  const out: string[] = [];
  const pattern = /stream\r?\n/g;
  for (let match = pattern.exec(file); match; match = pattern.exec(file)) {
    if (file.slice(match.index - 3, match.index) === "end") continue;
    const start = match.index + match[0].length;
    const end = file.indexOf("endstream", start);
    if (end === -1) break;
    const dict = file.slice(file.lastIndexOf(" obj", match.index), match.index);
    let body = pdf.subarray(start, end);
    if (dict.includes("/FlateDecode")) {
      try {
        body = inflateSync(body);
      } catch {
        pattern.lastIndex = end;
        continue;
      }
    }
    out.push(latin1.decode(body));
    pattern.lastIndex = end + "endstream".length;
  }
  return out;
}

function utf16Hex(hex: string): string {
  const codes: number[] = [];
  for (let i = 0; i + 4 <= hex.length; i += 4) codes.push(Number.parseInt(hex.slice(i, i + 4), 16));
  return String.fromCharCode(...codes);
}

/** Bytes of a PDF literal string body (between the parentheses). */
function literalBytes(body: string): number[] {
  const bytes: number[] = [];
  const escapes: Record<string, number> = { n: 10, r: 13, t: 9, b: 8, f: 12 };
  for (let i = 0; i < body.length; i++) {
    const char = body.charAt(i);
    if (char !== "\\") {
      bytes.push(char.charCodeAt(0));
      continue;
    }
    const next = body.charAt(++i);
    const octal = /^[0-7]{1,3}/.exec(body.slice(i, i + 3))?.[0];
    if (octal) {
      bytes.push(Number.parseInt(octal, 8));
      i += octal.length - 1;
    } else {
      bytes.push(escapes[next] ?? next.charCodeAt(0));
    }
  }
  return bytes;
}

export function readPdfTextLayer(pdf: Uint8Array): PdfTextLayer {
  const all = streams(pdf);
  const toUnicode = new Map<number, string>();
  for (const stream of all) {
    if (!stream.includes("beginbfchar")) continue;
    for (const [, cid, unicode] of stream.matchAll(/<([0-9A-Fa-f]{4})>\s*<([0-9A-Fa-f]+)>/g)) {
      if (cid && unicode) toUnicode.set(Number.parseInt(cid, 16), utf16Hex(unicode));
    }
  }
  const texts: string[] = [];
  let invisible = true;
  for (const stream of all) {
    if (!/\bBT\b/.test(stream)) continue;
    let text = "";
    const shown = /(?:\(((?:\\.|[^\\)])*)\)|<([0-9A-Fa-f]*)>)\s*Tj/gs;
    for (const [, literal, hex] of stream.matchAll(shown)) {
      const bytes =
        literal !== undefined
          ? literalBytes(literal)
          : (hex?.match(/../g) ?? []).map((pair) => Number.parseInt(pair, 16));
      for (let i = 0; i + 1 < bytes.length; i += 2) {
        text += toUnicode.get(((bytes[i] ?? 0) << 8) | (bytes[i + 1] ?? 0)) ?? "\uFFFD";
      }
    }
    if (text === "") continue;
    texts.push(text.trim());
    const objects = stream.split(/\bBT\b/).slice(1);
    if (!objects.every((object) => /\b3\s+Tr\b/.test(object))) invisible = false;
  }
  return { texts, invisible };
}
