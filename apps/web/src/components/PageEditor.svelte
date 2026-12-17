<script lang="ts" module>
  import type { EnhancementOptions, Quadrilateral, Rotation } from "../lib/types";

  /** Stored page parameters to start from when re-editing. */
  export interface EditorInitial {
    corners: Quadrilateral;
    rotation: Rotation;
    enhancement: EnhancementOptions;
  }
</script>

<script lang="ts">
  import { defaultEnhancement } from "../lib/enhancement";
  // Shared editor body for new photos (CropScreen) and stored pages (EditPageScreen).
  // Loads the photo into the worker, edits corners and options, processes the page.
  import { transfer } from "comlink";
  import CornerEditor from "./CornerEditor.svelte";
  import { scanner } from "../scanner/client";
  import { settings } from "../lib/settings.svelte";
  import type { EnhanceMode, PageAspect, PageProcessOptions, PageUpdate, ProcessedPage } from "../lib/types";
  import { fullQuad, insetQuad, isConvexQuad } from "../camera/mapping";

  interface Props {
    photo: Blob;
    /** Stored parameters when re-editing; null uses detection and the default settings. */
    initial: EditorInitial | null;
    title: string;
    /** Stores the result. May navigate away; the editor releases the photo when it unmounts. */
    onSave: (page: PageUpdate, processed: ProcessedPage) => Promise<void>;
    onCancel: () => void;
  }

  let { photo, initial, title, onSave, onCancel }: Props = $props();

  type AspectKey = "auto" | "a4" | "usLetter" | "usLegal" | "a3" | "businessCard";
  const ASPECTS: { key: AspectKey; label: string }[] = [
    { key: "auto", label: "Auto" },
    { key: "a4", label: "A4" },
    { key: "usLetter", label: "Letter" },
    { key: "usLegal", label: "Legal" },
    { key: "a3", label: "A3" },
    { key: "businessCard", label: "Card" },
  ];
  const MODES: { mode: EnhanceMode; label: string }[] = [
    { mode: "original", label: "Original" },
    { mode: "auto", label: "Auto" },
    { mode: "grayscale", label: "Grayscale" },
    { mode: "blackAndWhite", label: "B&W" },
  ];
  const ROTATIONS: Rotation[] = ["none", "clockwise90", "half", "counterClockwise90"];
  const ROTATION_DEGREES: Record<Rotation, number> = { none: 0, clockwise90: 90, half: 180, counterClockwise90: 270 };

  let src = $state<string | null>(null);
  let photoId = $state<string | null>(null);
  let imageWidth = $state(0);
  let imageHeight = $state(0);
  let loadError = $state<string | null>(null);

  let corners = $state<Quadrilateral>({
    topLeft: { x: 0, y: 0 },
    topRight: { x: 0, y: 0 },
    bottomRight: { x: 0, y: 0 },
    bottomLeft: { x: 0, y: 0 },
  });
  let startCorners: Quadrilateral | null = null;
  let notice = $state<string | null>(null);
  let rotation = $state<Rotation>("none");
  let mode = $state<EnhanceMode>(settings.value.defaultMode);
  let aspectKey = $state<AspectKey>("auto");
  let brightness = 0;
  let contrast = 0;

  let busy = $state(false);
  let error = $state<string | null>(null);
  let previewUrl = $state<string | null>(null);
  let previewClose: HTMLButtonElement | undefined = $state();
  let lastProcessed: { key: string; page: ProcessedPage } | null = null;

  const valid = $derived(isConvexQuad(corners));
  const ready = $derived(photoId !== null && imageWidth > 0);

  $effect(() => {
    const blob = photo;
    const url = URL.createObjectURL(blob);
    let cancelled = false;
    let loadedId: string | null = null;
    src = url;
    photoId = null;
    loadError = null;

    void (async () => {
      try {
        const bytes = new Uint8Array(await blob.arrayBuffer());
        const api = scanner();
        await api.init();
        const loaded = await api.loadPhoto(transfer(bytes, [bytes.buffer]));
        if (cancelled) {
          void api.releasePhoto(loaded.photoId).catch(() => {});
          return;
        }
        loadedId = loaded.photoId;
        const size = { width: loaded.width, height: loaded.height };
        const best = loaded.candidates[0]?.corners ?? null;
        if (initial) {
          startCorners = initial.corners;
          rotation = initial.rotation;
          mode = initial.enhancement.mode;
          brightness = initial.enhancement.brightness;
          contrast = initial.enhancement.contrast;
          notice = null;
        } else if (best) {
          startCorners = best;
          notice = null;
        } else {
          startCorners = insetQuad(size, 0.05);
          notice = "No document edges found — drag the corners";
        }
        corners = startCorners;
        imageWidth = loaded.width;
        imageHeight = loaded.height;
        photoId = loaded.photoId;
      } catch (e) {
        if (!cancelled) loadError = `Could not open the photo. ${message(e)}`;
      }
    })();

    return () => {
      cancelled = true;
      URL.revokeObjectURL(url);
      if (loadedId) {
        try {
          void scanner()
            .releasePhoto(loadedId)
            .catch(() => {});
        } catch {
          // The worker is gone; nothing to release.
        }
      }
    };
  });

  $effect(() => {
    const url = previewUrl;
    if (!url) return;
    previewClose?.focus();
    return () => URL.revokeObjectURL(url);
  });

  function message(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  function aspect(): PageAspect {
    return { type: aspectKey };
  }

  function options(): PageProcessOptions {
    return {
      corners: $state.snapshot(corners),
      aspect: aspect(),
      rotation,
      enhancement: { ...defaultEnhancement(mode), brightness, contrast },
      jpegQuality: settings.value.jpegQuality,
    };
  }

  async function process(): Promise<ProcessedPage> {
    if (!photoId) throw new Error("The photo is not loaded.");
    const opts = options();
    const key = JSON.stringify(opts);
    if (lastProcessed?.key === key) return lastProcessed.page;
    const page = await scanner().processPage(photoId, opts);
    lastProcessed = { key, page };
    return page;
  }

  function jpeg(bytes: Uint8Array): Blob {
    return new Blob([bytes as Uint8Array<ArrayBuffer>], { type: "image/jpeg" });
  }

  async function save(): Promise<void> {
    if (busy || !ready || !valid) return;
    busy = true;
    error = null;
    try {
      const page = await process();
      await onSave(
        {
          processed: jpeg(page.processed),
          thumbnail: jpeg(page.thumbnail),
          width: page.width,
          height: page.height,
          corners: page.corners,
          rotation: page.rotation,
          enhancement: page.enhancement,
          engineVersion: page.engineVersion,
        },
        page,
      );
    } catch (e) {
      error = `Could not save the page. ${message(e)}`;
    } finally {
      busy = false;
    }
  }

  async function preview(): Promise<void> {
    if (busy || !ready || !valid) return;
    busy = true;
    error = null;
    try {
      const page = await process();
      previewUrl = URL.createObjectURL(jpeg(page.processed));
    } catch (e) {
      error = `Could not make the preview. ${message(e)}`;
    } finally {
      busy = false;
    }
  }

  function rotate(step: 1 | -1): void {
    const i = ROTATIONS.indexOf(rotation);
    rotation = ROTATIONS[(i + step + ROTATIONS.length) % ROTATIONS.length] ?? "none";
  }

  function resetCorners(): void {
    if (startCorners) corners = startCorners;
  }

  function fullImage(): void {
    corners = fullQuad({ width: imageWidth, height: imageHeight });
  }

  function onPreviewKey(event: KeyboardEvent): void {
    if (event.key === "Escape") previewUrl = null;
  }
</script>

<section class="editor" aria-busy={!ready || busy}>
  <header class="bar">
    <button type="button" class="icon" onclick={onCancel} aria-label="Cancel">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
    </button>
    <h1>{title}</h1>
    <button type="button" class="primary" onclick={save} disabled={busy || !ready || !valid}>
      {busy ? "Saving…" : "Save page"}
    </button>
  </header>

  <div class="canvas">
    {#if loadError}
      <p class="message error" role="alert">{loadError}</p>
    {:else if !ready || !src}
      <div class="loading" role="status">
        <span class="spinner" aria-hidden="true"></span>
        <span>Loading photo…</span>
      </div>
    {:else}
      <CornerEditor {src} {imageWidth} {imageHeight} bind:corners />
    {/if}
  </div>

  <div class="notes" aria-live="polite">
    {#if ready && !valid}
      <p class="message error">The corners cross. Drag them into a four-sided shape.</p>
    {:else if notice}
      <p class="message">{notice}</p>
    {/if}
    {#if error}
      <p class="message error" role="alert">{error}</p>
    {/if}
  </div>

  <div class="controls">
    <div class="row">
      <button type="button" class="tool" onclick={() => rotate(-1)} disabled={!ready} aria-label="Rotate left">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4v6h6M4.5 10A8 8 0 1 1 6 16" /></svg>
      </button>
      <span class="rotation" aria-live="polite">{ROTATION_DEGREES[rotation]}°</span>
      <button type="button" class="tool" onclick={() => rotate(1)} disabled={!ready} aria-label="Rotate right">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 4v6h-6M19.5 10A8 8 0 1 0 18 16" /></svg>
      </button>
      <button type="button" class="text" onclick={resetCorners} disabled={!ready}>Reset corners</button>
      <button type="button" class="text" onclick={fullImage} disabled={!ready}>Full image</button>
    </div>

    <div class="row">
      <div class="chips" role="group" aria-label="Filter">
        {#each MODES as m (m.mode)}
          <button type="button" class="chip" aria-pressed={mode === m.mode} onclick={() => (mode = m.mode)}>
            {m.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="row">
      <label class="aspect">
        <span>Page size</span>
        <select bind:value={aspectKey}>
          {#each ASPECTS as a (a.key)}
            <option value={a.key}>{a.label}</option>
          {/each}
        </select>
      </label>
      <button type="button" class="text" onclick={preview} disabled={busy || !ready || !valid}>Preview</button>
    </div>
  </div>

  {#if previewUrl}
    <div
      class="preview"
      role="dialog"
      aria-modal="true"
      aria-label="Page preview"
      tabindex="-1"
      onkeydown={onPreviewKey}
    >
      <img src={previewUrl} alt="Processed page preview" />
      <div class="row">
        <button type="button" class="text" bind:this={previewClose} onclick={() => (previewUrl = null)}>
          Back to editing
        </button>
        <button type="button" class="primary" onclick={save} disabled={busy}>
          {busy ? "Saving…" : "Save page"}
        </button>
      </div>
    </div>
  {/if}
</section>

<style>
  .editor {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: var(--camera-bg);
    color: var(--camera-text);
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom)
      env(safe-area-inset-left);
  }

  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
  }

  h1 {
    flex: 1;
    margin: 0;
    font-size: 1.05rem;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .canvas {
    position: relative;
    flex: 1;
    min-height: 0;
    margin: 0 var(--space-4);
  }

  .loading {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--space-3);
  }

  .spinner {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    border: 3px solid color-mix(in srgb, var(--camera-text) 25%, transparent);
    border-top-color: var(--camera-text);
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .notes {
    min-height: var(--space-5);
    padding: var(--space-2) var(--space-4) 0;
  }

  .message {
    margin: 0;
    font-size: 0.9rem;
    text-align: center;
  }

  .canvas > .message {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    padding: var(--space-4);
  }

  .error {
    color: var(--danger);
  }

  .controls {
    display: grid;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3) var(--space-3);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  button {
    min-width: var(--tap);
    min-height: var(--tap);
    border-radius: var(--radius);
    border: 0;
    color: inherit;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  button:focus-visible,
  select:focus-visible {
    outline: 2px solid var(--camera-text);
    outline-offset: 2px;
  }

  .icon,
  .tool {
    display: grid;
    place-items: center;
    background: transparent;
  }

  .tool,
  .text,
  .chip {
    background: color-mix(in srgb, var(--camera-text) 12%, transparent);
  }

  svg {
    width: 24px;
    height: 24px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .text {
    padding: 0 var(--space-3);
  }

  .primary {
    padding: 0 var(--space-4);
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }

  .rotation {
    min-width: 3ch;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .chips {
    display: flex;
    gap: var(--space-2);
    overflow-x: auto;
  }

  .chip {
    padding: 0 var(--space-4);
    border-radius: 999px;
  }

  .chip[aria-pressed="true"] {
    background: var(--camera-text);
    color: var(--camera-bg);
    font-weight: 600;
  }

  .aspect {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  select {
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border-radius: var(--radius);
    border: 1px solid color-mix(in srgb, var(--camera-text) 30%, transparent);
    background: var(--camera-bg);
    color: var(--camera-text);
    font: inherit;
  }

  .preview {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: calc(env(safe-area-inset-top) + var(--space-4)) var(--space-4)
      calc(env(safe-area-inset-bottom) + var(--space-4));
    background: var(--camera-bg);
  }

  .preview img {
    flex: 1;
    min-height: 0;
    width: 100%;
    object-fit: contain;
  }
</style>
