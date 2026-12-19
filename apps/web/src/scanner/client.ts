// Main-thread client for the scanner Web Worker.

import * as Comlink from "comlink";
import type { Remote } from "comlink";
import { ENGINE_TRAP_ERROR, type LiveFrame, type ScannerApi } from "../lib/contracts";
import type { FrameAnalysis } from "../lib/types";

let worker: Worker | undefined;
let remote: Remote<ScannerApi> | undefined;

/** Shown when the engine stopped, for example because the photo needs more memory than the device has. */
export const ENGINE_TRAP_MESSAGE =
  "The scanner ran out of memory or stopped. It was restarted. Try a smaller photo, or close other apps and try again.";

/**
 * Wraps the methods of `api`: an EngineTrapError (the WASM instance is broken after a trap)
 * calls `onTrap` once per error and rejects with a plain message. Other errors pass through.
 */
export function withTrapRecovery<T extends object>(api: T, onTrap: () => void): T {
  return new Proxy(api, {
    get(target, property, receiver) {
      const value: unknown = Reflect.get(target, property, receiver);
      if (typeof value !== "function") return value;
      return async (...args: unknown[]) => {
        try {
          return await (value as (...a: unknown[]) => unknown).apply(target, args);
        } catch (error) {
          if (error instanceof Error && error.name === ENGINE_TRAP_ERROR) {
            onTrap();
            throw new Error(ENGINE_TRAP_MESSAGE, { cause: error });
          }
          throw error;
        }
      };
    },
  });
}

/** Returns the shared scanner worker, starting it on first use. */
export function scanner(): Remote<ScannerApi> {
  if (!remote) {
    worker = new Worker(new URL("../workers/scanner.worker.ts", import.meta.url), {
      type: "module",
      name: "scanner",
    });
    // After a trap the next call starts a new worker with a new WASM instance.
    remote = withTrapRecovery(Comlink.wrap<ScannerApi>(worker), terminateScanner);
  }
  return remote;
}

/** Analyzes a live frame and transfers its pixel buffer to the worker (`frame.rgba` becomes unusable). */
export function analyzeFrameTransfer(frame: LiveFrame): Promise<FrameAnalysis> {
  return scanner().analyzeFrame(Comlink.transfer(frame, [frame.rgba.buffer]));
}

/** Stops the worker. The next `scanner()` call starts a new one. */
export function terminateScanner(): void {
  remote?.[Comlink.releaseProxy]?.();
  worker?.terminate();
  remote = undefined;
  worker = undefined;
}
