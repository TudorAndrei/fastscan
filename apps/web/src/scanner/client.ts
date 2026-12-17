// STUB: replaced by the worker implementation.
import type { Remote } from "comlink";
import type { ScannerApi } from "../lib/contracts";

export function scanner(): Remote<ScannerApi> {
  throw new Error("scanner client not implemented");
}
