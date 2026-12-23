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

/**
 * Most worker threads in the pool. The page rows are short jobs, so more threads give little
 * gain, and every thread is one more Web Worker in memory on a phone (spec 12).
 */
export const MAX_THREADS = 4;

/** The browser properties that select the build. */
export interface EngineEnvironment {
  validate: (bytes: Uint8Array<ArrayBuffer>) => boolean;
  /** `crossOriginIsolated`: shared WebAssembly memory needs it. */
  crossOriginIsolated: boolean;
  /** `navigator.hardwareConcurrency`. */
  hardwareConcurrency: number;
}

export interface EngineChoice {
  build: EngineBuild;
  /** Size of the worker thread pool; 0 for a single-threaded build. */
  threads: number;
}

/**
 * Pool size for `hardwareConcurrency` logical cores: one core stays free for the page and
 * the calling worker, at most MAX_THREADS. Fewer than 2 threads gives no gain, so it is 0.
 */
export function threadCount(hardwareConcurrency: number): number {
  const cores = Number.isFinite(hardwareConcurrency) ? Math.floor(hardwareConcurrency) : 0;
  const threads = Math.min(cores - 1, MAX_THREADS);
  return threads >= 2 ? threads : 0;
}

function browserEnvironment(): EngineEnvironment {
  return {
    validate: (bytes) => WebAssembly.validate(bytes),
    crossOriginIsolated: globalThis.crossOriginIsolated === true,
    hardwareConcurrency: globalThis.navigator?.hardwareConcurrency ?? 1,
  };
}

/** Returns the fastest build that the browser can run; throws when it has no SIMD128. */
export function selectEngineBuild(overrides: Partial<EngineEnvironment> = {}): EngineChoice {
  const env = { ...browserEnvironment(), ...overrides };
  let simd: boolean;
  try {
    simd = env.validate(SIMD_PROBE);
  } catch {
    simd = false;
  }
  // Every build uses SIMD128.
  if (!simd) throw new Error("this browser does not support WebAssembly SIMD; update the browser");
  const threads = threadCount(env.hardwareConcurrency);
  if (env.crossOriginIsolated && typeof SharedArrayBuffer === "function" && threads > 0) {
    return { build: "threads", threads };
  }
  return { build: "simd", threads: 0 };
}
