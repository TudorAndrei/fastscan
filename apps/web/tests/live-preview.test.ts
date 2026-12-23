import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fullQuad } from "../src/camera/mapping";
import { LivePreview } from "../src/editor/live-preview.svelte";
import { defaultEnhancement } from "../src/lib/enhancement";
import type { PageRenderOptions } from "../src/lib/types";

const previewPage = vi.hoisted(() => vi.fn<() => Promise<{ image: Uint8Array }>>());
vi.mock("../src/scanner/client", () => ({ scanner: () => ({ previewPage }) }));

const render: PageRenderOptions = {
  corners: fullQuad({ width: 40, height: 20 }),
  aspect: { type: "auto" },
  dewarp: "off",
  rotation: "none",
  enhancement: defaultEnhancement("auto"),
};
const image = { image: new Uint8Array([1]) };

/** Object URLs that are not revoked. */
let live: Set<string>;

beforeEach(() => {
  vi.useFakeTimers();
  previewPage.mockReset().mockResolvedValue(image);
  live = new Set();
  let count = 0;
  vi.spyOn(URL, "createObjectURL").mockImplementation(() => {
    const url = `blob:${++count}`;
    live.add(url);
    return url;
  });
  vi.spyOn(URL, "revokeObjectURL").mockImplementation((url) => void live.delete(url));
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("remakes the before image only for new geometry and releases replaced images", async () => {
  const preview = new LivePreview();
  preview.schedule("photo", render);
  await vi.advanceTimersByTimeAsync(200);
  const before = preview.beforeUrl;
  const after = preview.afterUrl;

  preview.schedule("photo", { ...render, enhancement: defaultEnhancement("grayscale") });
  await vi.advanceTimersByTimeAsync(200);
  expect(preview.beforeUrl).toBe(before);
  expect(preview.afterUrl).not.toBe(after);
  expect(live).toEqual(new Set([preview.beforeUrl, preview.afterUrl]));

  preview.schedule("photo", { ...render, rotation: "half" });
  await vi.advanceTimersByTimeAsync(200);
  expect(preview.beforeUrl).not.toBe(before);
  expect(live).toEqual(new Set([preview.beforeUrl, preview.afterUrl]));

  preview.dispose();
  expect(live.size).toBe(0);
});

it("drops the result and the error of an older request", async () => {
  let fail: (error: Error) => void = () => {};
  previewPage.mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
  const preview = new LivePreview();
  preview.schedule("photo", render);
  await vi.advanceTimersByTimeAsync(200);
  preview.schedule("photo", render);
  await vi.advanceTimersByTimeAsync(200);
  const after = preview.afterUrl;
  expect(after).not.toBeNull();

  fail(new Error("late"));
  await vi.advanceTimersByTimeAsync(0);
  expect(preview.error).toBeNull();
  expect(preview.afterUrl).toBe(after);
});

it("makes no image after it is disposed", async () => {
  let finish: (value: typeof image) => void = () => {};
  previewPage.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
  const preview = new LivePreview();
  preview.schedule("photo", render);
  await vi.advanceTimersByTimeAsync(200);
  preview.dispose();
  finish(image);
  await vi.advanceTimersByTimeAsync(0);
  expect(preview.afterUrl).toBeNull();
  expect(live.size).toBe(0);
});
