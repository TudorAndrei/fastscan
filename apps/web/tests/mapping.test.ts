import { describe, expect, it } from "vitest";
import {
  analysisSize,
  centerSplit,
  clampPoint,
  containTransform,
  coverTransform,
  fromElement,
  fullQuad,
  insetQuad,
  isConvexQuad,
  polygonPoints,
  rescalePoint,
  toElement,
} from "../src/camera/mapping";
import type { Point, Quadrilateral } from "../src/lib/types";

function expectPoint(actual: Point, expected: Point): void {
  expect(actual.x).toBeCloseTo(expected.x);
  expect(actual.y).toBeCloseTo(expected.y);
}

const video = { width: 1920, height: 1080 };
const portraitScreen = { width: 390, height: 844 };

describe("coverTransform", () => {
  it("fills the element and crops the overflow evenly", () => {
    const t = coverTransform(video, portraitScreen);
    expect(t.scale).toBeCloseTo(844 / 1080);
    expect(t.offsetY).toBeCloseTo(0);
    expect(t.offsetX).toBeCloseTo((390 - 1920 * (844 / 1080)) / 2);
    expectPoint(toElement({ x: 960, y: 540 }, t), { x: 195, y: 422 });
  });

  it("round trips between source and element pixels", () => {
    const t = coverTransform(video, portraitScreen);
    const p = { x: 123.5, y: 987.25 };
    const back = fromElement(toElement(p, t), t);
    expect(back.x).toBeCloseTo(p.x);
    expect(back.y).toBeCloseTo(p.y);
  });
});

describe("containTransform", () => {
  it("letterboxes the whole source inside the element", () => {
    const t = containTransform({ width: 3000, height: 4000 }, { width: 600, height: 600 });
    expect(t.scale).toBeCloseTo(0.15);
    expect(t.offsetX).toBeCloseTo(75);
    expect(t.offsetY).toBeCloseTo(0);
    expectPoint(toElement({ x: 3000, y: 4000 }, t), { x: 525, y: 600 });
  });

  it("round trips between source and element pixels", () => {
    const t = containTransform({ width: 4032, height: 3024 }, portraitScreen);
    const p = { x: 4000, y: 10 };
    const back = fromElement(toElement(p, t), t);
    expect(back.x).toBeCloseTo(p.x);
    expect(back.y).toBeCloseTo(p.y);
  });
});

describe("rescalePoint", () => {
  it("maps analysis-frame pixels to video pixels", () => {
    expect(rescalePoint({ x: 320, y: 180 }, { width: 640, height: 360 }, video)).toEqual({
      x: 960,
      y: 540,
    });
  });
});

describe("analysisSize", () => {
  it("limits the longest side and keeps the aspect ratio", () => {
    expect(analysisSize(3840, 2160)).toEqual({ width: 640, height: 360 });
    expect(analysisSize(2160, 3840)).toEqual({ width: 360, height: 640 });
    expect(analysisSize(4000, 3000, 320)).toEqual({ width: 320, height: 240 });
  });

  it("does not upscale small frames", () => {
    expect(analysisSize(320, 240)).toEqual({ width: 320, height: 240 });
  });

  it("returns an empty size before the video has dimensions", () => {
    expect(analysisSize(0, 0)).toEqual({ width: 0, height: 0 });
  });
});

describe("clampPoint", () => {
  it("keeps points inside the image", () => {
    const size = { width: 100, height: 50 };
    expect(clampPoint({ x: -5, y: 70 }, size)).toEqual({ x: 0, y: 50 });
    expect(clampPoint({ x: 30, y: 20 }, size)).toEqual({ x: 30, y: 20 });
  });
});

describe("polygonPoints", () => {
  it("lists corners clockwise from the top-left", () => {
    expect(polygonPoints(fullQuad({ width: 10, height: 20 }))).toBe("0,0 10,0 10,20 0,20");
  });
});

describe("insetQuad", () => {
  it("insets each edge by the margin", () => {
    const q = insetQuad({ width: 200, height: 100 }, 0.05);
    expect(q.topLeft).toEqual({ x: 10, y: 5 });
    expect(q.bottomRight).toEqual({ x: 190, y: 95 });
  });
});

describe("isConvexQuad", () => {
  const rect = fullQuad({ width: 100, height: 100 });

  it("accepts rectangles and perspective quads", () => {
    expect(isConvexQuad(rect)).toBe(true);
    const trapezoid: Quadrilateral = {
      topLeft: { x: 20, y: 0 },
      topRight: { x: 80, y: 5 },
      bottomRight: { x: 100, y: 100 },
      bottomLeft: { x: 0, y: 95 },
    };
    expect(isConvexQuad(trapezoid)).toBe(true);
  });

  it("rejects crossed corners", () => {
    expect(isConvexQuad({ ...rect, topRight: rect.bottomRight, bottomRight: rect.topRight })).toBe(
      false,
    );
  });

  it("rejects a concave dent", () => {
    expect(isConvexQuad({ ...rect, topRight: { x: 30, y: 30 } })).toBe(false);
  });

  it("rejects collapsed corners", () => {
    expect(isConvexQuad({ ...rect, topRight: rect.topLeft })).toBe(false);
  });
});

it("splits an odd width with no gap and gives each page independent corners", () => {
  const [left, right] = centerSplit({ width: 901, height: 600 });
  expect(left.topRight).toEqual({ x: 450.5, y: 0 });
  expect(left.bottomRight).toEqual(right.bottomLeft);
  expect(right.bottomRight).toEqual({ x: 901, y: 600 });
  left.topRight.x = 410;
  expect(right.topLeft.x).toBe(450.5);
  expect(isConvexQuad(left) && isConvexQuad(right)).toBe(true);
});
