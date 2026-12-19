import { describe, expect, it } from "vitest";
import { MAX_SHARED_BYTES, MAX_SHARED_FILES, acceptedSharedFiles } from "../src/lib/share-cache";

function photo(name: string, type = "image/jpeg", bytes = 4): File {
  return new File([new Uint8Array(bytes)], name, { type });
}

describe("shared photos", () => {
  it("keeps photos of the formats that the engine decodes", () => {
    const files = [photo("a.jpg"), photo("b.png", "image/png"), photo("c.webp", "image/webp")];
    expect(acceptedSharedFiles(files)).toEqual(files);
  });

  it("drops text, other types, empty files and files over the size limit", () => {
    const big = new File([new Uint8Array(MAX_SHARED_BYTES + 1)], "big.jpg", { type: "image/jpeg" });
    const accepted = acceptedSharedFiles([
      "not a file",
      photo("page.html", "text/html"),
      photo("anim.gif", "image/gif"),
      photo("empty.jpg", "image/jpeg", 0),
      big,
      photo("ok.jpg"),
    ]);
    expect(accepted.map((file) => file.name)).toEqual(["ok.jpg"]);
  });

  it("imports at most the file limit of one share", () => {
    const files = Array.from({ length: MAX_SHARED_FILES + 5 }, (_, i) => photo(`${i}.jpg`));
    expect(acceptedSharedFiles(files)).toHaveLength(MAX_SHARED_FILES);
  });
});
