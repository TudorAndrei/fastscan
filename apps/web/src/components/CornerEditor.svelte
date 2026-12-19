<script lang="ts">
  import type { Point, Quadrilateral } from "../lib/types";
  import {
    CORNER_KEYS,
    clampPoint,
    containTransform,
    fromElement,
    isConvexQuad,
    mapQuad,
    polygonPoints,
    toElement,
    type CornerKey,
  } from "../camera/mapping";

  interface Props {
    /** Image URL (object URL of the photo). */
    src: string;
    /** Image size in pixels, after EXIF orientation. */
    imageWidth: number;
    imageHeight: number;
    /** Corners in image pixels. */
    corners: Quadrilateral;
    otherPage?: Quadrilateral | null;
  }

  let { src, imageWidth, imageHeight, otherPage, corners = $bindable() }: Props = $props();
  const uid = $props.id();
  const hintId = `${uid}-hint`;

  const LABELS: Record<CornerKey, string> = {
    topLeft: "Top-left corner",
    topRight: "Top-right corner",
    bottomRight: "Bottom-right corner",
    bottomLeft: "Bottom-left corner",
  };
  const LOUPE_SIZE = 120;
  const LOUPE_ZOOM = 2.5;

  let width = $state(0);
  let height = $state(0);
  let stage: HTMLDivElement | undefined = $state();

  let active = $state<CornerKey | null>(null);
  let pointerId: number | null = null;
  let grabOffset: Point = { x: 0, y: 0 };

  const imageSize = $derived({ width: imageWidth, height: imageHeight });
  const transform = $derived(containTransform(imageSize, { width, height }));
  const screenCorners = $derived(mapQuad(corners, (p) => toElement(p, transform)));
  const valid = $derived(isConvexQuad(corners));

  const loupe = $derived.by(() => {
    if (!active) return null;
    const p = screenCorners[active];
    // Show the loupe in the top corner away from the finger.
    const left = p.x < width / 2 ? width - LOUPE_SIZE - 12 : 12;
    const bgWidth = imageWidth * transform.scale * LOUPE_ZOOM;
    const bgHeight = imageHeight * transform.scale * LOUPE_ZOOM;
    const imgX = (p.x - transform.offsetX) * LOUPE_ZOOM;
    const imgY = (p.y - transform.offsetY) * LOUPE_ZOOM;
    return {
      left,
      size: `${bgWidth}px ${bgHeight}px`,
      position: `${LOUPE_SIZE / 2 - imgX}px ${LOUPE_SIZE / 2 - imgY}px`,
    };
  });

  function setCorner(key: CornerKey, p: Point): void {
    corners = { ...corners, [key]: clampPoint(p, imageSize) };
  }

  function localPoint(event: PointerEvent): Point {
    const rect = stage?.getBoundingClientRect();
    return { x: event.clientX - (rect?.left ?? 0), y: event.clientY - (rect?.top ?? 0) };
  }

  function onPointerDown(key: CornerKey, event: PointerEvent): void {
    if (pointerId !== null || transform.scale <= 0) return;
    event.preventDefault();
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    target.focus({ preventScroll: true });
    pointerId = event.pointerId;
    active = key;
    const p = localPoint(event);
    const c = screenCorners[key];
    grabOffset = { x: c.x - p.x, y: c.y - p.y };
  }

  function onPointerMove(key: CornerKey, event: PointerEvent): void {
    if (event.pointerId !== pointerId || active !== key) return;
    const p = localPoint(event);
    setCorner(key, fromElement({ x: p.x + grabOffset.x, y: p.y + grabOffset.y }, transform));
  }

  function onPointerEnd(event: PointerEvent): void {
    if (event.pointerId !== pointerId) return;
    pointerId = null;
    active = null;
  }

  function onKeyDown(key: CornerKey, event: KeyboardEvent): void {
    const step = (event.shiftKey ? 10 : 1) / (transform.scale || 1);
    let dx = 0;
    let dy = 0;
    if (event.key === "ArrowLeft") dx = -step;
    else if (event.key === "ArrowRight") dx = step;
    else if (event.key === "ArrowUp") dy = -step;
    else if (event.key === "ArrowDown") dy = step;
    else return;
    event.preventDefault();
    const c = corners[key];
    setCorner(key, { x: c.x + dx, y: c.y + dy });
  }
