<script lang="ts">
  import type { Snippet } from "svelte";
  import IconButton from "./IconButton.svelte";

  interface Props {
    title?: string;
    onBack?: () => void;
    /** Replaces the plain title, e.g. with an editable input. */
    heading?: Snippet;
    actions?: Snippet;
  }

  let { title = "", onBack, heading, actions }: Props = $props();
</script>

<header class="top-bar">
  {#if onBack}
    <IconButton icon="back" label="Back" onclick={onBack} />
  {/if}
  <div class="heading">
    {#if heading}
      {@render heading()}
    {:else}
      <h1>{title}</h1>
    {/if}
  </div>
  {#if actions}
    <div class="actions">{@render actions()}</div>
  {/if}
</header>

<style>
  .top-bar {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-height: calc(56px + env(safe-area-inset-top));
    padding: env(safe-area-inset-top) calc(var(--space-2) + env(safe-area-inset-right)) 0
      calc(var(--space-2) + env(safe-area-inset-left));
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }

  .heading {
    flex: 1;
    min-width: 0;
    padding-inline: var(--space-2);
  }

  h1 {
    margin: 0;
    font-size: 1.2rem;
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
</style>
