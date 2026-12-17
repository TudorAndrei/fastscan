// Main-thread client for the scanner Web Worker.

import * as Comlink from "comlink";
import type { Remote } from "comlink";
import type { LiveFrame, ScannerApi } from "../lib/contracts";
import type { FrameAnalysis } from "../lib/types";

let worker: Worker | undefined;
let remote: Remote<ScannerApi> | undefined;

/** Returns the shared scanner worker, starting it on first use. */
export function scanner(): Remote<ScannerApi> {
  if (!remote) {
    worker = new Worker(new URL("../workers/scanner.worker.ts", import.meta.url), {
      type: "module",
      name: "scanner",
    });
    remote = Comlink.wrap<ScannerApi>(worker);
  }
  return remote;
}

/** Analyzes a live frame and transfers its pixel buffer to the worker (`frame.rgba` becomes unusable). */
export function analyzeFrameTransfer(frame: LiveFrame): Promise<FrameAnalysis> {
  return scanner().analyzeFrame(Comlink.transfer(frame, [frame.rgba.buffer]));
}

/** Stops the worker. The next `scanner()` call starts a new one. */
export function terminateScanner(): void {
  remote?.[Comlink.releaseProxy]();
  worker?.terminate();
  remote = undefined;
  worker = undefined;
}
