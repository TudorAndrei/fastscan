// User preferences and their parsers. Values from localStorage and from form
// controls are untrusted strings or JSON; they become typed values here, once.

import type { EnhanceMode, OcrLanguage, PdfPageSize } from "./types";

export interface Settings {
  defaultMode: EnhanceMode;
  autoCapture: boolean;
  pdfPageSize: PdfPageSize;
  pdfMarginPt: number;
  /** JPEG quality, 1..100. */
  jpegQuality: number;
  /** Export PDF/A-2b for long-term archiving. */
  pdfArchival: boolean;
  /** Recognize the text of each new or edited page (needs the OCR models). */
  ocrEnabled: boolean;
  /** Main language of the documents; Romanian turns ş and ţ into ș and ț. */
  ocrLanguage: OcrLanguage;
}

export const DEFAULT_SETTINGS: Readonly<Settings> = {
  defaultMode: "auto",
  autoCapture: true,
  pdfPageSize: { type: "a4" },
  pdfMarginPt: 0,
  jpegQuality: 85,
  pdfArchival: false,
  ocrEnabled: false,
  ocrLanguage: "english",
};

export const OCR_LANGUAGES = [
  "english",
  "romanian",
  "german",
  "french",
  "spanish",
  "italian",
] as const satisfies readonly OcrLanguage[];

export const ENHANCE_MODES = [
  "original",
  "auto",
  "grayscale",
  "blackAndWhite",
] as const satisfies readonly EnhanceMode[];

/** Page sizes that the settings screen offers; `custom` is not one of them. */
export const PRESET_PAGE_SIZES = ["fitImage", "a4", "usLetter", "usLegal", "a3"] as const;
export type PresetPageSize = (typeof PRESET_PAGE_SIZES)[number];

function oneOf<T extends string>(values: readonly T[], value: unknown): T | undefined {
  return values.find((candidate) => candidate === value);
}

export function parseEnhanceMode(value: unknown): EnhanceMode | undefined {
  return oneOf(ENHANCE_MODES, value);
}

export function parseOcrLanguage(value: unknown): OcrLanguage | undefined {
  return oneOf(OCR_LANGUAGES, value);
}

export function parsePresetPageSize(value: unknown): PresetPageSize | undefined {
  return oneOf(PRESET_PAGE_SIZES, value);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function positive(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined;
}

export function parsePdfPageSize(value: unknown): PdfPageSize | undefined {
  if (!isRecord(value)) return undefined;
  if (value.type === "custom") {
    const widthPt = positive(value.widthPt);
    const heightPt = positive(value.heightPt);
    return widthPt && heightPt ? { type: "custom", widthPt, heightPt } : undefined;
  }
  const preset = parsePresetPageSize(value.type);
  return preset ? { type: preset } : undefined;
}

function margin(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
}

function quality(value: unknown): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= 100
    ? value
    : undefined;
}

/**
 * Reads stored settings. A missing or invalid field takes its default, so an
 * old or damaged entry never puts an untyped value into the app.
 */
export function parseSettings(stored: unknown): Settings {
  const raw = isRecord(stored) ? stored : {};
  return {
    defaultMode: parseEnhanceMode(raw.defaultMode) ?? DEFAULT_SETTINGS.defaultMode,
    autoCapture:
      typeof raw.autoCapture === "boolean" ? raw.autoCapture : DEFAULT_SETTINGS.autoCapture,
    pdfPageSize: parsePdfPageSize(raw.pdfPageSize) ?? { ...DEFAULT_SETTINGS.pdfPageSize },
    pdfMarginPt: margin(raw.pdfMarginPt) ?? DEFAULT_SETTINGS.pdfMarginPt,
    jpegQuality: quality(raw.jpegQuality) ?? DEFAULT_SETTINGS.jpegQuality,
    pdfArchival:
      typeof raw.pdfArchival === "boolean" ? raw.pdfArchival : DEFAULT_SETTINGS.pdfArchival,
    ocrEnabled: typeof raw.ocrEnabled === "boolean" ? raw.ocrEnabled : DEFAULT_SETTINGS.ocrEnabled,
    ocrLanguage: parseOcrLanguage(raw.ocrLanguage) ?? DEFAULT_SETTINGS.ocrLanguage,
  };
}
