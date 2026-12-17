<script lang="ts">
  // Highlights one recognized line and its words over the page image. The SVG uses the page's
  // pixel size as its view box and the same "contain" fit as the image, so the boxes (in
  // processed-page pixels) line up with the image at any size.
  import { drawable, type DisplayLine } from "../lib/ocr-text";

  interface Props {
    width: number;
    height: number;
    line: DisplayLine | undefined;
  }

  let { width, height, line }: Props = $props();
</script>

{#if line && width > 0 && height > 0}
  <svg
    class="overlay"
    viewBox={`0 0 ${width} ${height}`}
    preserveAspectRatio="xMidYMid meet"
    aria-hidden="true"
    focusable="false"
    data-testid="text-highlight"
  >
    {#if drawable(line.bounds)}
      <rect
        class="line"
        x={line.bounds.x}
        y={line.bounds.y}
        width={line.bounds.width}
        height={line.bounds.height}
      />
    {/if}
    {#each line.words as word, index (index)}
      {#if drawable(word.bounds)}
        <rect
          class="word"
          x={word.bounds.x}
          y={word.bounds.y}
          width={word.bounds.width}
          height={word.bounds.height}
        />
      {/if}
    {/each}
  </svg>
{/if}

<style>
  .overlay {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .line {
    fill: rgb(250 204 21 / 0.25);
    stroke: #facc15;
    stroke-width: 2px;
    vector-effect: non-scaling-stroke;
  }

  .word {
    fill: none;
    stroke: #2563eb;
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }
</style>
