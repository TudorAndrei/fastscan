// Memory limits of the scanner worker (spec section 12.2): how many photos stay loaded, and what
// happens after a WebAssembly trap. A stand-in module gives photos of any size without decoding.

import { describe, expect, it, vi } from "vitest";
import { ENGINE_TRAP_ERROR } from "../src/lib/contracts";
import { ENGINE_TRAP_MESSAGE, withTrapRecovery } from "../src/scanner/client";
import { MAX_LOADED_PHOTOS, ScannerCore, type WasmModule } from "../src/workers/engine";

/** A photo's size is in its first two bytes, in megapixels by thousands of pixels: [mp, 0]. */
function fakeModule(onDecode?: () => void): { module: WasmModule; freed: string[] } {
  const freed: string[] = [];
  class Scanner {
    static engineVersion = "fake";
    decode(bytes: Uint8Array) {
      onDecode?.();
      const side = Math.round(Math.sqrt((bytes[0] ?? 1) * 1_000_000));
      const name = String(bytes[1] ?? 0);
      return { width: side, height: side, free: () => freed.push(name) };
    }
    detectPhoto() {
      return [];
    }
  }
  return { module: { Scanner } as unknown as WasmModule, freed };
}

/** A photo of `megapixels` MP, named `name` in the freed list. */
function photo(megapixels: number, name: number): Uint8Array {
  return new Uint8Array([megapixels, name]);
}

describe("loaded photos", () => {
  it("keeps up to four small photos", () => {
    const { module, freed } = fakeModule();
    const core = new ScannerCore(module);
    for (let i = 0; i < MAX_LOADED_PHOTOS + 1; i++) core.loadPhoto(photo(12, i));
    expect(core.loadedPhotoCount).toBe(MAX_LOADED_PHOTOS);
    expect(freed).toEqual(["0"]);
  });

  it("keeps a 64 MP photo alone, so that its processing fits the threaded build's memory", () => {
    const { module, freed } = fakeModule();
    const core = new ScannerCore(module);
    core.loadPhoto(photo(12, 1));
    core.loadPhoto(photo(12, 2));
    core.loadPhoto(photo(64, 3));
    expect(core.loadedPhotoCount).toBe(1);
    expect(freed).toEqual(["1", "2"]);
    // The newest photo stays, even when it alone is at the limit.
    core.loadPhoto(photo(64, 4));
    expect(core.loadedPhotoCount).toBe(1);
    expect(freed).toEqual(["1", "2", "3"]);
  });
});

describe("WebAssembly traps", () => {
  it("names a trap so that the client can restart the worker", () => {
    const { module } = fakeModule(() => {
      throw new WebAssembly.RuntimeError("unreachable");
    });
    const core = new ScannerCore(module);
    expect(() => core.loadPhoto(photo(64, 1))).toThrow(
      expect.objectContaining({ name: ENGINE_TRAP_ERROR }),
    );
  });

  it("restarts the worker after a trap and passes other errors through", async () => {
    const trap = Object.assign(new Error("the scanner engine stopped: unreachable"), {
      name: ENGINE_TRAP_ERROR,
    });
    const api = {
      processPage: vi.fn().mockRejectedValueOnce(trap).mockResolvedValueOnce("page"),
      loadPhoto: vi.fn().mockRejectedValue(new Error("unsupported image format")),
    };
    const restart = vi.fn();
    const remote = withTrapRecovery(api, restart);

    await expect(remote.processPage()).rejects.toThrow(ENGINE_TRAP_MESSAGE);
    expect(restart).toHaveBeenCalledTimes(1);
    await expect(remote.processPage()).resolves.toBe("page");
    await expect(remote.loadPhoto()).rejects.toThrow("unsupported image format");
    expect(restart).toHaveBeenCalledTimes(1);
  });
});
