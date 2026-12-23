// Live before and after comparison: renders a downscaled copy in the worker after the
// controls settle.

import { debounce } from "../lib/debounce";
import { defaultEnhancement } from "../lib/enhancement";
import { errorMessage } from "../lib/error";
import { jpegBlob } from "../lib/jpeg";
import type { PageRenderOptions } from "../lib/types";
import { scanner } from "../scanner/client";

/** Longest side of the photo copy that live previews are made from. */
export const PREVIEW_MAX_SIDE = 800;
/** Wait for the sliders to settle before the worker makes a preview. */
const PREVIEW_DELAY_MS = 200;

export class LivePreview {
  beforeUrl = $state<string | null>(null);
  afterUrl = $state<string | null>(null);
  updating = $state(false);
  error = $state<string | null>(null);
  /** Increases with each preview request; older results are dropped. */
  #seq = 0;
  /** Geometry of the current "before" image, so slider changes do not remake it. */
  #beforeKey: string | null = null;

  /** Requests new images; only the last request of a burst runs. */
  readonly schedule = debounce((photoId: string, render: PageRenderOptions) => {
    void this.#render(photoId, render);
  }, PREVIEW_DELAY_MS);

  /** Drops pending work and releases the images. */
  dispose(): void {
    this.schedule.cancel();
    this.#seq += 1;
    this.#setBefore(null, null);
    this.#setAfter(null);
  }

  async #render(photoId: string, render: PageRenderOptions): Promise<void> {
    const seq = ++this.#seq;
    this.updating = true;
    this.error = null;
    const key = JSON.stringify([render.corners, render.aspect, render.dewarp, render.rotation]);
    try {
      const api = scanner();
      const after = await api.previewPage(photoId, { ...render, maxSide: PREVIEW_MAX_SIDE });
      const before =
        key === this.#beforeKey
          ? null
          : await api.previewPage(photoId, {
              ...render,
              dewarp: typeof render.dewarp === "object" ? "off" : render.dewarp,
              enhancement: defaultEnhancement("original"),
              maxSide: PREVIEW_MAX_SIDE,
            });
      if (seq !== this.#seq) return;
      this.#setAfter(URL.createObjectURL(jpegBlob(after.image)));
      if (before) this.#setBefore(URL.createObjectURL(jpegBlob(before.image)), key);
    } catch (e) {
      if (seq === this.#seq) this.error = `Could not update the comparison. ${errorMessage(e)}`;
    } finally {
      if (seq === this.#seq) this.updating = false;
    }
  }

  #setBefore(url: string | null, key: string | null): void {
    if (this.beforeUrl) URL.revokeObjectURL(this.beforeUrl);
    this.beforeUrl = url;
    this.#beforeKey = key;
  }

  #setAfter(url: string | null): void {
    if (this.afterUrl) URL.revokeObjectURL(this.afterUrl);
    this.afterUrl = url;
  }
}
