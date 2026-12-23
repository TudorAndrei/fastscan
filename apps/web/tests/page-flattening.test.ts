import { beforeEach, expect, it, vi } from "vitest";
import { centerSplit } from "../src/camera/mapping";
import { PageFlattening } from "../src/editor/flattening.svelte";

const mocks = vi.hoisted(() => ({
  predictGrid: vi.fn<(input: Float32Array, signal: AbortSignal) => Promise<number[]>>(),
  previewPage: vi.fn<() => Promise<void>>(),
}));
vi.mock("../src/ocr/store", () => ({ modelStore: {} }));
vi.mock("../src/uvdoc/model", () => ({ uvdocPresent: async () => true, downloadUvdoc: vi.fn() }));
vi.mock("../src/uvdoc/client", () => ({ predictGrid: mocks.predictGrid }));
vi.mock("../src/scanner/client", () => ({
  scanner: () => ({ uvdocInput: async () => new Float32Array(), previewPage: mocks.previewPage }),
}));

const [left, right] = centerSplit({ width: 400, height: 200 });
const render = { corners: left, aspect: { type: "auto" }, rotation: "none" } as const;
const onError = vi.fn<(text: string) => void>();

beforeEach(() => {
  onError.mockReset();
  mocks.predictGrid.mockReset().mockResolvedValue([1, 2]);
  mocks.previewPage.mockReset().mockResolvedValue();
});

it("binds a correction to one crop of one side", async () => {
  const flattening = new PageFlattening();
  flattening.curved = true;
  expect(await flattening.apply("photo", "left", render, onError)).toBe(true);
  expect(flattening.dewarp({ side: "left", corners: left })).toEqual({ uvdoc: [1, 2] });
  expect(flattening.status({ side: "left", corners: left })).toBe("applied");
  // Another crop of this side, and the same crop on another side.
  expect(flattening.dewarp({ side: "left", corners: right })).toBe("on");
  expect(flattening.status({ side: "left", corners: right })).toBe("outdated");
  expect(flattening.status({ side: "right", corners: left })).toBe("none");
  flattening.undo("left");
  expect(flattening.status({ side: "left", corners: left })).toBe("none");
});

it("stops without a correction or an error when the photo goes away", async () => {
  mocks.predictGrid.mockImplementation(
    (_, signal) =>
      new Promise((_resolve, reject) =>
        signal.addEventListener("abort", () => reject(signal.reason)),
      ),
  );
  const flattening = new PageFlattening();
  const close = flattening.open();
  const applied = flattening.apply("photo", "single", render, onError);
  await vi.waitFor(() => expect(mocks.predictGrid).toHaveBeenCalled());
  close();
  expect(await applied).toBe(false);
  expect(onError).not.toHaveBeenCalled();
  expect(flattening.running).toBe(false);
  expect(flattening.status({ side: "single", corners: left })).toBe("none");
});

it("does not keep a grid that the renderer refuses", async () => {
  mocks.previewPage.mockRejectedValue(new Error("folded grid"));
  const flattening = new PageFlattening();
  expect(await flattening.apply("photo", "single", render, onError)).toBe(false);
  expect(onError).toHaveBeenCalledWith("Could not flatten the page. folded grid");
  expect(flattening.status({ side: "single", corners: left })).toBe("none");
});
