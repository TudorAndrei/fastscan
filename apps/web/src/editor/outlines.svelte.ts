// The page outlines on one photo: one page, or the two pages of an open book.

import { centerSplit, fullQuad, isConvexQuad, type Size } from "../camera/mapping";
import type { Quadrilateral } from "../lib/types";
import { scanner } from "../scanner/client";

export type BookSide = "left" | "right";
export type Side = "single" | BookSide;

export interface PageOutline {
  side: Side;
  corners: Quadrilateral;
}

interface Spread {
  active: BookSide;
  /** Outline of the page that is not active. */
  other: Quadrilateral;
  suggested: Record<BookSide, Quadrilateral>;
  /** Outline and notice to go back to when the user joins the pages. */
  single: Quadrilateral;
  previousNotice: string | null;
}

export class PageOutlines {
  /** Outline of the active page. */
  corners = $state<Quadrilateral>(fullQuad({ width: 0, height: 0 }));
  /** Advice about the outlines. */
  notice = $state<string | null>(null);
  /** True while the worker looks for the binding. */
  splitting = $state(false);
  #spread = $state<Spread | null>(null);

  #photoId: string | null = null;
  #size: Size = { width: 0, height: 0 };
  #start: Quadrilateral | null = null;

  /** Drops the photo and its book split. A split that still runs has no effect. */
  clear(): void {
    this.#photoId = null;
    this.#spread = null;
  }

  open(photoId: string, size: Size, corners: Quadrilateral, notice: string | null): void {
    this.#photoId = photoId;
    this.#size = size;
    this.#start = corners;
    this.corners = corners;
    this.notice = notice;
  }

  get side(): Side {
    return this.#spread?.active ?? "single";
  }

  get active(): PageOutline {
    return { side: this.side, corners: this.corners };
  }

  /** Outline of the book page that is not active. */
  get other(): Quadrilateral | null {
    return this.#spread?.other ?? null;
  }

  get valid(): boolean {
    return isConvexQuad(this.corners) && (!this.#spread || isConvexQuad(this.#spread.other));
  }

  /** The pages to save, the left page first. */
  get pages(): [PageOutline, PageOutline?] {
    if (!this.#spread) return [this.active];
    const { active, other } = this.#spread;
    return active === "left"
      ? [this.active, { side: "right", corners: other }]
      : [{ side: "left", corners: other }, this.active];
  }

  /** Divides the photo into two pages at the binding, or at the center if none is found. */
  async split(): Promise<void> {
    const id = this.#photoId;
    if (!id || this.splitting) return;
    this.splitting = true;
    try {
      const detected = await scanner().detectBook(id);
      if (id !== this.#photoId) return;
      const [left, right] = detected ?? centerSplit(this.#size);
      this.#spread = {
        active: "left",
        other: right,
        suggested: { left, right },
        single: this.corners,
        previousNotice: this.notice,
      };
      this.corners = left;
      this.notice = detected
        ? "Check both page outlines."
        : "Check the center split. Drag corners to the binding.";
    } finally {
      this.splitting = false;
    }
  }

  /** Goes back to one page, with the outline from before the split. */
  join(): void {
    if (!this.#spread) return;
    this.corners = this.#spread.single;
    this.notice = this.#spread.previousNotice;
    this.#spread = null;
  }

  select(side: BookSide): void {
    if (!this.#spread || this.#spread.active === side) return;
    const next = this.#spread.other;
    this.#spread.other = this.corners;
    this.#spread.active = side;
    this.corners = next;
  }

  resetCorners(): void {
    if (this.#spread) this.corners = this.#spread.suggested[this.#spread.active];
    else if (this.#start) this.corners = this.#start;
  }

  selectFullImage(): void {
    this.corners = fullQuad(this.#size);
  }
}
