// Picks the scanner WASM build that the browser can run (spec 11.2).

import type { EngineBuild } from "../lib/contracts";

// The smallest module that uses a SIMD128 instruction:
// (func (result v128) i32.const 0 i8x16.splat)
const MAGIC_AND_VERSION = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
/** One type: () -> v128. */
const TYPE_SECTION = [0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7b];
/** One function of type 0. */
const FUNCTION_SECTION = [0x03, 0x02, 0x01, 0x00];
/** One body, no locals: i32.const 0, i8x16.splat, end. */
const CODE_SECTION = [0x0a, 0x08, 0x01, 0x06, 0x00, 0x41, 0x00, 0xfd, 0x0f, 0x0b];

export const SIMD_PROBE = new Uint8Array([
  ...MAGIC_AND_VERSION,
  ...TYPE_SECTION,
  ...FUNCTION_SECTION,
  ...CODE_SECTION,
]);

/** Returns the build for a browser whose validator is `validate`. */
export function selectEngineBuild(
  validate: (bytes: Uint8Array<ArrayBuffer>) => boolean = (bytes) => WebAssembly.validate(bytes),
): EngineBuild {
  try {
    return validate(SIMD_PROBE) ? "simd" : "baseline";
  } catch {
    return "baseline";
  }
}
