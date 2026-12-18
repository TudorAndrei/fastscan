import { describe, expect, it } from "vitest";
import {
  MAX_THREADS,
  SIMD_PROBE,
  selectEngineBuild,
  threadCount,
} from "../src/workers/capabilities";

/** A cross-origin isolated browser with SIMD128 and 8 logical cores. */
const isolated = { crossOriginIsolated: true, hardwareConcurrency: 8 };

describe("selectEngineBuild", () => {
  it("picks the SIMD build when the validator accepts SIMD128", () => {
    // Node runs V8, which supports SIMD128 like current browsers.
    expect(WebAssembly.validate(SIMD_PROBE)).toBe(true);
    expect(selectEngineBuild({ crossOriginIsolated: false })).toEqual({
      build: "simd",
      threads: 0,
    });
  });

  it("picks the threaded build when the page is cross-origin isolated", () => {
    expect(selectEngineBuild(isolated)).toEqual({ build: "threads", threads: MAX_THREADS });
  });

  it("picks the SIMD build when the page is not cross-origin isolated", () => {
    // For example, the first visit before the service worker controls the page.
    expect(selectEngineBuild({ ...isolated, crossOriginIsolated: false }).build).toBe("simd");
  });

  it("picks the SIMD build when the device has too few cores for a pool", () => {
    expect(selectEngineBuild({ ...isolated, hardwareConcurrency: 2 }).build).toBe("simd");
  });

  it("picks the baseline build when the validator rejects SIMD128", () => {
    // The threaded build uses SIMD128 too, so isolation alone is not enough.
    expect(selectEngineBuild({ ...isolated, validate: () => false })).toEqual({
      build: "baseline",
      threads: 0,
    });
  });

  it("picks the baseline build when validation throws", () => {
    const validate = () => {
      throw new Error("no WebAssembly");
    };
    expect(selectEngineBuild({ ...isolated, validate }).build).toBe("baseline");
  });

  it("probes with a SIMD instruction, not only a valid module", () => {
    // The same module with `drop` in place of i8x16.splat has no v128 result: invalid.
    const withoutSimd = SIMD_PROBE.slice();
    withoutSimd.set([0x1a, 0x01], SIMD_PROBE.length - 3);
    expect(WebAssembly.validate(withoutSimd)).toBe(false);
  });
});

describe("threadCount", () => {
  it("keeps one core free and caps the pool", () => {
    expect(threadCount(3)).toBe(2);
    expect(threadCount(4)).toBe(3);
    expect(threadCount(16)).toBe(MAX_THREADS);
  });

  it("gives no pool for one or two cores or an unknown count", () => {
    expect(threadCount(1)).toBe(0);
    expect(threadCount(2)).toBe(0);
    expect(threadCount(Number.NaN)).toBe(0);
  });
});
