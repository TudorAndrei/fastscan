// Display helpers for recognized page text (spec section 14.1, OCR viewer).

import type { BoundingBox, OcrLanguage, OcrResult, TextLine } from "./types";

export const OCR_LANGUAGE_LABELS: Readonly<Record<OcrLanguage, string>> = {
  english: "English",
  romanian: "Romanian",
  german: "German",
  french: "French",
  spanish: "Spanish",
  italian: "Italian",
};

export interface DisplayLine extends TextLine {
  /** True for the first line of a block after the first block. */
  blockStart: boolean;
}

/** The lines of every block, in reading order. */
export function ocrLines(ocr: OcrResult): DisplayLine[] {
  return ocr.blocks.flatMap((block, blockIndex) =>
    block.lines.map((line, lineIndex) => ({
      ...line,
      blockStart: blockIndex > 0 && lineIndex === 0,
    })),
  );
}

/** "92%", or null when the engine reports no confidence. */
export function formatConfidence(confidence: number | null): string | null {
  if (confidence === null || !Number.isFinite(confidence)) return null;
  return `${Math.round(Math.min(Math.max(confidence, 0), 1) * 100)}%`;
}

/** True when the box can be drawn: finite, positive size. */
export function drawable(box: BoundingBox): boolean {
  return (
    [box.x, box.y, box.width, box.height].every(Number.isFinite) && box.width > 0 && box.height > 0
  );
}
