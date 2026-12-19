// Pure geometry helpers for the camera overlay and the corner editor.
// Three coordinate spaces meet here: analysis-frame pixels (downscaled frame
// sent to the worker), source pixels (video or photo), and element pixels
// (CSS pixels inside the element that shows the source).

import type { Point, Quadrilateral } from "../lib/types";

export interface Size {
  width: number;
  height: number;
}

/** Uniform scale plus centering offsets from source pixels to element pixels. */
export interface FitTransform {
  scale: number;
  offsetX: number;
  offsetY: number;
}

export const CORNER_KEYS = ["topLeft", "topRight", "bottomRight", "bottomLeft"] as const;
export type CornerKey = (typeof CORNER_KEYS)[number];

function fit(source: Size, element: Size, pick: (a: number, b: number) => number): FitTransform {
  if (source.width <= 0 || source.height <= 0) return { scale: 1, offsetX: 0, offsetY: 0 };
  const scale = pick(element.width / source.width, element.height / source.height);
  return {
    scale,
    offsetX: (element.width - source.width * scale) / 2,
    offsetY: (element.height - source.height * scale) / 2,
  };
}

/** Transform of `object-fit: cover` (the source fills the element and is cropped). */
export function coverTransform(source: Size, element: Size): FitTransform {
  return fit(source, element, Math.max);
}

/** Transform of `object-fit: contain` (the whole source is visible, letterboxed). */
export function containTransform(source: Size, element: Size): FitTransform {
  return fit(source, element, Math.min);
}

/** Source pixels to element pixels. */
export function toElement(p: Point, t: FitTransform): Point {
  return { x: p.x * t.scale + t.offsetX, y: p.y * t.scale + t.offsetY };
}

/** Element pixels to source pixels. */
export function fromElement(p: Point, t: FitTransform): Point {
  return { x: (p.x - t.offsetX) / t.scale, y: (p.y - t.offsetY) / t.scale };
}

/** Rescales a point between two pixel grids of the same image, e.g. analysis frame to video. */
export function rescalePoint(p: Point, from: Size, to: Size): Point {
  return { x: (p.x * to.width) / from.width, y: (p.y * to.height) / from.height };
}

export function mapQuad(q: Quadrilateral, f: (p: Point) => Point): Quadrilateral {
  return {
    topLeft: f(q.topLeft),
    topRight: f(q.topRight),
    bottomRight: f(q.bottomRight),
    bottomLeft: f(q.bottomLeft),
  };
}

/** Corners as an array, clockwise from the top-left. */
export function quadPoints(q: Quadrilateral): Point[] {
  return CORNER_KEYS.map((k) => q[k]);
}

/** Size of the analysis frame: longest side at most `maxSide`, never upscaled, at least 1 px. */
export function analysisSize(videoWidth: number, videoHeight: number, maxSide = 640): Size {
  const longest = Math.max(videoWidth, videoHeight);
  if (longest <= 0) return { width: 0, height: 0 };
  const scale = Math.min(1, maxSide / longest);
  return {
    width: Math.max(1, Math.round(videoWidth * scale)),
    height: Math.max(1, Math.round(videoHeight * scale)),
  };
}

/** `points` attribute of an SVG polygon. */
export function polygonPoints(q: Quadrilateral): string {
  return quadPoints(q)
    .map((p) => `${round2(p.x)},${round2(p.y)}`)
    .join(" ");
}

function round2(v: number): number {
  return Math.round(v * 100) / 100;
}

/** Keeps a point inside [0, width] x [0, height]. */
export function clampPoint(p: Point, size: Size): Point {
  return {
    x: Math.min(Math.max(p.x, 0), size.width),
    y: Math.min(Math.max(p.y, 0), size.height),
  };
}

/** True when the four corners, in order, form a strictly convex, non-degenerate shape. */
export function isConvexQuad(q: Quadrilateral): boolean {
  const pts = quadPoints(q);
  let sign = 0;
  for (let i = 0; i < 4; i++) {
    const a = pts[i]!;
    const b = pts[(i + 1) % 4]!;
    const c = pts[(i + 2) % 4]!;
    const cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
    if (Math.abs(cross) < 1e-9) return false;
    const s = Math.sign(cross);
    if (sign === 0) sign = s;
    else if (s !== sign) return false;
  }
  return true;
}

/** Rectangle covering the whole image. */
export function fullQuad(size: Size): Quadrilateral {
  return insetQuad(size, 0);
}

/** Starting outlines for manual book splitting when the binding is unclear. */
export function centerSplit(size: Size): [Quadrilateral, Quadrilateral] {
  const x = size.width / 2;
  const left = fullQuad(size);
  const right = fullQuad(size);
  left.topRight.x = left.bottomRight.x = x;
  right.topLeft.x = right.bottomLeft.x = x;
  return [left, right];
}

/** Rectangle inset from each edge by `margin` (a fraction of width and height). */
export function insetQuad(size: Size, margin = 0.05): Quadrilateral {
  const x0 = size.width * margin;
  const y0 = size.height * margin;
  const x1 = size.width - x0;
  const y1 = size.height - y0;
  return {
    topLeft: { x: x0, y: y0 },
    topRight: { x: x1, y: y0 },
    bottomRight: { x: x1, y: y1 },
    bottomLeft: { x: x0, y: y1 },
  };
}