</script>

<div class="stage" bind:this={stage} bind:clientWidth={width} bind:clientHeight={height}>
  <img {src} alt="Document to crop" draggable="false" />

  {#if width > 0 && height > 0}
    <svg class="edges" class:invalid={!valid} viewBox={`0 0 ${width} ${height}`} aria-hidden="true">
      {#if otherPage}
        <polygon class="other" points={polygonPoints(mapQuad(otherPage, (p) => toElement(p, transform)))} />
      {/if}
      <polygon class="shade" points={polygonPoints(screenCorners)} />
      <polygon class="line" points={polygonPoints(screenCorners)} />
    </svg>

    {#each CORNER_KEYS as key (key)}
      {@const p = screenCorners[key]}
      <button
        type="button"
        class="handle"
        class:active={active === key}
        class:invalid={!valid}
        style:left={`${p.x}px`}
        style:top={`${p.y}px`}
        aria-label={LABELS[key]}
        aria-describedby={hintId}
        onpointerdown={(e) => onPointerDown(key, e)}
        onpointermove={(e) => onPointerMove(key, e)}
        onpointerup={onPointerEnd}
        onpointercancel={onPointerEnd}
        onlostpointercapture={onPointerEnd}
        onkeydown={(e) => onKeyDown(key, e)}
      >
        <span class="dot"></span>
      </button>
    {/each}

    {#if loupe}
      <div
        class="loupe"
        aria-hidden="true"
        style:left={`${loupe.left}px`}
        style:width={`${LOUPE_SIZE}px`}
        style:height={`${LOUPE_SIZE}px`}
        style:background-image={`url("${src}")`}
        style:background-size={loupe.size}
        style:background-position={loupe.position}
      >
        <span class="crosshair"></span>
      </div>
    {/if}
  {/if}

  <p id={hintId} class="visually-hidden">
    Drag the corner, or use the arrow keys. Hold Shift to move faster.
  </p>
</div>

<style>
  .stage {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }

  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    pointer-events: none;
  }

  .edges {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: visible;
  }

  .other {
    fill: none;
    stroke: white;
    stroke-dasharray: 6 4;
    stroke-width: 2;
    filter: drop-shadow(0 1px 2px black);
  }

  .shade {
    fill: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .invalid .shade {
    fill: color-mix(in srgb, var(--danger) 18%, transparent);
  }

  .invalid .line {
    stroke: var(--danger);
  }

  .handle {
    position: absolute;
    width: var(--tap);
    height: var(--tap);
    margin: calc(var(--tap) / -2) 0 0 calc(var(--tap) / -2);
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    display: grid;
    place-items: center;
    cursor: grab;
    touch-action: none;
  }

  .handle.active {
    cursor: grabbing;
  }

  .dot {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--camera-bg) 35%, transparent);
    border: 3px solid var(--accent);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--camera-bg) 60%, transparent);
    transition: transform 120ms ease;
  }

  .handle.invalid .dot {
    border-color: var(--danger);
  }

  .handle.active .dot {
    transform: scale(1.25);
  }

  .handle:focus-visible {
    outline: 2px solid var(--camera-text);
    outline-offset: 0;
  }

  .loupe {
    position: absolute;
    top: 12px;
    border-radius: 50%;
    border: 3px solid var(--camera-text);
    background-color: var(--camera-bg);
    background-repeat: no-repeat;
    box-shadow: var(--shadow);
    pointer-events: none;
    overflow: hidden;
  }

  .crosshair::before,
  .crosshair::after {
    content: "";
    position: absolute;
    background: var(--accent);
  }

  .crosshair::before {
    left: 50%;
    top: 30%;
    bottom: 30%;
    width: 2px;
    margin-left: -1px;
  }

  .crosshair::after {
    top: 50%;
    left: 30%;
    right: 30%;
    height: 2px;
    margin-top: -1px;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
    border: 0;
  }
</style>
