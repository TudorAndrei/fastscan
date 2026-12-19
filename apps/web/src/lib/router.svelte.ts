// In-memory navigation. Routes that carry binary data (a captured photo)
// cannot live in the URL, so the app keeps one route value in a rune.

export type Route =
  | { name: "library" }
  /** `pageId` opens that page in the viewer with its recognized text. */
  | { name: "document"; documentId: string; pageId?: string }
  /** Live camera. Pages are added to `documentId`, or to a new document. */
  | { name: "camera"; documentId: string | null; resumeCapture?: boolean }
  /** Corner and filter editor for one photo before it is saved. */
  | {
      name: "crop";
      documentId: string | null;
      photo: Blob;
      returnTo: "camera" | "document";
      captureMode?: "full" | "outline" | "manual";
    }
  /** Re-edit an existing page from its stored original. */
  | { name: "editPage"; documentId: string; pageId: string }
  | { name: "settings" };

let current = $state<Route>({ name: "library" });

export const router = {
  get route(): Route {
    return current;
  },
  navigate(next: Route): void {
    current = next;
  },
};
