// Storage for the OCR and UVDoc model files: OPFS `models/`, or the IndexedDB fallback.

import { LazyBlobStore, detectBlobStore, type BlobStore } from "../storage/blobs";
import { openFastscanDb } from "../storage/db";

/** Model files, shared by Settings, the editor and both inference workers. */
export const modelStore: BlobStore = new LazyBlobStore(() => detectBlobStore(openFastscanDb()));
