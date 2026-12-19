import { describe, expect, it } from "vitest";
import {
  MAX_SHARE_AGE_MS,
  MAX_SHARE_TOTAL_BYTES,
  MAX_SHARED_BYTES,
  MAX_SHARED_FILES,
  acceptedSharedFiles,
  isShareExpired,
  isShareReferrerAllowed,
} from "../src/lib/share-cache";

function photo(name: string, type = "image/jpeg", bytes = 4): File {
  return new File([new Uint8Array(bytes)], name, { type });
}

/** A photo that reports `size` bytes without allocating them. */
function sizedPhoto(name: string, size: number): File {
  const file = photo(name);
  Object.defineProperty(file, "size", { value: size });
  return file;
}

describe("shared photos", () => {
  it("keeps photos of the formats that the engine decodes", () => {
    const files = [photo("a.jpg"), photo("b.png", "image/png"), photo("c.webp", "image/webp")];
    expect(acceptedSharedFiles(files)).toEqual(files);
  });

  it("drops text, other types, empty files and files over the size limit", () => {
    const accepted = acceptedSharedFiles([
      "not a file",
      photo("page.html", "text/html"),
      photo("anim.gif", "image/gif"),
      photo("empty.jpg", "image/jpeg", 0),
      sizedPhoto("big.jpg", MAX_SHARED_BYTES + 1),
      photo("ok.jpg"),
    ]);
    expect(accepted.map((file) => file.name)).toEqual(["ok.jpg"]);
  });

  it("imports at most the file limit of one share", () => {
    const files = Array.from({ length: MAX_SHARED_FILES + 5 }, (_, i) => photo(`${i}.jpg`));
    expect(acceptedSharedFiles(files)).toHaveLength(MAX_SHARED_FILES);
  });

  it("keeps the photos of one share within the total size limit", () => {
    const files = Array.from({ length: 9 }, (_, i) => sizedPhoto(`${i}.jpg`, MAX_SHARED_BYTES));
    const accepted = acceptedSharedFiles([...files, photo("small.jpg")]);
    expect(accepted).toHaveLength(MAX_SHARE_TOTAL_BYTES / MAX_SHARED_BYTES);
    expect(accepted.reduce((sum, file) => sum + file.size, 0)).toBe(MAX_SHARE_TOTAL_BYTES);
  });
});

describe("share referrer", () => {
  const app = "https://app.example";

  it("accepts a share with no referrer, as the OS sends it", () => {
    expect(isShareReferrerAllowed("", app)).toBe(true);
  });

  it("accepts a share from a page of the app", () => {
    expect(isShareReferrerAllowed("https://app.example/fastscan/?x=1", app)).toBe(true);
  });

  it("rejects a share from another origin or an invalid referrer", () => {
    expect(isShareReferrerAllowed("https://other.example/", app)).toBe(false);
    expect(isShareReferrerAllowed("http://app.example/", app)).toBe(false);
    expect(isShareReferrerAllowed("https://app.example:8443/", app)).toBe(false);
    expect(isShareReferrerAllowed("about:client", app)).toBe(false);
    expect(isShareReferrerAllowed("not a url", app)).toBe(false);
  });
});

describe("share age", () => {
  const now = Date.UTC(2026, 11, 19, 12);

  it("keeps a share up to the age limit", () => {
    expect(isShareExpired(now, now)).toBe(false);
    expect(isShareExpired(now - MAX_SHARE_AGE_MS, now)).toBe(false);
  });

  it("deletes a share older than the age limit, or with no valid time", () => {
    expect(isShareExpired(now - MAX_SHARE_AGE_MS - 1, now)).toBe(true);
    expect(isShareExpired(Number.NaN, now)).toBe(true);
  });
});
