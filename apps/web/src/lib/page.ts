import { clampEnhancement } from "./enhancement";
import type { PageAspect, PageRecord, PageRenderOptions } from "./types";

/**
 * The page size to reprocess a stored page with. Pages stored before the size was recorded
 * use their own width-to-height ratio, which gives the same output size as the first run.
 * The engine reads a custom ratio without its orientation, so the rotation does not matter.
 */
export function storedAspect(page: Pick<PageRecord, "aspect" | "width" | "height">): PageAspect {
  return page.aspect ?? { type: "custom", width: page.width, height: page.height };
}

/** Parameters that reproduce `page` from its original photo. */
export function renderOptions(page: PageRecord): PageRenderOptions {
  return {
    corners: page.corners,
    aspect: storedAspect(page),
    ...(page.dewarp ? { dewarp: page.dewarp } : {}),
    rotation: page.rotation,
    enhancement: clampEnhancement(page.enhancement),
  };
}
