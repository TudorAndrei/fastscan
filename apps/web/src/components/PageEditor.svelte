<script lang="ts" module>
  import type {
    ClaheParams,
    Dewarp,
    EnhancementOptions,
    PageAspect,
    Quadrilateral,
    Rotation,
  } from "../lib/types";

  /** Stored page parameters to start from when re-editing. */
  export interface EditorInitial {
    corners: Quadrilateral;
    rotation: Rotation;
    enhancement: EnhancementOptions;
    /** Absent for pages stored before the page size was recorded. */
    aspect?: PageAspect;
    /** Curved book page correction; absent means off. */
    dewarp?: Dewarp;
  }
</script>

<script lang="ts">
  // Shared editor body for new photos (CropScreen) and stored pages (EditPageScreen).
  // Loads the photo into the worker, edits corners and options, processes the page.
  import { transfer } from "comlink";
  import {
    ADJUSTMENTS,
    DEFAULT_CLAHE,
    clampEnhancement,
    defaultEnhancement,
    formatAdjustment,
    fromPercent,
    isAdjusted,
    toPercent,
    type Adjustment,
  } from "../lib/enhancement";
  import { debounce } from "../lib/debounce";
  import CornerEditor from "./CornerEditor.svelte";
  import { scanner } from "../scanner/client";
  import { settings } from "../lib/settings.svelte";
  import { modelStore } from "../ocr/store";
  import { predictGrid } from "../uvdoc/client";
  import { downloadUvdoc, UVDOC_BYTES, uvdocPresent } from "../uvdoc/model";
  import { modelBaseUrl } from "../ocr/models";
  import { formatBytes } from "../lib/format";
  import type {
    EnhanceMode,
    PageProcessOptions,
    PageRenderOptions,
    PageUpdate,
    ProcessedPage,
  } from "../lib/types";
  import { centerSplit, fullQuad, isConvexQuad } from "../camera/mapping";

  interface Props {
    photo: Blob;
    /** Stored parameters when re-editing; null uses detection and the default settings. */
    initial: EditorInitial | null;
    fullFrame?: boolean;
    title: string;
    /** Stores the result. May navigate away; the editor releases the photo when it unmounts. */
    onSave: (page: PageUpdate, right?: PageUpdate) => Promise<void>;
    onCancel: () => void;
  }

  let { photo, initial, fullFrame = false, title, onSave, onCancel }: Props = $props();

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
  /** Longest side of the photo copy that live previews are made from. */
  const PREVIEW_MAX_SIDE = 800;
  /** Wait for the sliders to settle before the worker makes a preview. */
  const PREVIEW_DELAY_MS = 200;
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
  let splitting = $state(false);
  let spread = $state<{
    active: 0 | 1;
    other: Quadrilateral;
    suggested: [Quadrilateral, Quadrilateral];
    single: Quadrilateral;
    previousNotice: string | null;
  } | null>(null);
  let notice = $state<string | null>(null);
  let rotation = $state<Rotation>("none");
  let mode = $state<EnhanceMode>(settings.value.defaultMode);
  let aspectKey = $state<AspectKey>("auto");
  /** Curved book page correction: the page edges bend, as in an open book. */
  let curved = $state(false);
  // A grid is valid for one selected crop. Do not reuse it on a different page.
  type Side = "single" | "left" | "right";
  type Correction = { crop: string; uvdoc: number[] };
  let corrections = $state.raw<Partial<Record<Side, Correction>>>({});
  const activeSide = $derived<Side>(spread ? (spread.active === 0 ? "left" : "right") : "single");
  const corrected = $derived(typeof dewarp(corners, activeSide) === "object");
  let uvdocInstalled = $state(false);
  let downloadProgress = $state<number | null>(null);
  let flattening = $state.raw<AbortController | null>(null);
  let brightness = $state(0);
  let contrast = $state(0);
  let sharpen = $state(defaultEnhancement(settings.value.defaultMode).sharpen);
  /** CLAHE parameters, or null when local contrast is off. */
  let clahe = $state<ClaheParams | null>(null);
  const enhancement = $derived(clampEnhancement({ mode, brightness, contrast, sharpen, clahe }));

  /** "crop" shows the corner editor; "adjust" shows the before and after comparison. */
  let view = $state<"crop" | "adjust">("crop");
  let beforeUrl = $state<string | null>(null);
  let afterUrl = $state<string | null>(null);
  let previewing = $state(false);
  let previewError = $state<string | null>(null);
  /** Increases with each preview request; older results are dropped. */
  let previewSeq = 0;
  /** Geometry of the current "before" image, so slider changes do not remake it. */
  let beforeKey: string | null = null;

  let busy = $state(false);
  let error = $state<string | null>(null);
  let previewUrl = $state<string | null>(null);
  let previewClose: HTMLButtonElement | undefined = $state();
  let lastProcessed: { key: string; page: ProcessedPage } | null = null;

  const valid = $derived(isConvexQuad(corners) && (!spread || isConvexQuad(spread.other)));
  const saveLabel = $derived(spread ? "Save 2 pages" : "Save page");
  const ready = $derived(photoId !== null && imageWidth > 0);

  $effect(() => {
    const blob = photo;
    const url = URL.createObjectURL(blob);
    let cancelled = false;
    let loadedId: string | null = null;
    src = url;
    photoId = null;
    spread = null;
    corrections = {};
    void uvdocPresent(modelStore).then((present) => {
      if (!cancelled) uvdocInstalled = present;
    });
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
          const stored = clampEnhancement(initial.enhancement);
          mode = stored.mode;
          brightness = stored.brightness;
          contrast = stored.contrast;
          sharpen = stored.sharpen;
          clahe = stored.clahe ?? null;
          aspectKey = aspectKeyOf(initial.aspect);
          curved = initial.dewarp === "on" || initial.dewarp === "auto";
          if (typeof initial.dewarp === "object") {
            corrections = { single: { crop: JSON.stringify(startCorners), uvdoc: $state.snapshot(initial.dewarp.uvdoc) } };
          }
          notice = null;
        } else if (fullFrame) {
          startCorners = fullQuad(size);
          notice = "Check that all text is visible. Retake the photo if text is missing.";
        } else if (best) {
          startCorners = best;
          notice = null;
        } else {
          startCorners = fullQuad(size);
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
      flattening?.abort();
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

  // Live preview: renders a downscaled copy in the worker after the controls settle.
  const schedulePreview = debounce((id: string, render: PageRenderOptions) => {
    void renderPreview(id, render);
  }, PREVIEW_DELAY_MS);

  $effect(() => {
    if (view !== "adjust" || !ready || !valid || !photoId) return;
    schedulePreview(photoId, {
      corners: $state.snapshot(corners),
      aspect: aspect(),
      dewarp: dewarp(corners, activeSide),
      rotation,
      enhancement: $state.snapshot(enhancement),
    });
  });

  $effect(() => () => {
    schedulePreview.cancel();
    previewSeq += 1;
    setPreviewUrl("before", null);
    setPreviewUrl("after", null);
  });

  async function renderPreview(id: string, render: PageRenderOptions): Promise<void> {
    const seq = ++previewSeq;
    previewing = true;
    previewError = null;
    const key = JSON.stringify([render.corners, render.aspect, render.dewarp, render.rotation]);
    try {
      const api = scanner();
      const after = await api.previewPage(id, { ...render, maxSide: PREVIEW_MAX_SIDE });
      const before =
        key === beforeKey
          ? null
          : await api.previewPage(id, {
              ...render,
              dewarp: typeof render.dewarp === "object" ? "off" : render.dewarp,
              enhancement: defaultEnhancement("original"),
              maxSide: PREVIEW_MAX_SIDE,
            });
      if (seq !== previewSeq) return;
      setPreviewUrl("after", URL.createObjectURL(jpeg(after.image)));
      if (before) {
        setPreviewUrl("before", URL.createObjectURL(jpeg(before.image)));
        beforeKey = key;
      }
    } catch (e) {
      if (seq === previewSeq) previewError = `Could not update the comparison. ${message(e)}`;
    } finally {
      if (seq === previewSeq) previewing = false;
    }
  }

  function setPreviewUrl(which: "before" | "after", url: string | null): void {
    const old = which === "before" ? beforeUrl : afterUrl;
    if (old) URL.revokeObjectURL(old);
    if (which === "before") beforeUrl = url;
    else afterUrl = url;
    if (which === "before" && url === null) beforeKey = null;
  }

  function aspectKeyOf(stored: PageAspect | undefined): AspectKey {
    return ASPECTS.find((a) => a.key === stored?.type)?.key ?? "auto";
  }

  function setMode(next: EnhanceMode): void {
    if (next === mode) return;
    mode = next;
    // Each mode has its own default sharpening; brightness and contrast carry over.
    sharpen = defaultEnhancement(next).sharpen;
  }

  function setAdjustment(key: Adjustment, percent: number): void {
    const value = fromPercent(key, percent);
    if (key === "brightness") brightness = value;
    else if (key === "contrast") contrast = value;
    else sharpen = value;
  }

  function resetAdjustments(): void {
    const base = defaultEnhancement(mode);
    brightness = base.brightness;
    contrast = base.contrast;
    sharpen = base.sharpen;
    clahe = null;
  }

  function message(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  function aspect(): PageAspect {
    return { type: aspectKey };
  }

  function dewarp(outline: Quadrilateral, side: Side): Dewarp {
    const saved = corrections[side];
    if (saved?.crop === JSON.stringify(outline)) return { uvdoc: saved.uvdoc };
    return curved ? "on" : "off";
  }

  function toggleUvdoc(): void {
    if (corrected) {
      corrections = { ...corrections, [activeSide]: undefined };
      error = null;
    } else {
      void flatten();
    }
  }

  async function flatten(): Promise<void> {
    if (!photoId || flattening || busy || splitting || !valid) return;
    const controller = new AbortController();
    const id = photoId;
    const side = activeSide;
    const crop = $state.snapshot(corners);
    flattening = controller;
    error = null;
    try {
      if (!(await uvdocPresent(modelStore))) {
        controller.signal.throwIfAborted();
        downloadProgress = 0;
        await downloadUvdoc({
          store: modelStore,
          baseUrl: modelBaseUrl(),
          signal: controller.signal,
          onProgress: (received) => (downloadProgress = received),
        });
        downloadProgress = null;
      }
      uvdocInstalled = true;
      controller.signal.throwIfAborted();
      const input = await scanner().uvdocInput(id, crop);
      const uvdoc = await predictGrid(input, controller.signal);
      // The renderer validates the grid before we enable it for saving.
      await scanner().previewPage(id, {
        corners: crop, aspect: aspect(), rotation, enhancement: defaultEnhancement("original"),
        dewarp: { uvdoc }, maxSide: PREVIEW_MAX_SIDE,
      });
      if (controller.signal.aborted || id !== photoId) return;
      corrections = { ...corrections, [side]: { crop: JSON.stringify(crop), uvdoc } };
      view = "adjust";
    } catch (e) {
      if (!controller.signal.aborted) {
        error = downloadProgress === null
          ? `Could not flatten the page. ${message(e)}`
          : `Could not download UVDoc. ${message(e)}`;
        uvdocInstalled = await uvdocPresent(modelStore);
      }
    } finally {
      if (flattening === controller) {
        downloadProgress = null;
        flattening = null;
      }
    }
  }

  function options(outline: Quadrilateral, side: Side = activeSide): PageProcessOptions {
    return {
      corners: $state.snapshot(outline),
      aspect: aspect(),
      dewarp: dewarp(outline, side),
      rotation,
      enhancement: $state.snapshot(enhancement),
      jpegQuality: settings.value.jpegQuality,
    };
  }

  async function process(opts = options(corners)): Promise<ProcessedPage> {
    if (!photoId) throw new Error("The photo is not loaded.");
    const key = JSON.stringify(opts);
    if (lastProcessed?.key === key) return lastProcessed.page;
    const page = await scanner().processPage(photoId, opts);
    lastProcessed = { key, page };
    return page;
  }

  function jpeg(bytes: Uint8Array): Blob {
    return new Blob([bytes as Uint8Array<ArrayBuffer>], { type: "image/jpeg" });
  }

  async function renderPage(opts: PageProcessOptions): Promise<PageUpdate> {
    const page = await process(opts);
    return {
      processed: jpeg(page.processed),
      thumbnail: jpeg(page.thumbnail),
      width: page.width,
      height: page.height,
      corners: page.corners,
      rotation: page.rotation,
      enhancement: page.enhancement,
      aspect: opts.aspect,
      dewarp: opts.dewarp ?? "off",
      engineVersion: page.engineVersion,
    };
  }

  async function save(): Promise<void> {
    if (busy || splitting || flattening || !ready || !valid) return;
    busy = true;
    error = null;
    try {
      const left = options(spread?.active === 1 ? spread.other : corners, spread ? "left" : "single");
      const right = spread ? options(spread.active === 1 ? corners : spread.other, "right") : null;
      // Render in sequence to limit memory use on large camera photos.
      const first = await renderPage(left);
      await onSave(first, right ? await renderPage(right) : undefined);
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

  async function toggleSpread(): Promise<void> {
    if (!photoId || splitting || busy) return;
    error = null;
    if (spread) {
      corners = spread.single;
      notice = spread.previousNotice;
      spread = null;
      return;
    }
    const id = photoId;
    splitting = true;
    try {
      const detected = await scanner().detectBook(id);
      if (id !== photoId) return;
      const suggested = detected ?? centerSplit({ width: imageWidth, height: imageHeight });
      spread = { active: 0, other: suggested[1], suggested, single: corners, previousNotice: notice };
      corners = suggested[0];
      notice = detected ? "Check both page outlines." : "Check the center split. Drag corners to the binding.";
    } catch (e) {
      error = `Could not split the book. ${message(e)}`;
    } finally {
      splitting = false;
    }
  }

  function selectSide(side: 0 | 1): void {
    if (!spread || spread.active === side) return;
    const next = spread.other;
    spread.other = corners;
    spread.active = side;
    corners = next;
  }

  function resetCorners(): void {
    if (spread) corners = spread.suggested[spread.active];
    else if (startCorners) corners = startCorners;
  }

  function fullImage(): void {
    corners = fullQuad({ width: imageWidth, height: imageHeight });
  }

  function onPreviewKey(event: KeyboardEvent): void {
    if (event.key === "Escape") previewUrl = null;
  }
</script>

<section class="editor" aria-busy={!ready || busy || splitting || !!flattening}>
  <header class="bar">
    <button type="button" class="icon" onclick={onCancel} disabled={busy} aria-label="Cancel">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
    </button>
    <h1>{title}</h1>
    <button type="button" class="primary" onclick={save} disabled={busy || splitting || !!flattening || !ready || !valid}>
      {busy ? "Saving…" : saveLabel}
    </button>
  </header>

  <div class="canvas" inert={busy || splitting || !!flattening}>
    {#if loadError}
      <p class="message error" role="alert">{loadError}</p>
    {:else if !ready || !src}
      <div class="loading" role="status">
        <span class="spinner" aria-hidden="true"></span>
        <span>Loading photo…</span>
      </div>
    {:else if view === "crop"}
      <CornerEditor {src} {imageWidth} {imageHeight} bind:corners otherPage={spread?.other ?? null} />
    {:else}
      <div class="compare" aria-busy={previewing}>
        <figure>
          {#if beforeUrl}
            <img src={beforeUrl} alt="Page before adjustments" />
          {/if}
          <figcaption>Before</figcaption>
        </figure>
        <figure class:updating={previewing}>
          {#if afterUrl}
            <img src={afterUrl} alt="Page after adjustments" />
          {/if}
          <figcaption>After</figcaption>
        </figure>
      </div>
    {/if}
  </div>

  <div class="notes" aria-live="polite">
    {#if flattening}
      <div class="row">
        {#if downloadProgress === null}
          <span>Flattening this page with UVDoc…</span>
        {:else}
          <span>Downloading UVDoc… {Math.floor(100 * downloadProgress / UVDOC_BYTES)}%</span>
        {/if}
        <button type="button" class="text" onclick={() => flattening?.abort()}>Stop</button>
      </div>
    {:else if splitting}
      <p class="message">Finding the binding…</p>
    {:else if corrected}
      <p class="message">Check the text and edges. A new crop needs a new correction.</p>
    {:else if corrections[activeSide] && valid}
      <p class="message">The crop changed. Apply UVDoc again to flatten this page.</p>
    {:else if ready && !valid}
      <p class="message error">The corners cross. Drag them into a four-sided shape.</p>
    {:else if notice}
      <p class="message">{notice}</p>
    {/if}
    {#if error}
      <p class="message error" role="alert">{error}</p>
    {/if}
    {#if view === "adjust" && previewError}
      <p class="message error" role="alert">{previewError}</p>
    {/if}
  </div>

  <div class="controls" inert={busy || splitting || !!flattening}>
    <div class="row">
      <div class="chips" role="group" aria-label="Editor view">
        <button type="button" class="chip" aria-pressed={view === "crop"} onclick={() => (view = "crop")}>Crop</button>
        <button type="button" class="chip" aria-pressed={view === "adjust"} onclick={() => (view = "adjust")}>
          Adjust
        </button>
      </div>
      {#if !initial && view === "crop"}
        <button type="button" class="text" disabled={!ready || busy || splitting} onclick={toggleSpread}>
          {spread ? "Single page" : "Split book"}
        </button>
      {/if}
    </div>

    {#if spread}
      <div class="row">
        <div class="chips" role="group" aria-label="Page to adjust">
          <button type="button" class="chip" aria-pressed={spread.active === 0} onclick={() => selectSide(0)}>Left</button>
          <button type="button" class="chip" aria-pressed={spread.active === 1} onclick={() => selectSide(1)}>Right</button>
        </div>
      </div>
    {/if}
    {#if view === "crop"}
    <div class="row">
      <button type="button" class="tool" onclick={() => rotate(-1)} disabled={!ready} aria-label="Rotate left">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4v6h6M4.5 10A8 8 0 1 1 6 16" /></svg>
      </button>
      <span class="rotation" aria-live="polite">{ROTATION_DEGREES[rotation]}°</span>
      <button type="button" class="tool" onclick={() => rotate(1)} disabled={!ready} aria-label="Rotate right">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 4v6h-6M19.5 10A8 8 0 1 0 18 16" /></svg>
      </button>
      <button type="button" class="text" onclick={resetCorners} disabled={!ready}>Reset corners</button>
      {#if !spread}
        <button type="button" class="text" onclick={fullImage} disabled={!ready}>Full image</button>
      {/if}
    </div>
    {/if}

    {#if view === "crop" || corrected}
      <div class="row">
        {#if view === "crop" && !corrected}
          <label class="toggle">
            <input type="checkbox" bind:checked={curved} disabled={!ready} />
            <span>Curved page</span>
          </label>
        {/if}
        <button type="button" class="chip" aria-pressed={corrected} onclick={toggleUvdoc} disabled={!ready || !valid}>
          {corrected ? "Undo UVDoc" : uvdocInstalled ? "Flatten with UVDoc" : `Flatten with UVDoc · ${formatBytes(UVDOC_BYTES)} download`}
        </button>
      </div>
    {/if}

    <div class="row">
      <div class="chips" role="group" aria-label="Filter">
        {#each MODES as m (m.mode)}
          <button type="button" class="chip" aria-pressed={mode === m.mode} onclick={() => setMode(m.mode)}>
            {m.label}
          </button>
        {/each}
      </div>
    </div>

    {#if view === "adjust"}
      <div class="sliders">
        {#each ADJUSTMENTS as a (a.key)}
          <div class="slider">
            <label for={`adjust-${a.key}`}>{a.label}</label>
            <input
              id={`adjust-${a.key}`}
              type="range"
              min={toPercent(a.min)}
              max={toPercent(a.max)}
              step={a.stepPercent}
              value={toPercent(enhancement[a.key])}
              aria-valuetext={formatAdjustment(a.key, enhancement[a.key])}
              disabled={!ready}
              oninput={(event) => setAdjustment(a.key, event.currentTarget.valueAsNumber)}
            />
            <output for={`adjust-${a.key}`}>{formatAdjustment(a.key, enhancement[a.key])}</output>
          </div>
        {/each}
        <label class="toggle">
          <input
            type="checkbox"
            checked={clahe !== null}
            disabled={!ready}
            onchange={(event) => (clahe = event.currentTarget.checked ? { ...DEFAULT_CLAHE } : null)}
          />
          <span>Local contrast</span>
        </label>
      </div>
      <div class="row">
        <button type="button" class="text" onclick={resetAdjustments} disabled={!ready || !isAdjusted(enhancement)}>
          Reset adjustments
        </button>
      </div>
    {/if}

    {#if view === "crop"}
    <div class="row">
      <label class="aspect">
        <span>Page size</span>
        <select bind:value={aspectKey}>
          {#each ASPECTS as a (a.key)}
            <option value={a.key}>{a.label}</option>
          {/each}
        </select>
      </label>
      <button type="button" class="text" onclick={preview} disabled={busy || splitting || !!flattening || !ready || !valid}>Preview</button>
    </div>
    {/if}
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
          {busy ? "Saving…" : saveLabel}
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

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .compare {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: var(--space-3);
  }

  .compare figure {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-height: 0;
    margin: 0;
  }

  .compare img {
    flex: 1;
    min-height: 0;
    width: 100%;
    object-fit: contain;
  }

  .compare figcaption {
    font-size: 0.9rem;
    text-align: center;
  }

  .compare .updating img {
    opacity: 0.6;
  }

  @media (prefers-reduced-motion: no-preference) {
    .compare img {
      transition: opacity 150ms ease-out;
    }
  }

  .sliders {
    display: grid;
    gap: var(--space-1);
    width: min(100%, 480px);
    margin: 0 auto;
  }

  .slider {
    display: grid;
    grid-template-columns: 7rem 1fr 4.5ch;
    align-items: center;
    gap: var(--space-2);
  }

  .slider input {
    width: 100%;
    min-height: var(--tap);
    margin: 0;
    accent-color: var(--accent);
  }

  .slider input:focus-visible {
    outline: 2px solid var(--camera-text);
    outline-offset: 2px;
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 44px;
  }

  .slider output {
    text-align: right;
    font-variant-numeric: tabular-nums;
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
    overflow-y: auto;
    max-height: 55dvh;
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
