import { describe, expect, it } from "vitest";
import {
  clampAdjustment,
  clampClahe,
  clampEnhancement,
  defaultEnhancement,
  formatAdjustment,
  fromPercent,
  isAdjusted,
  toPercent,
} from "../src/lib/enhancement";

describe("enhancement adjustments", () => {
  it("clamps each adjustment to the engine range", () => {
    expect(clampAdjustment("brightness", 1.5)).toBe(1);
    expect(clampAdjustment("contrast", -3)).toBe(-1);
    expect(clampAdjustment("sharpen", -0.5)).toBe(0);
    expect(clampAdjustment("sharpen", 2.5)).toBe(2);
    expect(clampAdjustment("brightness", Number.NaN)).toBe(0);
    expect(clampAdjustment("sharpen", Number.POSITIVE_INFINITY)).toBe(0);
  });

  it("converts between slider percent and engine values", () => {
    expect(toPercent(0.4)).toBe(40);
    expect(toPercent(0.35000000000000003)).toBe(35);
    expect(fromPercent("brightness", -15)).toBeCloseTo(-0.15);
    expect(fromPercent("sharpen", 250)).toBe(2);
  });

  it("formats values with a sign only for ranges around zero", () => {
    expect(formatAdjustment("brightness", 0.4)).toBe("+40%");
    expect(formatAdjustment("contrast", -0.15)).toBe("-15%");
    expect(formatAdjustment("brightness", 0)).toBe("0%");
    expect(formatAdjustment("sharpen", 1.2)).toBe("120%");
  });

  it("clamps stored options and keeps the mode", () => {
    expect(
      clampEnhancement({ mode: "blackAndWhite", brightness: 2, contrast: -2, sharpen: 9 }),
    ).toEqual({
      mode: "blackAndWhite",
      brightness: 1,
      contrast: -1,
      sharpen: 2,
    });
  });

  it("reports adjustments that differ from the mode defaults", () => {
    expect(isAdjusted(defaultEnhancement("auto"))).toBe(false);
    expect(isAdjusted(defaultEnhancement("original"))).toBe(false);
    expect(isAdjusted({ ...defaultEnhancement("auto"), sharpen: 0 })).toBe(true);
    expect(isAdjusted({ ...defaultEnhancement("grayscale"), brightness: 0.05 })).toBe(true);
  });

  it("keeps CLAHE through clamping and leaves the field out when it is off", () => {
    const base = defaultEnhancement("auto");
    expect(clampEnhancement({ ...base, clahe: { tileGrid: 8, clipLimit: 2 } }).clahe).toEqual({
      tileGrid: 8,
      clipLimit: 2,
    });
    expect("clahe" in clampEnhancement({ ...base, clahe: null })).toBe(false);
    expect(clampClahe({ tileGrid: 100.4, clipLimit: 0.5 })).toEqual({ tileGrid: 64, clipLimit: 1 });
    expect(clampClahe({ tileGrid: Number.NaN, clipLimit: 2 })).toBeUndefined();
  });

  it("counts local contrast as an adjustment", () => {
    expect(
      isAdjusted({ ...defaultEnhancement("auto"), clahe: { tileGrid: 8, clipLimit: 2 } }),
    ).toBe(true);
  });
});
