// Reactive view of the OCR queue for components: reading `ocrStatus` in a template or
// effect re-runs it when any job changes state.

import type { OcrJobState } from "./queue";
import { ocrQueue } from "./index";

let version = $state(0);
ocrQueue.subscribe(() => {
  version += 1;
});

export function ocrStatus(pageId: string): OcrJobState | undefined {
  // Reading the counter makes the caller depend on queue changes.
  void version;
  return ocrQueue.status(pageId);
}
