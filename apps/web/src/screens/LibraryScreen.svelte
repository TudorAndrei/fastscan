<script lang="ts">
  import { defaultEnhancement } from "../lib/enhancement";
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import IconButton from "../components/IconButton.svelte";
  import PageThumb from "../components/PageThumb.svelte";
  import TopBar from "../components/TopBar.svelte";
  import { defaultTitle, formatBytes } from "../lib/format";
  import { onLaunchFiles, takeSharedFiles } from "../lib/incoming";
  import { router } from "../lib/router.svelte";
  import { settings } from "../lib/settings.svelte";
  import type {
    DocumentRecord,
    LoadedPhoto,
    PageProcessOptions,
    ProcessedPage,
    Quadrilateral,
    StorageEstimate,
  } from "../lib/types";
  import { recognizeLater } from "../ocr";
  import { scanner } from "../scanner/client";
  import { documentStore } from "../storage";

  let documents = $state<DocumentRecord[]>([]);
  let thumbs = $state<Record<string, string | null>>({});
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let query = $state("");
  let estimate = $state<StorageEstimate | null>(null);

  let importing = $state<{ current: number; total: number } | null>(null);
  let importErrors = $state<string[]>([]);
  let importedDocumentId = $state<string | null>(null);

  let fileInput = $state<HTMLInputElement>();

  const filtered = $derived.by(() => {
    const needle = query.trim().toLocaleLowerCase();
    const sorted = [...documents].sort((a, b) => b.updatedAt.getTime() - a.updatedAt.getTime());
    return needle ? sorted.filter((doc) => doc.title.toLocaleLowerCase().includes(needle)) : sorted;
  });

  function message(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  async function load(): Promise<void> {
    try {
      documents = await documentStore.listDocuments();
      loadError = null;
    } catch (error) {
      loadError = `Could not open your documents: ${message(error)}`;
    } finally {
      loading = false;
    }
    void loadThumbs(documents);
    void loadEstimate();
  }

  async function loadThumbs(docs: DocumentRecord[]): Promise<void> {
    for (const doc of docs) {
      if (doc.id in thumbs) continue;
      try {
        const pages = await documentStore.getPages(doc.id);
        thumbs[doc.id] = pages[0]?.thumbnailPath ?? null;
      } catch {
        thumbs[doc.id] = null;
      }
    }
  }

  async function loadEstimate(): Promise<void> {
    try {
      estimate = await documentStore.estimate();
    } catch {
      estimate = null;
    }
  }

  onMount(() => {
    void load();
    // Photos shared from another app, or opened with fastscan from the file manager.
    takeSharedFiles()
      .then((files) => importFiles(files))
      .catch((error: unknown) => {
        importErrors = [`Could not read the shared photos: ${message(error)}`];
      });
    onLaunchFiles((files) => void importFiles(files));
  });

  const dayFormat = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });
  const yearFormat = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
  const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });

  function shortDate(date: Date): string {
    if (Number.isNaN(date.getTime())) return "";
    const now = new Date();
    const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const time = date.getTime();
    if (time >= startOfToday) return `Today, ${timeFormat.format(date)}`;
    if (time >= startOfToday - 86_400_000) return `Yesterday, ${timeFormat.format(date)}`;
    return date.getFullYear() === now.getFullYear() ? dayFormat.format(date) : yearFormat.format(date);
  }

  function pageCount(doc: DocumentRecord): string {
    const n = doc.pageIds.length;
    return n === 1 ? "1 page" : `${n} pages`;
  }

  function fullFrame(photo: LoadedPhoto): Quadrilateral {
    const right = Math.max(0, photo.width - 1);
    const bottom = Math.max(0, photo.height - 1);
    return {
      topLeft: { x: 0, y: 0 },
      topRight: { x: right, y: 0 },
      bottomRight: { x: right, y: bottom },
      bottomLeft: { x: 0, y: bottom },
    };
  }

  function options(corners: Quadrilateral | null): PageProcessOptions {
    return {
      corners,
      aspect: { type: "auto" },
      rotation: "none",
      enhancement: defaultEnhancement(settings.value.defaultMode),
      jpegQuality: settings.value.jpegQuality,
    };
  }

  async function processFile(file: File): Promise<ProcessedPage> {
    const api = scanner();
    const photo = await api.loadPhoto(new Uint8Array(await file.arrayBuffer()));
    try {
      try {
        return await api.processPage(photo.photoId, options(null));
      } catch (error) {
        if (!/document not found/i.test(message(error))) throw error;
        const fallback = photo.candidates[0]?.corners ?? fullFrame(photo);
        return await api.processPage(photo.photoId, options(fallback));
      }
    } finally {
      api.releasePhoto(photo.photoId).catch(() => {});
    }
  }

  function jpeg(bytes: Uint8Array): Blob {
    return new Blob([bytes as Uint8Array<ArrayBuffer>], { type: "image/jpeg" });
  }

  async function importFiles(files: File[]): Promise<void> {
    if (files.length === 0) return;
    importErrors = [];
    importedDocumentId = null;
    let documentId: string | null = null;
    for (const [index, file] of files.entries()) {
      importing = { current: index + 1, total: files.length };
      try {
        const page = await processFile(file);
        if (!documentId) documentId = (await documentStore.createDocument(defaultTitle())).id;
        const record = await documentStore.addPage(documentId, {
          original: file,
          processed: jpeg(page.processed),
          thumbnail: jpeg(page.thumbnail),
          width: page.width,
          height: page.height,
          corners: page.corners,
          rotation: page.rotation,
          enhancement: page.enhancement,
          engineVersion: page.engineVersion,
        });
        recognizeLater(record);
      } catch (error) {
        importErrors = [...importErrors, `${file.name}: ${message(error)}`];
      }
    }
    importing = null;
    if (documentId && importErrors.length === 0) {
      router.navigate({ name: "document", documentId });
      return;
    }
    importedDocumentId = documentId;
    void load();
  }

  function onFilesChosen(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const files = Array.from(input.files ?? []);
    input.value = "";
    void importFiles(files);
  }
