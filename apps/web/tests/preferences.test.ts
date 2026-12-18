import { describe, expect, it } from "vitest";
import {
  DEFAULT_SETTINGS,
  parseEnhanceMode,
  parsePdfPageSize,
  parseSettings,
} from "../src/lib/preferences";

describe("parseSettings", () => {
  it("keeps valid stored values", () => {
    const stored = {
      defaultMode: "grayscale",
      autoCapture: false,
      pdfPageSize: { type: "custom", widthPt: 300, heightPt: 400 },
      pdfMarginPt: 18,
      jpegQuality: 70,
      pdfArchival: true,
      ocrEnabled: true,
      ocrLanguage: "romanian",
    };
    expect(parseSettings(stored)).toEqual(stored);
  });

  it("replaces each invalid field with its default", () => {
    const parsed = parseSettings({
      defaultMode: "sepia",
      autoCapture: "yes",
      pdfPageSize: { type: "tabloid" },
      pdfMarginPt: -5,
      jpegQuality: 101,
      pdfArchival: "yes",
      ocrEnabled: "on",
      ocrLanguage: "klingon",
    });
    expect(parsed).toEqual(DEFAULT_SETTINGS);
  });

  it("gives the defaults for a missing or non-object entry", () => {
    expect(parseSettings(undefined)).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings(["a4"])).toEqual(DEFAULT_SETTINGS);
  });
});

describe("form values", () => {
  it("accept only known enhancement modes", () => {
    expect(parseEnhanceMode("blackAndWhite")).toBe("blackAndWhite");
    expect(parseEnhanceMode("bw")).toBeUndefined();
  });

  it("accept a custom page size only with positive dimensions", () => {
    expect(parsePdfPageSize({ type: "custom", widthPt: 0, heightPt: 400 })).toBeUndefined();
    expect(parsePdfPageSize({ type: "usLetter" })).toEqual({ type: "usLetter" });
  });
});
