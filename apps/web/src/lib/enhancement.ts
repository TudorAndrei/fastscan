import type { ClaheParams, EnhanceMode, EnhancementOptions } from "./types";

/** Default unsharp-mask strength; matches `EnhancementOptions::DEFAULT_SHARPEN` in Rust. */
export const DEFAULT_SHARPEN = 0.5;

/** Default options for `mode`; matches `EnhancementOptions::new` in scanner-enhance. */
export function defaultEnhancement(mode: EnhanceMode): EnhancementOptions {
  return {
    mode,
    brightness: 0,
    contrast: 0,
    sharpen: mode === "auto" || mode === "grayscale" ? DEFAULT_SHARPEN : 0,
  };
}

/** The tunable numeric options of `EnhancementOptions`. */
export type Adjustment = "brightness" | "contrast" | "sharpen";

export interface AdjustmentRange {
  key: Adjustment;
  label: string;
  /** Engine range, matching the doc comments in scanner-enhance `options.rs`. */
  min: number;
  max: number;
  /** Slider step, in percent of the engine unit. */
  stepPercent: number;
}

/** Slider definitions, in display order. The sliders show percent of the engine value. */
export const ADJUSTMENTS: readonly AdjustmentRange[] = [
  { key: "brightness", label: "Brightness", min: -1, max: 1, stepPercent: 5 },
  { key: "contrast", label: "Contrast", min: -1, max: 1, stepPercent: 5 },
  { key: "sharpen", label: "Sharpening", min: 0, max: 2, stepPercent: 5 },
];

function rangeOf(key: Adjustment): AdjustmentRange {
  const range = ADJUSTMENTS.find((a) => a.key === key);
  if (!range) throw new Error(`unknown adjustment: ${key}`);
  return range;
}

/** Clamps `value` to the engine range of `key`. A value that is not a finite number becomes 0. */
export function clampAdjustment(key: Adjustment, value: number): number {
  const { min, max } = rangeOf(key);
  if (!Number.isFinite(value)) return Math.min(Math.max(0, min), max);
  return Math.min(Math.max(value, min), max);
}

/** Engine value to slider percent, e.g. 0.4 -> 40. */
export function toPercent(value: number): number {
  return Math.round(value * 100);
}

/** Slider percent to a clamped engine value, e.g. 40 -> 0.4. */
export function fromPercent(key: Adjustment, percent: number): number {
  return clampAdjustment(key, percent / 100);
}

/** Text for screen readers and the value label, e.g. "+40%", "0%", "-15%", "120%". */
export function formatAdjustment(key: Adjustment, value: number): string {
  const percent = toPercent(clampAdjustment(key, value));
  const signed = rangeOf(key).min < 0 && percent > 0;
  return `${signed ? "+" : ""}${percent}%`;
}

/** Default CLAHE parameters; match `ClaheParams::default` in scanner-enhance. */
export const DEFAULT_CLAHE: Readonly<ClaheParams> = { tileGrid: 8, clipLimit: 2 };

/** Clamps CLAHE parameters into the engine ranges; absent or malformed values turn CLAHE off. */
export function clampClahe(clahe: ClaheParams | null | undefined): ClaheParams | undefined {
  if (!clahe || !Number.isFinite(clahe.tileGrid) || !Number.isFinite(clahe.clipLimit))
    return undefined;
  return {
    tileGrid: Math.min(Math.max(Math.round(clahe.tileGrid), 1), 64),
    clipLimit: Math.max(clahe.clipLimit, 1),
  };
}

/** Returns `options` with each adjustment clamped into its engine range. */
export function clampEnhancement(options: EnhancementOptions): EnhancementOptions {
  const clampedOptions: EnhancementOptions = {
    mode: options.mode,
    brightness: clampAdjustment("brightness", options.brightness),
    contrast: clampAdjustment("contrast", options.contrast),
    sharpen: clampAdjustment("sharpen", options.sharpen),
  };
  const clahe = clampClahe(options.clahe);
  // Leave the field out when CLAHE is off, so stored records keep their shape.
  if (clahe) clampedOptions.clahe = clahe;
  return clampedOptions;
}

/** True when the adjustments differ from the defaults of their mode. */
export function isAdjusted(options: EnhancementOptions): boolean {
  const base = defaultEnhancement(options.mode);
  if (clampClahe(options.clahe)) return true;
  return ADJUSTMENTS.some(({ key }) => toPercent(options[key]) !== toPercent(base[key]));
}
