// User preferences, kept in localStorage (per-device convenience only).

import type { EnhanceMode, PdfPageSize } from "./types";

export interface Settings {
  defaultMode: EnhanceMode;
  autoCapture: boolean;
  pdfPageSize: PdfPageSize;
  pdfMarginPt: number;
  jpegQuality: number;
}

const KEY = "fastscan.settings.v1";

const DEFAULTS: Settings = {
  defaultMode: "auto",
  autoCapture: true,
  pdfPageSize: { type: "a4" },
  pdfMarginPt: 0,
  jpegQuality: 85,
};

function load(): Settings {
  try {
    const raw = localStorage.getItem(KEY);
    return raw ? { ...DEFAULTS, ...(JSON.parse(raw) as Partial<Settings>) } : { ...DEFAULTS };
  } catch {
    return { ...DEFAULTS };
  }
}

const state = $state<Settings>(load());

export const settings = {
  get value(): Settings {
    return state;
  },
  update(patch: Partial<Settings>): void {
    Object.assign(state, patch);
    try {
      localStorage.setItem(KEY, JSON.stringify(state));
    } catch {
      // Storage can be unavailable (private mode); keep the in-memory value.
    }
  },
};
