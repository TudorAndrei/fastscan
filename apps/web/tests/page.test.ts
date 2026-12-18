import { describe, expect, it } from "vitest";
import { pageFileName } from "../src/lib/format";
import { renderOptions, storedAspect } from "../src/lib/page";
import type { PageRecord } from "../src/lib/types";

const page: PageRecord = {
  id: "p",
  documentId: "d",
  position: 0,
  originalImagePath: "o",
  processedImagePath: "p",
  thumbnailPath: "t",
  width: 1240,
  height: 1754,
  corners: {
    topLeft: { x: 1, y: 2 },
    topRight: { x: 30, y: 2 },
    bottomRight: { x: 30, y: 40 },
    bottomLeft: { x: 1, y: 40 },
  },
  rotation: "clockwise90",
  enhancement: { mode: "auto", brightness: 0.3, contrast: 4, sharpen: 1 },
  engineVersion: "test",
};

describe("page reprocessing", () => {
  it("uses the stored page size", () => {
    expect(storedAspect({ ...page, aspect: { type: "a4" } })).toEqual({ type: "a4" });
  });

  it("uses the page's own ratio when no page size was stored", () => {
    expect(storedAspect(page)).toEqual({ type: "custom", width: 1240, height: 1754 });
  });

  it("reproduces the stored parameters with clamped adjustments", () => {
    expect(renderOptions({ ...page, aspect: { type: "usLetter" } })).toEqual({
      corners: page.corners,
      aspect: { type: "usLetter" },
      rotation: "clockwise90",
      enhancement: { mode: "auto", brightness: 0.3, contrast: 1, sharpen: 1 },
    });
  });

  it("reproduces the curved page setting", () => {
    expect(renderOptions({ ...page, dewarp: "on" }).dewarp).toBe("on");
    expect(renderOptions(page).dewarp).toBeUndefined();
  });

  it("names exported pages by title and page number", () => {
    expect(pageFileName("Receipt May", 2, "png")).toBe("Receipt-May-03.png");
  });
});
