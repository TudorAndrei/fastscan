import { describe, expect, it } from "vitest";
import { SIMD_PROBE, selectEngineBuild } from "../src/workers/capabilities";

describe("selectEngineBuild", () => {
  it("picks the SIMD build when the validator accepts SIMD128", () => {
    // Node runs V8, which supports SIMD128 like current browsers.
    expect(WebAssembly.validate(SIMD_PROBE)).toBe(true);
    expect(selectEngineBuild()).toBe("simd");
  });

  it("picks the baseline build when the validator rejects SIMD128", () => {
    expect(selectEngineBuild(() => false)).toBe("baseline");
  });

  it("picks the baseline build when validation throws", () => {
    expect(
      selectEngineBuild(() => {
        throw new Error("no WebAssembly");
      }),
    ).toBe("baseline");
  });

  it("probes with a SIMD instruction, not only a valid module", () => {
    // The same module with `drop` in place of i8x16.splat has no v128 result: invalid.
    const withoutSimd = SIMD_PROBE.slice();
    withoutSimd.set([0x1a, 0x01], SIMD_PROBE.length - 3);
    expect(WebAssembly.validate(withoutSimd)).toBe(false);
  });
});
