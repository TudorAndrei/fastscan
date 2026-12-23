// Correction of bent pages: the geometric "curved page" option and the UVDoc grids.

import { defaultEnhancement } from "../lib/enhancement";
import { errorMessage } from "../lib/error";
import type { Dewarp, PageRenderOptions, Quadrilateral } from "../lib/types";
import { modelBaseUrl } from "../ocr/models";
import { modelStore } from "../ocr/store";
import { scanner } from "../scanner/client";
import { predictGrid } from "../uvdoc/client";
import { downloadUvdoc, uvdocPresent } from "../uvdoc/model";
import { PREVIEW_MAX_SIDE } from "./live-preview.svelte";
import type { PageOutline, Side } from "./outlines.svelte";

/** A grid is valid for one selected crop. Do not reuse it on a different page. */
interface Correction {
  crop: string;
  uvdoc: number[];
}

const cropKey = (corners: Quadrilateral): string => JSON.stringify(corners);

export class PageFlattening {
  /** Curved book page correction: the page edges bend, as in an open book. */
  curved = $state(false);
  /** The UVDoc model is on this device. */
  installed = $state(false);
  /** Received bytes while the model downloads. */
  downloadProgress = $state<number | null>(null);
  #corrections = $state.raw<Partial<Record<Side, Correction>>>({});
  #controller = $state.raw<AbortController | null>(null);

  /** Drops the corrections of the previous photo. Call the result when the new photo goes away. */
  open(): () => void {
    let closed = false;
    this.#corrections = {};
    void uvdocPresent(modelStore).then((present) => {
      if (!closed) this.installed = present;
    });
    return () => {
      closed = true;
      this.stop();
    };
  }

  /** Takes over the correction that is stored with a page. */
  restore(dewarp: Dewarp | undefined, corners: Quadrilateral): void {
    this.curved = dewarp === "on" || dewarp === "auto";
    if (typeof dewarp === "object") {
      this.#corrections = {
        single: { crop: cropKey(corners), uvdoc: $state.snapshot(dewarp.uvdoc) },
      };
    }
  }

  get running(): boolean {
    return this.#controller !== null;
  }

  stop(): void {
    this.#controller?.abort();
  }

  /** "outdated" means that the crop changed after UVDoc corrected this page. */
  status({ side, corners }: PageOutline): "none" | "applied" | "outdated" {
    const saved = this.#corrections[side];
    if (!saved) return "none";
    return saved.crop === cropKey(corners) ? "applied" : "outdated";
  }

  dewarp({ side, corners }: PageOutline): Dewarp {
    const saved = this.#corrections[side];
    if (saved?.crop === cropKey(corners)) return { uvdoc: saved.uvdoc };
    return this.curved ? "on" : "off";
  }

  undo(side: Side): void {
    this.#corrections = { ...this.#corrections, [side]: undefined };
  }

  /**
   * Predicts and stores the UVDoc grid of one crop; downloads the model on first use.
   * Returns true when the correction is applied, and false when it was stopped or failed.
   */
  async apply(
    photoId: string,
    side: Side,
    render: Pick<PageRenderOptions, "corners" | "aspect" | "rotation">,
    onError: (text: string) => void,
  ): Promise<boolean> {
    if (this.#controller) return false;
    const controller = new AbortController();
    const { signal } = controller;
    this.#controller = controller;
    try {
      if (!(await uvdocPresent(modelStore))) {
        signal.throwIfAborted();
        this.downloadProgress = 0;
        await downloadUvdoc({
          store: modelStore,
          baseUrl: modelBaseUrl(),
          signal,
          onProgress: (received) => (this.downloadProgress = received),
        });
        this.downloadProgress = null;
      }
      this.installed = true;
      signal.throwIfAborted();
      const input = await scanner().uvdocInput(photoId, render.corners);
      const uvdoc = await predictGrid(input, signal);
      // The renderer validates the grid before we enable it for saving.
      await scanner().previewPage(photoId, {
        ...render,
        enhancement: defaultEnhancement("original"),
        dewarp: { uvdoc },
        maxSide: PREVIEW_MAX_SIDE,
      });
      // The editor also stops the correction when the photo changes.
      if (signal.aborted) return false;
      this.#corrections = {
        ...this.#corrections,
        [side]: { crop: cropKey(render.corners), uvdoc },
      };
      return true;
    } catch (e) {
      if (!signal.aborted) {
        onError(
          this.downloadProgress === null
            ? `Could not flatten the page. ${errorMessage(e)}`
            : `Could not download UVDoc. ${errorMessage(e)}`,
        );
        this.installed = await uvdocPresent(modelStore);
      }
      return false;
    } finally {
      this.downloadProgress = null;
      this.#controller = null;
    }
  }
}
