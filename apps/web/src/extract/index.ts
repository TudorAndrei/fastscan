// App-wide document analysis, wired to the store and the scanner worker.

import { documentStore } from "../storage";
import { scanner } from "../scanner/client";
import { createDocumentAnalyzer } from "./analyzer";

export const documentAnalyzer = createDocumentAnalyzer({
  store: documentStore,
  classify: (ocr, firstPage) => scanner().classifyDocument(ocr, firstPage),
  extractReceipt: (ocr) => scanner().extractReceipt(ocr),
  onError: (documentId, error) => {
    console.warn(`Document analysis failed for ${documentId}:`, error);
  },
});
