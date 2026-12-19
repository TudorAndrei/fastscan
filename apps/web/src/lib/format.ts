import type { EngineBuild } from "./contracts";
import type { StorageHealth } from "./types";

/** Title for a new document, e.g. "Scan 2026-12-17 14:03". */
export function defaultTitle(date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `Scan ${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Human-readable byte size, e.g. "1.4 MB". */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

/** Safe file name from a document title. */
export function fileName(title: string, extension: string): string {
  const base =
    title
      .replace(/[^\p{L}\p{N}._ -]+/gu, "")
      .trim()
      .replace(/\s+/g, "-") || "scan";
  return `${base}.${extension}`;
}

/** File name of one page of a document, e.g. "Receipt-03.png" for the third page. */
export function pageFileName(title: string, index: number, extension: string): string {
  return fileName(`${title} ${String(index + 1).padStart(2, "0")}`, extension);
}

/** Settings label of the scanner build, e.g. "Threads (4)" or "SIMD". */
export function engineBuildLabel(build: EngineBuild, threads: number): string {
  if (build === "threads") return `Threads (${threads})`;
  return build === "simd" ? "SIMD" : "Baseline";
}

/** What the user must know about evicted storage, or null when the storage is complete. */
export function healthMessage(health: StorageHealth): string | null {
  switch (health.state) {
    case "ok":
      return null;
    case "filesMissing": {
      const count = health.documents.length;
      const which = count === 1 ? "1 document" : `${count} documents`;
      return `The browser deleted files of ${which}. To get them back, restore a backup in Settings.`;
    }
    case "metadataMissing":
      return "The browser deleted the list of your documents. To get them back, restore a backup in Settings.";
  }
}
