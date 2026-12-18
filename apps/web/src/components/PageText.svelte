<script lang="ts">
  // Recognized text of one page (spec section 14.1, OCR viewer): the lines, copy, language and
  // confidence, and the recognition state. Focusing or pointing at a line sets `activeLine`,
  // which the page image highlights.
  import { OCR_LANGUAGE_LABELS, formatConfidence, ocrLines } from "../lib/ocr-text";
  import type { PageRecord } from "../lib/types";
  import type { OcrJobState } from "../ocr/queue";
  import Icon from "./Icon.svelte";

  interface Props {
    page: PageRecord;
    /** State of the page's recognition job. */
    job: OcrJobState | undefined;
    /** Null while unknown. */
    modelsReady: boolean | null;
    /** Index into the page's lines, or null. */
    activeLine: number | null;
    onRecognize: () => void;
    onOpenSettings: () => void;
  }

  let {
    page,
    job,
    modelsReady,
    activeLine = $bindable(),
    onRecognize,
    onOpenSettings,
  }: Props = $props();

  const lines = $derived(page.ocr ? ocrLines(page.ocr) : []);
  const confidence = $derived(page.ocr ? formatConfidence(page.ocr.confidence) : null);
  const language = $derived(page.ocr?.language ? OCR_LANGUAGE_LABELS[page.ocr.language] : null);
  const working = $derived(job?.state === "queued" || job?.state === "running");

  let copyMessage = $state("");
  let lineElements = $state<HTMLElement[]>([]);
  /** The line that Tab reaches; arrow keys move it. */
  let focusIndex = $state(0);

  $effect(() => {
    // A new page or new text starts at the first line.
    void page.id;
    void page.ocr;
    focusIndex = 0;
    copyMessage = "";
    activeLine = null;
  });

  async function copy(): Promise<void> {
    if (!page.ocr) return;
    try {
      await navigator.clipboard.writeText(page.ocr.text);
      copyMessage = "Text copied.";
    } catch {
      copyMessage = "Could not copy. Select the text and copy it.";
    }
  }

  function onLineKey(event: KeyboardEvent, index: number): void {
    let next = index;
    if (event.key === "ArrowDown") next = Math.min(index + 1, lines.length - 1);
    else if (event.key === "ArrowUp") next = Math.max(index - 1, 0);
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = lines.length - 1;
    else return;
    event.preventDefault();
    // The viewer moves between pages with the arrow keys; the lines keep them.
    event.stopPropagation();
    focusIndex = next;
    lineElements[next]?.focus();
  }
</script>

<section class="page-text" aria-labelledby="page-text-heading">
  <div class="head">
    <h2 id="page-text-heading">Recognized text</h2>
    {#if page.ocr && (language || confidence)}
      <p class="meta">
        {#if language}<span>Language: {language}</span>{/if}
        {#if confidence}<span>Confidence: {confidence}</span>{/if}
      </p>
    {/if}
  </div>

  {#if working}
    <p class="state" role="status">
      <span class="spinner" aria-hidden="true"></span>
      Recognizing text…
    </p>
  {:else if job?.state === "failed"}
    <div class="state error" role="alert">
      <p>Text recognition failed: {job.message}</p>
      <button type="button" class="btn" onclick={onRecognize}>Try again</button>
    </div>
  {:else if !page.ocr}
    {#if modelsReady === false}
      <div class="state">
        <p>Text recognition needs the models. Download them in Settings.</p>
        <button type="button" class="btn" onclick={onOpenSettings}>Open Settings</button>
      </div>
    {:else}
      <div class="state">
        <p>No text recognized yet.</p>
        <button type="button" class="btn" disabled={modelsReady !== true} onclick={onRecognize}>
          <Icon name="text" size={20} />
          <span>Recognize text</span>
        </button>
      </div>
    {/if}
  {:else if lines.length === 0}
    <div class="state">
      <p>No text found on this page.</p>
    </div>
  {/if}

  {#if page.ocr && lines.length > 0}
    <!-- A listbox: one Tab stop, arrow keys move between lines, the selected line is highlighted. -->
    <ul class="lines" role="listbox" aria-label="Text lines">
      {#each lines as line, index (index)}
        <li
          bind:this={lineElements[index]}
          role="option"
          aria-selected={activeLine === index}
          class:block-start={line.blockStart}
          class:active={activeLine === index}
          tabindex={index === focusIndex ? 0 : -1}
          onfocus={() => {
            focusIndex = index;
            activeLine = index;
          }}
          onblur={() => {
            if (activeLine === index) activeLine = null;
          }}
          onpointerenter={() => (activeLine = index)}
          onpointerleave={() => {
            if (activeLine === index && document.activeElement !== lineElements[index]) activeLine = null;
          }}
          onkeydown={(event) => onLineKey(event, index)}
        >
          {line.text}
        </li>
      {/each}
    </ul>
  {/if}

  {#if page.ocr && !working}
    <div class="buttons">
      {#if lines.length > 0}
        <button type="button" class="btn" onclick={() => void copy()}>
          <Icon name="copy" size={20} />
          <span>Copy text</span>
        </button>
      {/if}
      <button type="button" class="btn" disabled={modelsReady !== true} onclick={onRecognize}>
        <Icon name="text" size={20} />
        <span>Recognize again</span>
      </button>
    </div>
    {#if modelsReady === false}
      <p class="hint">
        To recognize the text again, download the models in
        <button type="button" class="link" onclick={onOpenSettings}>Settings</button>.
      </p>
    {/if}
  {/if}
  <p class="copy-status" role="status">{copyMessage}</p>
</section>

<style>
  .page-text {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-height: 0;
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    overflow: auto;
  }

  .head h2 {
    margin: 0;
    font-size: 1rem;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-3);
    margin: var(--space-1) 0 0;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .state p {
    margin: 0 0 var(--space-2);
  }

  .state.error p {
    color: var(--danger);
  }

  .state[role="status"] {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
    color: var(--text-muted);
  }

  .spinner {
    width: 16px;
    height: 16px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .lines {
    margin: 0;
    padding: 0;
    list-style: none;
    user-select: text;
    line-height: 1.5;
  }

  .lines li {
    padding: 2px var(--space-2);
    border-radius: var(--radius-sm);
    overflow-wrap: anywhere;
    cursor: text;
  }

  .lines li.block-start {
    margin-top: var(--space-3);
  }

  .lines li.active {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .lines li:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .hint {
    margin: 0;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .copy-status {
    margin: 0;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .copy-status:empty {
    display: none;
  }
</style>
