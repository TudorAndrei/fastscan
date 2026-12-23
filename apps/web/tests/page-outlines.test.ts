import { beforeEach, expect, it, vi } from "vitest";
import { centerSplit, fullQuad, insetQuad } from "../src/camera/mapping";
import { PageOutlines } from "../src/editor/outlines.svelte";
import type { Quadrilateral } from "../src/lib/types";

const detectBook = vi.hoisted(() =>
  vi.fn<(photoId: string) => Promise<[Quadrilateral, Quadrilateral] | null>>(),
);
vi.mock("../src/scanner/client", () => ({ scanner: () => ({ detectBook }) }));

const size = { width: 400, height: 200 };
const start = insetQuad(size);

function opened(): PageOutlines {
  const outlines = new PageOutlines();
  outlines.open("photo", size, start, "first notice");
  return outlines;
}

beforeEach(() => {
  detectBook.mockReset();
});

it("keeps the edits of each book page and lists the left page first", async () => {
  detectBook.mockResolvedValue(null);
  const [left, right] = centerSplit(size);
  const outlines = opened();
  await outlines.split();
  expect(outlines.pages).toEqual([
    { side: "left", corners: left },
    { side: "right", corners: right },
  ]);

  outlines.select("right");
  const edited = { ...right, topRight: { x: 390, y: 10 } };
  outlines.corners = edited;
  expect(outlines.other).toEqual(left);
  expect(outlines.pages).toEqual([
    { side: "left", corners: left },
    { side: "right", corners: edited },
  ]);

  outlines.select("left");
  outlines.select("right");
  expect(outlines.corners).toEqual(edited);
  outlines.resetCorners();
  expect(outlines.corners).toEqual(right);
});

it("restores the single outline and its notice when the pages are joined", async () => {
  detectBook.mockResolvedValue(centerSplit(size));
  const outlines = opened();
  outlines.selectFullImage();
  await outlines.split();
  expect(outlines.notice).toBe("Check both page outlines.");
  outlines.join();
  expect(outlines.pages).toEqual([{ side: "single", corners: fullQuad(size) }]);
  expect(outlines.notice).toBe("first notice");
  outlines.resetCorners();
  expect(outlines.corners).toEqual(start);
});

it("is invalid when the outline of the hidden book page crosses", async () => {
  detectBook.mockResolvedValue(null);
  const outlines = opened();
  await outlines.split();
  const { topLeft, topRight } = outlines.corners;
  outlines.corners = { ...outlines.corners, topLeft: topRight, topRight: topLeft };
  outlines.select("right");
  expect(outlines.valid).toBe(false);
});

it("ignores a split of a photo that was replaced", async () => {
  let finish: (value: null) => void = () => {};
  detectBook.mockReturnValue(new Promise((resolve) => (finish = resolve)));
  const outlines = opened();
  const split = outlines.split();
  outlines.clear();
  outlines.open("next photo", size, start, null);
  finish(null);
  await split;
  expect(outlines.side).toBe("single");
  expect(outlines.corners).toEqual(start);
  expect(outlines.splitting).toBe(false);
});
