// Folder names and tags come from text inputs and from backups. They are parsed here, once.

export const MAX_TAGS = 20;
export const MAX_TAG_LENGTH = 40;
export const MAX_FOLDER_NAME_LENGTH = 80;

function clean(value: string, maxLength: number): string {
  return value.replace(/\s+/g, " ").trim().slice(0, maxLength).trim();
}

/** Same name for comparisons: case and accents do not matter. */
export function nameKey(value: string): string {
  return value.normalize("NFKC").toLocaleLowerCase();
}

/**
 * Trims tags, removes empty ones and duplicates (ignoring case), and keeps at
 * most MAX_TAGS. The first spelling of a tag wins.
 */
export function normalizeTags(tags: readonly unknown[]): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const tag of tags) {
    if (typeof tag !== "string") continue;
    const cleaned = clean(tag, MAX_TAG_LENGTH);
    const key = nameKey(cleaned);
    if (cleaned === "" || seen.has(key)) continue;
    seen.add(key);
    result.push(cleaned);
    if (result.length === MAX_TAGS) break;
  }
  return result;
}

/** Splits text such as "tax, 2026 , work" into tags. */
export function parseTagInput(text: string): string[] {
  return normalizeTags(text.split(","));
}

/** A trimmed folder name. Throws when nothing is left. */
export function parseFolderName(name: string): string {
  const cleaned = clean(name, MAX_FOLDER_NAME_LENGTH);
  if (cleaned === "") throw new Error("folder name must not be empty");
  return cleaned;
}
