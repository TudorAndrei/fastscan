// Storage for the OCR model files: OPFS `models/`, or the IndexedDB fallback.

import { LazyBlobStore, detectBlobStore, type BlobStore } from "../storage/blobs";
import { openFastscanDb } from "../storage/db";

/** Model files, shared by the settings screen and the OCR worker. */
export const modelStore: BlobStore = new LazyBlobStore(() => detectBlobStore(openFastscanDb()));
