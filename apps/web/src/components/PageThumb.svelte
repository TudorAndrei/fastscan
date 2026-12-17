<script lang="ts">
  import { documentStore } from "../storage";
  import Icon from "./Icon.svelte";

  interface Props {
    /** Storage path of the image, or null for a placeholder. */
    path: string | null;
    alt: string;
    /** "contain" for full pages, "cover" for small previews. */
    fit?: "contain" | "cover";
  }

  let { path, alt, fit = "cover" }: Props = $props();

  let url = $state<string | null>(null);
  let failed = $state(false);

  $effect(() => {
    const current = path;
    let objectUrl: string | null = null;
    let cancelled = false;
    url = null;
    failed = false;
    if (current) {
      documentStore
        .readBlob(current)
        .then((blob) => {
          if (cancelled) return;
          objectUrl = URL.createObjectURL(blob);
          url = objectUrl;
        })
        .catch((error: unknown) => {
          if (cancelled) return;
          console.warn("Could not read image", current, error);
          failed = true;
        });
    }
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  });
</script>

<div class="thumb" class:contain={fit === "contain"}>
  {#if url}
    <img src={url} {alt} draggable="false" />
  {:else}
    <span class="placeholder" class:failed aria-label={failed ? "Image not available" : alt}>
      <Icon name="document" size={32} />
    </span>
  {/if}
</div>

<style>
  .thumb {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    background: var(--surface-2);
  }

  .thumb.contain {
    background: transparent;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .contain img {
    object-fit: contain;
  }

  .placeholder {
    color: var(--text-muted);
    opacity: 0.6;
  }

  .placeholder.failed {
    color: var(--danger);
  }
</style>
