<script lang="ts">
  // Full-text search results: each document with its matching title, tags and page snippets.
  import type { SearchHit } from "../storage";
  import PageThumb from "./PageThumb.svelte";

  interface Props {
    hits: SearchHit[];
    thumbs: Record<string, string | null>;
    onOpen: (documentId: string, pageId?: string) => void;
  }

  let { hits, thumbs, onOpen }: Props = $props();
</script>

<ul class="results" aria-label="Search results">
  {#each hits as hit (hit.document.id)}
    <li class="result">
      <button type="button" class="result-head" onclick={() => onOpen(hit.document.id)}>
        <span class="thumb"><PageThumb path={thumbs[hit.document.id] ?? null} alt="" /></span>
        <span class="body">
          <span class="title">
            {#if hit.title}
              {hit.title.before}<mark>{hit.title.match}</mark>{hit.title.after}
            {:else}
              {hit.document.title}
            {/if}
          </span>
          {#if hit.tags.length > 0}
            <span class="meta">Tags: {hit.tags.join(", ")}</span>
          {/if}
          {#if hit.pages.length > 0}
            <span class="meta">
              {hit.pages.length === 1 ? "Text found on 1 page" : `Text found on ${hit.pages.length} pages`}
            </span>
          {/if}
        </span>
      </button>
      {#if hit.pages.length > 0}
        <ul class="pages" aria-label={`Pages of ${hit.document.title} with the text`}>
          {#each hit.pages as page (page.pageId)}
            <li>
              <button type="button" class="page-hit" onclick={() => onOpen(hit.document.id, page.pageId)}>
                <span class="page-number">Page {page.position + 1}</span>
                <span class="snippet">
                  {page.snippet.before}<mark>{page.snippet.match}</mark>{page.snippet.after}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </li>
  {/each}
</ul>

<style>
  .results {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .result {
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
    overflow: hidden;
  }

  .result-head,
  .page-hit {
    display: flex;
    gap: var(--space-3);
    width: 100%;
    min-height: var(--tap);
    padding: var(--space-2) var(--space-3);
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .result-head:hover,
  .page-hit:hover {
    background: var(--surface-2);
  }

  .result-head:focus-visible,
  .page-hit:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .thumb {
    flex: 0 0 48px;
    height: 64px;
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .title {
    font-weight: 650;
    overflow-wrap: anywhere;
  }

  .meta,
  .page-number {
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .pages {
    margin: 0;
    padding: 0 0 var(--space-1);
    list-style: none;
    border-top: 1px solid var(--border);
  }

  .page-hit {
    flex-direction: column;
    gap: 2px;
  }

  .snippet {
    overflow-wrap: anywhere;
  }

  mark {
    border-radius: 2px;
    background: color-mix(in srgb, var(--warning) 35%, transparent);
    color: inherit;
  }
</style>
