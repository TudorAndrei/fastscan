<script lang="ts">
  // The page before and after the adjustments, side by side.
  import type { LivePreview } from "../editor/live-preview.svelte";

  interface Props {
    comparison: LivePreview;
  }

  let { comparison }: Props = $props();
</script>

<div class="compare" aria-busy={comparison.updating}>
  <figure>
    {#if comparison.beforeUrl}
      <img src={comparison.beforeUrl} alt="Page before adjustments" />
    {/if}
    <figcaption>Before</figcaption>
  </figure>
  <figure class:updating={comparison.updating}>
    {#if comparison.afterUrl}
      <img src={comparison.afterUrl} alt="Page after adjustments" />
    {/if}
    <figcaption>After</figcaption>
  </figure>
</div>

<style>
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
</style>