</script>

<div class="screen">
  <TopBar title="fastscan">
    {#snippet actions()}
      <IconButton icon="settings" label="Settings" onclick={() => router.navigate({ name: "settings" })} />
    {/snippet}
  </TopBar>

  <main>
    <div class="toolbar">
      <label class="search">
        <span class="sr-only">Search documents</span>
        <Icon name="search" size={20} />
        <input type="search" placeholder="Search documents" bind:value={query} autocomplete="off" />
      </label>
      <button type="button" class="btn" disabled={importing !== null} onclick={() => fileInput?.click()}>
        <Icon name="image" size={20} />
        <span>Import photos</span>
      </button>
      <input
        bind:this={fileInput}
        class="sr-only"
        type="file"
        accept="image/*"
        multiple
        tabindex="-1"
        aria-hidden="true"
        onchange={onFilesChosen}
      />
    </div>

    {#if importing}
      <p class="notice" role="status">
        <span class="spinner" aria-hidden="true"></span>
        Importing {importing.current} of {importing.total}…
      </p>
    {/if}

    {#if importErrors.length > 0}
      <div class="notice error" role="alert">
        <p><strong>Some photos could not be imported.</strong></p>
        <ul>
          {#each importErrors as error, i (i)}
            <li>{error}</li>
          {/each}
        </ul>
        <div class="notice-actions">
          {#if importedDocumentId}
            {@const id = importedDocumentId}
            <button type="button" class="btn btn-primary" onclick={() => router.navigate({ name: "document", documentId: id })}>
              Open document
            </button>
          {/if}
          <button type="button" class="btn" onclick={() => (importErrors = [])}>Dismiss</button>
        </div>
      </div>
    {/if}

    {#if loadError}
      <p class="notice error" role="alert">{loadError}</p>
    {:else if loading}
      <p class="muted">Loading…</p>
    {:else if documents.length === 0}
      <div class="empty">
        <div class="empty-icon"><Icon name="document" size={48} /></div>
        <h2>No documents yet</h2>
        <p>Scan a page with your camera or import photos. Everything stays on this device.</p>
        <button type="button" class="btn btn-primary" onclick={() => router.navigate({ name: "camera", documentId: null })}>
          <Icon name="camera" size={20} />
          <span>Scan your first document</span>
        </button>
      </div>
    {:else if filtered.length === 0}
      <p class="muted">No documents match “{query.trim()}”.</p>
    {:else}
      <ul class="grid" aria-label="Documents">
        {#each filtered as doc (doc.id)}
          <li>
            <button
              type="button"
              class="card"
              onclick={() => router.navigate({ name: "document", documentId: doc.id })}
            >
              <span class="card-thumb">
                <PageThumb path={thumbs[doc.id] ?? null} alt="" />
              </span>
              <span class="card-body">
                <span class="card-title">{doc.title}</span>
                <span class="card-meta">{pageCount(doc)} · {shortDate(doc.updatedAt)}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </main>

  <footer>
    {#if estimate}
      Using {formatBytes(estimate.usage)}
      {#if estimate.quota > 0}of {formatBytes(estimate.quota)}{/if}
    {/if}
  </footer>

  <button
    type="button"
    class="fab btn btn-primary"
    onclick={() => router.navigate({ name: "camera", documentId: null })}
  >
    <Icon name="camera" />
    <span>Scan</span>
  </button>
</div>

<style>
  .screen {
    min-height: 100dvh;
    display: flex;
    flex-direction: column;
  }

  main {
    flex: 1;
    width: 100%;
    max-width: 960px;
    margin: 0 auto;
    padding: var(--space-4) calc(var(--space-4) + env(safe-area-inset-right)) var(--space-4)
      calc(var(--space-4) + env(safe-area-inset-left));
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
  }

  .search {
    flex: 1 1 180px;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text-muted);
  }

  .search:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    outline: none;
  }

  .toolbar .btn {
    flex: 0 0 auto;
  }

  .notice {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0 0 var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
  }

  p.notice {
    flex-direction: row;
    align-items: center;
  }

  .notice p,
  .notice ul {
    margin: 0;
  }

  .notice ul {
    padding-left: var(--space-5);
    overflow-wrap: anywhere;
  }

  .notice.error {
    border-left: 4px solid var(--danger);
  }

  .notice-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .spinner {
    width: 18px;
    height: 18px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .muted {
    color: var(--text-muted);
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-6);
    padding: var(--space-6) var(--space-4);
    text-align: center;
  }

  .empty-icon {
    color: var(--accent);
  }

  .empty h2 {
    margin: 0;
    font-size: 1.25rem;
  }

  .empty p {
    max-width: 32ch;
    margin: 0 0 var(--space-2);
    color: var(--text-muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(136px, 1fr));
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .card {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
    text-align: left;
    overflow: hidden;
    cursor: pointer;
  }

  .card-thumb {
    display: block;
    aspect-ratio: 3 / 4;
    border-bottom: 1px solid var(--border);
  }

  .card-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-2) var(--space-3) var(--space-3);
    min-width: 0;
  }

  .card-title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-meta {
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  footer {
    padding: var(--space-2) var(--space-4) calc(88px + env(safe-area-inset-bottom));
    text-align: center;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .fab {
    position: fixed;
    right: calc(var(--space-4) + env(safe-area-inset-right));
    bottom: calc(var(--space-4) + env(safe-area-inset-bottom));
    z-index: 20;
    min-height: 56px;
    padding: 0 var(--space-5);
    border-radius: 28px;
    box-shadow: var(--shadow);
    font-size: 1.05rem;
  }
</style>
