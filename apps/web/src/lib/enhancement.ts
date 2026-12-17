import type { EnhanceMode, EnhancementOptions } from "./types";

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
