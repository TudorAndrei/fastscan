<script lang="ts">
  import { transfer } from "comlink";
  import { scanner } from "../scanner/client";
  import { documentStore } from "../storage";
  import { router } from "../lib/router.svelte";
  import { settings } from "../lib/settings.svelte";
  import type { FrameAnalysis, QualityIssue } from "../lib/types";
  import {
    FrameGrabber,
    captureFullResolution,
    cameraErrorMessage,
    openCamera,
    setTorch,
    stopStream,
    supportsTorch,
  } from "../camera/camera";
  import { coverTransform, mapQuad, polygonPoints, rescalePoint, toElement, type Size } from "../camera/mapping";

  interface Props {
    documentId: string | null;
    resumeCapture: boolean;
  }

  let { documentId, resumeCapture }: Props = $props();

  const ISSUE_TEXT: Record<QualityIssue, string> = {
    blurry: "Too blurry",
    glare: "Glare",
    tooDark: "Too dark",
    tooBright: "Too bright",
  };

  let video: HTMLVideoElement | undefined = $state();
  let fileInput: HTMLInputElement | undefined = $state();
  let stageWidth = $state(0);
  let stageHeight = $state(0);

  let phase = $state<"starting" | "live" | "error">("starting");

  /** Camera permission prompts can wait forever; after this long, tell the user what to do. */

  const SLOW_START_MS = 10_000;

  let slowStart = $state(false);


  $effect(() => {

    if (phase !== "starting") {

      slowStart = false;

      return;

    }

    const timer = setTimeout(() => (slowStart = true), SLOW_START_MS);

    return () => clearTimeout(timer);

  });
  let cameraError = $state<string | null>(null);
  let engineError = $state<string | null>(null);
  let analysis = $state<FrameAnalysis | null>(null);
  let frameSize = $state<Size>({ width: 0, height: 0 });
  let videoSize = $state<Size>({ width: 0, height: 0 });
  let capturing = $state(false);
  let captureError = $state<string | null>(null);
  let torchSupported = $state(false);
  let torchOn = $state(false);
  let pageCount = $state<number | null>(null);

  // Loop state; not reactive.
  let track: MediaStreamTrack | null = null;
  let loopActive = false;
  let inFlight = false;
  let frameHandle: { kind: "vfc" | "raf"; id: number } | null = null;
  const grabber = new FrameGrabber();

  const autoCapture = $derived(settings.value.autoCapture);
  const decision = $derived(analysis?.decision ?? { type: "searching" as const });

  const overlayState = $derived.by((): "idle" | "wait" | "ok" => {
    if (capturing || decision.type === "capture") return "ok";
    if (decision.type === "holdSteady") return "wait";
    return "idle";
  });

  const holdProgress = $derived(decision.type === "holdSteady" ? Math.min(Math.max(decision.progress, 0), 1) : 0);

  const statusText = $derived.by(() => {
    if (capturing || (decision.type === "capture" && autoCapture)) return "Capturing…";
    if (decision.type === "capture") return "Ready. Tap the shutter";
    if (phase === "starting") return slowStart ? "Allow camera access, or import a photo" : "Starting camera…";
    if (engineError) return "Auto-detect is off. Use the shutter button.";
    switch (decision.type) {
      case "holdSteady":
        return "Hold steady";
      case "coolingDown":
        return autoCapture ? "Turn the page or move to the next document" : "Use the shutter button";
      case "blocked":
        return ISSUE_TEXT[decision.issue];
      default:
        return "Point at a document";
    }
  });

  const overlayPoints = $derived.by(() => {
    const corners = analysis?.corners;
    if (!corners || frameSize.width === 0 || videoSize.width === 0 || stageWidth === 0) return null;
    const t = coverTransform(videoSize, { width: stageWidth, height: stageHeight });
    return polygonPoints(mapQuad(corners, (p) => toElement(rescalePoint(p, frameSize, videoSize), t)));
  });

  // Page count of the document that receives the new pages.
  $effect(() => {
    const id = documentId;
    pageCount = null;
    if (id === null) return;
    let cancelled = false;
    documentStore
      .getDocument(id)
      .then((doc) => {
        if (!cancelled) pageCount = doc?.pageIds.length ?? 0;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  // Camera and analysis loop; stopped when the screen unmounts.
  $effect(() => {
    const el = video;
    if (!el) return;
    let disposed = false;
    let stream: MediaStream | null = null;

    void (async () => {
      try {
        stream = await openCamera();
      } catch (e) {
        if (!disposed) {
          phase = "error";
          cameraError = cameraErrorMessage(e);
        }
        return;
      }
      if (disposed) {
        stopStream(stream);
        return;
      }
      track = stream.getVideoTracks()[0] ?? null;
      torchSupported = track ? supportsTorch(track) : false;
      el.srcObject = stream;
      try {
        await el.play();
      } catch {
        // Autoplay of a muted inline video is allowed; ignore interrupted play() calls.
      }
      if (disposed) return;
      phase = "live";

      try {
        const api = scanner();
        await api.init();
        // Preserve the last accepted view only after a successful camera scan.
        if (!resumeCapture) await api.resetCapture();
      } catch (e) {
        if (!disposed) engineError = e instanceof Error ? e.message : String(e);
        return;
      }
      if (disposed) return;
      loopActive = true;
      schedule(el);
    })();

    return () => {
      disposed = true;
      stopLoop(el);
      stopStream(stream);
      el.srcObject = null;
      track = null;
    };
  });

  function schedule(el: HTMLVideoElement): void {
    if (!loopActive) return;
    if (typeof el.requestVideoFrameCallback === "function") {
      frameHandle = { kind: "vfc", id: el.requestVideoFrameCallback(() => tick(el)) };
    } else {
      frameHandle = { kind: "raf", id: requestAnimationFrame(() => tick(el)) };
    }
  }

  function stopLoop(el: HTMLVideoElement): void {
    loopActive = false;
    if (frameHandle?.kind === "vfc") el.cancelVideoFrameCallback(frameHandle.id);
    else if (frameHandle?.kind === "raf") cancelAnimationFrame(frameHandle.id);
    frameHandle = null;
  }

  function tick(el: HTMLVideoElement): void {
    frameHandle = null;
    if (!loopActive) return;
    if (!inFlight && !capturing) analyze(el);
    schedule(el);
  }

  function analyze(el: HTMLVideoElement): void {
    const frame = grabber.grab(el);
    if (!frame) return;
    inFlight = true;
    const size = { width: frame.width, height: frame.height };
    const source = { width: el.videoWidth, height: el.videoHeight };
    scanner()
      .analyzeFrame(transfer(frame, [frame.rgba.buffer]))
      .then((result) => {
        if (!loopActive) return;
        frameSize = size;
        videoSize = source;
        analysis = result;
        if (loopActive && settings.value.autoCapture && result.decision.type === "capture") {
          void capture(result.corners ? "outline" : "full");
        }
      })
      .catch((e: unknown) => {
        engineError = e instanceof Error ? e.message : String(e);
        analysis = null;
      })
      .finally(() => {
        inFlight = false;
      });
  }

  async function capture(automatic?: "outline" | "full"): Promise<void> {
    const el = video;
    if (!el || capturing || phase !== "live") return;
    capturing = true;
    captureError = null;
    navigator.vibrate?.(30);
    stopLoop(el);
    try {
      const photo = await captureFullResolution(el, track);
      if (!automatic && analysis) {
        // A failure to update the preview state must not discard the photo.
        await scanner().markCaptured(performance.now()).catch(() => {});
      }
      router.navigate({
        name: "crop",
        documentId,
        photo,
        returnTo: "camera",
        captureMode: automatic ?? "manual",
      });
    } catch (e) {
      if (automatic) await scanner().resetCapture().catch(() => {});
      capturing = false;
      captureError = `Could not take the photo. ${e instanceof Error ? e.message : String(e)}`;
      loopActive = true;
      schedule(el);
    }
  }

  async function toggleTorch(): Promise<void> {
    if (!track) return;
    const next = !torchOn;
    try {
      await setTorch(track, next);
      torchOn = next;
    } catch {
      torchSupported = false;
    }
  }

  function toggleAutoCapture(): void {
    // Drop decisions made while the user was using the manual shutter.
    void scanner().resetCapture().catch(() => {});
    settings.update({ autoCapture: !settings.value.autoCapture });
  }

  function close(): void {
    if (documentId) router.navigate({ name: "document", documentId });
    else router.navigate({ name: "library" });
  }

  function done(): void {
    if (documentId) router.navigate({ name: "document", documentId });
  }

  function onImport(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) router.navigate({ name: "crop", documentId, photo: file, returnTo: "camera" });
  }
</script>

<section class="camera" aria-label="Camera">
  <div class="stage" bind:clientWidth={stageWidth} bind:clientHeight={stageHeight}>
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={video} autoplay muted playsinline disablepictureinpicture aria-hidden="true"></video>

    {#if overlayPoints}
      <svg class="overlay {overlayState}" viewBox={`0 0 ${stageWidth} ${stageHeight}`} aria-hidden="true">
        <polygon points={overlayPoints} />
      </svg>
    {/if}

    {#if phase === "error"}
      <div class="error-panel">
        <svg class="big-icon" viewBox="0 0 24 24" aria-hidden="true">
          <path d="M3 7h3l2-3h8l2 3h3v13H3zM3 3l18 18" />
        </svg>
        <p role="alert">{cameraError}</p>
        <button type="button" class="pill-button" onclick={() => fileInput?.click()}>Import a photo</button>
      </div>
    {/if}
  </div>

  <header class="top">
    <button type="button" class="icon" onclick={close} aria-label={documentId ? "Close camera, back to document" : "Close camera"}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
    </button>
    <span class="count" aria-live="polite">
      {#if pageCount !== null}
        {pageCount} {pageCount === 1 ? "page" : "pages"}
      {/if}
    </span>
    {#if torchSupported}
      <button type="button" class="icon" onclick={toggleTorch} aria-pressed={torchOn} aria-label="Flashlight">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M13 2L4 14h7l-1 8 9-12h-7z" /></svg>
      </button>
    {/if}
    {#if documentId}
      <button type="button" class="pill-button" onclick={done}>Done</button>
    {/if}
  </header>

  <div class="bottom">
    {#if phase !== "error"}
      <div class="status {overlayState}" role="status" aria-live="polite">
        <span>{statusText}</span>
        {#if overlayState === "wait"}
          <span class="progress" aria-hidden="true"><span style:transform={`scaleX(${holdProgress})`}></span></span>
        {/if}
      </div>
    {/if}
    {#if captureError}
      <p class="capture-error" role="alert">{captureError}</p>
    {/if}

    <div class="controls">
      <button type="button" class="side" onclick={() => fileInput?.click()} aria-label="Import a photo">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M4 5h16v14H4zM4 15l4-4 4 4 3-3 5 5" /><circle cx="15.5" cy="9" r="1.5" />
        </svg>
        <span>Import</span>
      </button>

      <button
        type="button"
        class="shutter"
        onclick={() => capture()}
        disabled={phase !== "live" || capturing}
        aria-label="Take photo"
      >
        <span></span>
      </button>

      <button type="button" class="side" onclick={toggleAutoCapture} aria-pressed={autoCapture} disabled={!!engineError}>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4" /><path d="M9 12l2 2 4-4" />
        </svg>
        <span>Auto {autoCapture ? "on" : "off"}</span>
      </button>
    </div>
  </div>

  <input
    bind:this={fileInput}
    class="file"
    type="file"
    accept="image/*"
    tabindex="-1"
    aria-hidden="true"
    onchange={onImport}
  />
</section>

<style>
  .camera {
    position: fixed;
    inset: 0;
    overflow: hidden;
    background: var(--camera-bg);
    color: var(--camera-text);
  }

  .stage {
    position: absolute;
    inset: 0;
  }

  video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .overlay {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .overlay polygon {
    fill: color-mix(in srgb, var(--overlay-idle) 12%, transparent);
    stroke: var(--overlay-idle);
    stroke-width: 3;
    stroke-linejoin: round;
    stroke-dasharray: 10 8;
    transition:
      stroke 150ms ease,
      fill 150ms ease;
  }

  .overlay.wait polygon {
    fill: color-mix(in srgb, var(--overlay-wait) 18%, transparent);
    stroke: var(--overlay-wait);
    stroke-dasharray: none;
  }

  .overlay.ok polygon {
    fill: color-mix(in srgb, var(--overlay-ok) 22%, transparent);
    stroke: var(--overlay-ok);
    stroke-dasharray: none;
  }

  .top {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: calc(env(safe-area-inset-top) + var(--space-2)) calc(env(safe-area-inset-right) + var(--space-3))
      var(--space-2) calc(env(safe-area-inset-left) + var(--space-3));
    background: linear-gradient(color-mix(in srgb, var(--camera-bg) 70%, transparent), transparent);
  }

  .count {
    flex: 1;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .bottom {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: grid;
    justify-items: center;
    gap: var(--space-3);
    padding: var(--space-4) calc(env(safe-area-inset-right) + var(--space-4))
      calc(env(safe-area-inset-bottom) + var(--space-5)) calc(env(safe-area-inset-left) + var(--space-4));
    background: linear-gradient(transparent, color-mix(in srgb, var(--camera-bg) 80%, transparent));
  }

  .status {
    display: grid;
    gap: var(--space-1);
    justify-items: center;
    min-height: var(--tap);
    align-content: center;
    padding: var(--space-2) var(--space-4);
    border-radius: 999px;
    background: color-mix(in srgb, var(--camera-bg) 70%, transparent);
    font-weight: 600;
  }

  .status.wait {
    color: var(--overlay-wait);
  }

  .status.ok {
    color: var(--overlay-ok);
  }

  .progress {
    display: block;
    width: 96px;
    height: 4px;
    border-radius: 2px;
    overflow: hidden;
    background: color-mix(in srgb, var(--overlay-wait) 30%, transparent);
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--overlay-wait);
    transform-origin: left;
    transition: transform 100ms linear;
  }

  .capture-error {
    margin: 0;
    color: var(--danger);
    text-align: center;
  }

  .controls {
    width: 100%;
    max-width: 420px;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    justify-items: center;
  }

  button {
    border: 0;
    color: inherit;
    cursor: pointer;
    font: inherit;
  }

  button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  button:focus-visible {
    outline: 2px solid var(--camera-text);
    outline-offset: 3px;
  }

  .icon {
    width: var(--tap);
    height: var(--tap);
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: color-mix(in srgb, var(--camera-bg) 50%, transparent);
  }

  .icon[aria-pressed="true"] {
    background: var(--overlay-wait);
    color: var(--camera-bg);
  }

  .pill-button {
    min-height: var(--tap);
    padding: 0 var(--space-4);
    border-radius: 999px;
    background: var(--camera-text);
    color: var(--camera-bg);
    font-weight: 600;
  }

  .side {
    min-width: 72px;
    min-height: var(--tap);
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius);
    background: transparent;
    font-size: 0.8rem;
  }

  .side[aria-pressed="true"] {
    color: var(--overlay-ok);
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

  .shutter {
    width: 76px;
    height: 76px;
    padding: 0;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: transparent;
    border: 4px solid var(--camera-text);
  }

  .shutter span {
    width: 60px;
    height: 60px;
    border-radius: 50%;
    background: var(--camera-text);
    transition: transform 100ms ease;
  }

  .shutter:active:not(:disabled) span {
    transform: scale(0.9);
  }

  .error-panel {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--space-4);
    padding: var(--space-6) var(--space-5);
    text-align: center;
  }

  .error-panel p {
    margin: 0;
    max-width: 32ch;
  }

  .big-icon {
    width: 48px;
    height: 48px;
    opacity: 0.7;
  }

  .file {
    display: none;
  }
</style>
