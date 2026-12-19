<script lang="ts">
  import { formatBytes } from "../lib/format";

  interface Props {
    /** The shared photos; the dialog is open while the list is not empty. */
    files: readonly File[];
    onImport: () => void;
    onCancel: () => void;
  }

  let { files, onImport, onCancel }: Props = $props();

  /** Most photos that the dialog shows. */
  const PREVIEWS = 4;
  /** Time before Import works, so that a double click that opened the dialog cannot confirm it. */
  const ARM_DELAY_MS = 500;

  let dialog = $state<HTMLDialogElement>();
  let cancelButton = $state<HTMLButtonElement>();
  let armed = $state(false);
  let previews = $state<{ url: string; key: number }[]>([]);
  /** Set when the user answered, so that the `close` event does not answer again. */
  let answered = false;

  const open = $derived(files.length > 0);
  const title = $derived(
    files.length === 1 ? "Import 1 shared photo?" : `Import ${files.length} shared photos?`,
  );
  const totalSize = $derived(formatBytes(files.reduce((sum, file) => sum + file.size, 0)));
  const more = $derived(files.length - Math.min(files.length, PREVIEWS));

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      answered = false;
      dialog.showModal();
      cancelButton?.focus();
    } else if (!open && dialog.open) {
      answered = true;
      dialog.close();
    }
  });

  $effect(() => {
    if (!open) return;
    armed = false;
    const timer = setTimeout(() => (armed = true), ARM_DELAY_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const urls = files.slice(0, PREVIEWS).map((file, key) => ({ url: URL.createObjectURL(file), key }));
    previews = urls;
    return () => {
      for (const { url } of urls) URL.revokeObjectURL(url);
    };
  });

  function answer(confirmed: boolean): void {
    if (answered) return;
    answered = true;
    if (confirmed) onImport();
    else onCancel();
  }

  /** Keeps Tab on the dialog's enabled buttons. */
  function trapFocus(event: KeyboardEvent): void {
    if (event.key !== "Tab" || !dialog) return;
    const buttons = Array.from(dialog.querySelectorAll<HTMLButtonElement>("button:not(:disabled)"));
    const first = buttons[0];
    const last = buttons.at(-1);
    if (!first || !last) return;
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="share-import-title"
  aria-describedby="share-import-text"
  onkeydown={trapFocus}
  oncancel={(event) => {
    event.preventDefault();
    answer(false);
  }}
  onclose={() => answer(false)}
>
  <h2 id="share-import-title">{title}</h2>
  <p id="share-import-text">
    Another app or website sent these photos to fastscan. Import them only if you shared them.
  </p>
  <ul class="previews" aria-label="Shared photos">
    {#each previews as preview (preview.key)}
      <li><img src={preview.url} alt={`Shared photo ${preview.key + 1}`} /></li>
    {/each}
  </ul>
  <p class="meta">
    {#if more > 0}{more} more not shown. {/if}Total size: {totalSize}
  </p>
  <div class="buttons">
    <button bind:this={cancelButton} type="button" class="btn" onclick={() => answer(false)}>Cancel</button>
    <button type="button" class="btn btn-primary" disabled={!armed} onclick={() => answer(true)}>
      Import
    </button>
  </div>
</dialog>

<style>
  dialog {
    width: min(400px, calc(100vw - 2 * var(--space-4)));
    padding: var(--space-5);
    border: 0;
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }

  @media (prefers-reduced-motion: no-preference) {
    dialog[open] {
      animation: appear 150ms ease-out;
    }
  }

  @keyframes appear {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }

  h2 {
    margin: 0 0 var(--space-2);
    font-size: 1.1rem;
  }

  p {
    margin: 0 0 var(--space-4);
    color: var(--text-muted);
  }

  .previews {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: var(--space-2);
    margin: 0 0 var(--space-3);
    padding: 0;
    list-style: none;
  }

  .previews img {
    display: block;
    width: 100%;
    aspect-ratio: 1;
    object-fit: cover;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  .meta {
    font-size: 0.9rem;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
