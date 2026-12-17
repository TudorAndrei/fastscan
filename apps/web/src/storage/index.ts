// STUB: replaced by the storage implementation.
import type { DocumentStore } from "../lib/contracts";

export const documentStore: DocumentStore = new Proxy({} as DocumentStore, {
  get() {
    throw new Error("document store not implemented");
  },
});
