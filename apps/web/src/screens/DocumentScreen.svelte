<script lang="ts">
  import { onMount } from "svelte";
  import ConfirmDialog from "../components/ConfirmDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import IconButton from "../components/IconButton.svelte";
  import PageThumb from "../components/PageThumb.svelte";
  import TopBar from "../components/TopBar.svelte";
  import { fileName, pageFileName } from "../lib/format";
  import { renderOptions } from "../lib/page";
  import { router } from "../lib/router.svelte";
  import { settings } from "../lib/settings.svelte";
  import type { DocumentRecord, PageRecord } from "../lib/types";
  import { scanner } from "../scanner/client";
  import { documentStore } from "../storage";

  interface Props {
    documentId: string;
  }

  let { documentId }: Props = $props();

  let doc = $state<DocumentRecord | null>(null);
  let pages = $state<PageRecord[]>([]);
  let loading = $state(true);
  let notFound = $state(false);
  let error = $state<string | null>(null);
  type Task = "movePage" | "deletePage" | "deleteDocument" | "exportPdf" | "exportImages" | "exportPng";
  const TASK_LABELS: Record<Task, string> = {
    movePage: "Move page",
    deletePage: "Delete page",
    deleteDocument: "Delete document",
    exportPdf: "Export PDF",
    exportImages: "Export images",
    exportPng: "Export PNG",
  };
  let busy = $state<Task | null>(null);
  let titleDraft = $state("");

  /** Page whose action sheet is open. */
  let menuIndex = $state<number | null>(null);
  /** Page shown in the full-size viewer. */
  let viewerIndex = $state<number | null>(null);
  let confirm = $state<"deletePage" | "deleteDocument" | null>(null);
  let pendingPage = $state<PageRecord | null>(null);

  let menuDialog = $state<HTMLDialogElement>();
  let viewerDialog = $state<HTMLDialogElement>();

  const menuPage = $derived(menuIndex === null ? undefined : pages[menuIndex]);
  const viewerPage = $derived(viewerIndex === null ? undefined : pages[viewerIndex]);

  function message(cause: unknown): string {
    return cause instanceof Error ? cause.message : String(cause);
  }

  async function load(): Promise<void> {
    try {
      const found = await documentStore.getDocument(documentId);
      if (!found) {
        notFound = true;
        return;
      }
      doc = found;
      titleDraft = found.title;
      pages = await documentStore.getPages(documentId);
    } catch (cause) {
      error = `Could not open the document: ${message(cause)}`;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
  });

  $effect(() => {
    if (!menuDialog) return;
    if (menuPage && !menuDialog.open) menuDialog.showModal();
    else if (!menuPage && menuDialog.open) menuDialog.close();
  });

  $effect(() => {
    if (!viewerDialog) return;
    if (viewerPage && !viewerDialog.open) viewerDialog.showModal();
    else if (!viewerPage && viewerDialog.open) viewerDialog.close();
  });

  async function run(task: Task, work: () => Promise<void>): Promise<void> {
    if (busy) return;
    busy = task;
    error = null;
    try {
      await work();
    } catch (cause) {
      error = `${TASK_LABELS[task]} failed: ${message(cause)}`;
    } finally {
      busy = null;
    }
  }

  async function saveTitle(): Promise<void> {
    if (!doc) return;
    const title = titleDraft.trim();
    if (!title) {
      titleDraft = doc.title;
      return;
    }
    if (title === doc.title) return;
    try {
      await documentStore.renameDocument(doc.id, title);
      doc.title = title;
      titleDraft = title;
    } catch (cause) {
      error = `Could not rename: ${message(cause)}`;
      titleDraft = doc.title;
    }
  }

  function move(page: PageRecord, to: number): void {
    menuIndex = null;
    void run("movePage", async () => {
      await documentStore.movePage(page.id, to);
      pages = await documentStore.getPages(documentId);
    });
  }

  function askDeletePage(page: PageRecord): void {
    menuIndex = null;
    viewerIndex = null;
    pendingPage = page;
    confirm = "deletePage";
  }

  function deletePage(): void {
    const page = pendingPage;
    confirm = null;
    pendingPage = null;
    if (!page) return;
    void run("deletePage", async () => {
      await documentStore.deletePage(page.id);
      pages = await documentStore.getPages(documentId);
    });
  }

  function deleteDocument(): void {
    confirm = null;
    void run("deleteDocument", async () => {
      await documentStore.deleteDocument(documentId);
      router.navigate({ name: "library" });
    });
  }

  function editPage(page: PageRecord): void {
    menuIndex = null;
    viewerIndex = null;
    router.navigate({ name: "editPage", documentId, pageId: page.id });
  }

  async function readBytes(path: string): Promise<Uint8Array<ArrayBuffer>> {
    return new Uint8Array(await (await documentStore.readBlob(path)).arrayBuffer());
  }

  function download(file: File): void {
    const url = URL.createObjectURL(file);
    const link = document.createElement("a");
    link.href = url;
    link.download = file.name;
    link.rel = "noopener";
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  }

  /** Shares through the system sheet when possible. Returns false to fall back to download. */
  async function share(files: File[], title: string): Promise<boolean> {
    if (typeof navigator.share !== "function" || !navigator.canShare?.({ files })) return false;
    try {
      await navigator.share({ files, title });
    } catch (cause) {
      // The user closed the share sheet; nothing else to do.
      if (cause instanceof DOMException && cause.name === "AbortError") return true;
      return false;
    }
    return true;
  }

  function exportPdf(): void {
    if (!doc || pages.length === 0) return;
    const title = doc.title;
    void run("exportPdf", async () => {
      const images: Uint8Array[] = [];
      for (const page of pages) images.push(await readBytes(page.processedImagePath));
      const pdf = await scanner().generatePdf(images, {
        pageSize: $state.snapshot(settings.value.pdfPageSize),
        marginPt: settings.value.pdfMarginPt,
        dpi: 200,
        compression: { type: "jpeg", quality: settings.value.jpegQuality },
        title,
        author: null,
      });
      const file = new File([pdf as Uint8Array<ArrayBuffer>], fileName(title, "pdf"), { type: "application/pdf" });
      if (!(await share([file], title))) download(file);
    });
  }

  function exportImages(): void {
    if (!doc || pages.length === 0) return;
    const title = doc.title;
    void run("exportImages", async () => {
      const files: File[] = [];
      for (const [index, page] of pages.entries()) {
        const bytes = await readBytes(page.processedImagePath);
        const name = pageFileName(title, index, "jpg");
        files.push(new File([bytes], name, { type: "image/jpeg" }));
      }
      if (await share(files, title)) return;
      for (const file of files) {
        download(file);
        // Browsers drop rapid consecutive downloads.
        await new Promise((resolve) => setTimeout(resolve, 300));
      }
    });
  }

  /** Reprocesses one page from its original photo at full resolution, without JPEG loss. */
  function exportPng(page: PageRecord, index: number): void {
    menuIndex = null;
    if (!doc) return;
    const title = doc.title;
    void run("exportPng", async () => {
      const original = await readBytes(page.originalImagePath);
      const png = await scanner().renderPng(original, renderOptions($state.snapshot(page)));
      const file = new File([png as Uint8Array<ArrayBuffer>], pageFileName(title, index, "png"), {
        type: "image/png",
      });
      if (!(await share([file], title))) download(file);
    });
  }

  function onViewerKey(event: KeyboardEvent): void {
    if (viewerIndex === null) return;
    if (event.key === "ArrowLeft" && viewerIndex > 0) viewerIndex -= 1;
    if (event.key === "ArrowRight" && viewerIndex < pages.length - 1) viewerIndex += 1;
  }
</script>

<div class="screen">
  <TopBar onBack={() => router.navigate({ name: "library" })}>
    {#snippet heading()}
      {#if doc}
        <label class="title-field">
          <span class="sr-only">Document title</span>
          <input
            type="text"
            bind:value={titleDraft}
            enterkeyhint="done"
            onblur={() => void saveTitle()}
            onkeydown={(event) => {
              if (event.key === "Enter") event.currentTarget.blur();
              if (event.key === "Escape" && doc) {
                titleDraft = doc.title;
                event.currentTarget.blur();
              }
            }}
          />
        </label>
      {:else}
        <h1 class="title-placeholder">Document</h1>
      {/if}
    {/snippet}
    {#snippet actions()}
      {#if doc}
        <IconButton
          icon="trash"
          label="Delete document"
          variant="danger"
          disabled={busy !== null}
          onclick={() => (confirm = "deleteDocument")}
        />
      {/if}
    {/snippet}
  </TopBar>

  <main>
    {#if loading}
      <p class="muted">Loading…</p>
    {:else if notFound}
      <div class="empty">
        <h2>Document not found</h2>
        <p>It may have been deleted.</p>
        <button type="button" class="btn btn-primary" onclick={() => router.navigate({ name: "library" })}>
          Back to documents
        </button>
      </div>
    {:else if doc}
      <div class="actions">
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy !== null || pages.length === 0}
          onclick={exportPdf}
        >
          <Icon name="pdf" size={20} />
          <span>{busy === "exportPdf" ? "Creating PDF…" : "Export PDF"}</span>
        </button>
        <button type="button" class="btn" disabled={busy !== null || pages.length === 0} onclick={exportImages}>
          <Icon name="download" size={20} />
          <span>{busy === "exportImages" ? "Exporting…" : "Export images"}</span>
        </button>
        <button
          type="button"
          class="btn"
          disabled={busy !== null}
          onclick={() => router.navigate({ name: "camera", documentId })}
        >
          <Icon name="plus" size={20} />
          <span>Add pages</span>
        </button>
      </div>

      {#if busy}
        <p class="status" role="status">{TASK_LABELS[busy]}…</p>
      {/if}

      {#if pages.length === 0}
        <div class="empty">
          <h2>No pages</h2>
          <p>Add pages with the camera.</p>
        </div>
      {:else}
        <ol class="grid" aria-label="Pages">
          {#each pages as page, index (page.id)}
            <li class="page">
              <button
                type="button"
                class="page-thumb"
                aria-label={`View page ${index + 1}`}
                onclick={() => (viewerIndex = index)}
              >
                <PageThumb path={page.thumbnailPath} alt="" fit="contain" />
              </button>
              <div class="page-footer">
                <span class="page-number">Page {index + 1}</span>
                <IconButton icon="more" label={`Page ${index + 1} options`} onclick={() => (menuIndex = index)} />
              </div>
            </li>
          {/each}
        </ol>
      {/if}
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </main>
</div>

<dialog
  bind:this={menuDialog}
  class="sheet"
  aria-label="Page options"
  onclose={() => (menuIndex = null)}
  onclick={(event) => {
    if (event.target === event.currentTarget) menuIndex = null;
  }}
>
  {#if menuPage && menuIndex !== null}
    {@const page = menuPage}
    {@const index = menuIndex}
    <h2>Page {index + 1}</h2>
    <button type="button" class="sheet-item" onclick={() => editPage(page)}>
      <Icon name="edit" size={20} /> Edit
    </button>
    <button type="button" class="sheet-item" disabled={busy !== null} onclick={() => exportPng(page, index)}>
      <Icon name="download" size={20} /> Export as PNG
    </button>
    <button type="button" class="sheet-item" disabled={index === 0} onclick={() => move(page, index - 1)}>
      <Icon name="earlier" size={20} /> Move earlier
    </button>
    <button
      type="button"
      class="sheet-item"
      disabled={index === pages.length - 1}
      onclick={() => move(page, index + 1)}
    >
      <Icon name="later" size={20} /> Move later
    </button>
    <button type="button" class="sheet-item danger" onclick={() => askDeletePage(page)}>
      <Icon name="trash" size={20} /> Delete
    </button>
    <button type="button" class="sheet-item" onclick={() => (menuIndex = null)}>Cancel</button>
  {/if}
</dialog>

<dialog
  bind:this={viewerDialog}
  class="viewer"
  aria-label="Page viewer"
  onclose={() => (viewerIndex = null)}
  onkeydown={onViewerKey}
>
  {#if viewerPage && viewerIndex !== null}
    {@const page = viewerPage}
    {@const index = viewerIndex}
    <div class="viewer-bar">
      <IconButton icon="close" label="Close viewer" onclick={() => (viewerIndex = null)} />
      <span class="viewer-count">{index + 1} / {pages.length}</span>
      <IconButton icon="edit" label="Edit page" onclick={() => editPage(page)} />
    </div>
    <div class="viewer-image">
      {#key page.id}
        <PageThumb path={page.processedImagePath} alt={`Page ${index + 1}`} fit="contain" />
      {/key}
    </div>
    <div class="viewer-bar">
      <IconButton icon="prev" label="Previous page" disabled={index === 0} onclick={() => (viewerIndex = index - 1)} />
      <IconButton
        icon="next"
        label="Next page"
        disabled={index === pages.length - 1}
        onclick={() => (viewerIndex = index + 1)}
      />
    </div>
  {/if}
</dialog>

<ConfirmDialog
  open={confirm === "deletePage"}
  title="Delete this page?"
  message="The page and its original photo are removed from this device."
  confirmLabel="Delete page"
  danger
  onConfirm={deletePage}
  onCancel={() => {
    confirm = null;
    pendingPage = null;
  }}
/>

<ConfirmDialog
  open={confirm === "deleteDocument"}
  title="Delete this document?"
  message="All pages are removed from this device. You cannot undo this."
  confirmLabel="Delete document"
  danger
  onConfirm={deleteDocument}
  onCancel={() => (confirm = null)}
/>

<style>
  .screen {
    min-height: 100dvh;
  }

  main {
    max-width: 960px;
    margin: 0 auto;
    padding: var(--space-4) calc(var(--space-4) + env(safe-area-inset-right))
      calc(var(--space-6) + env(safe-area-inset-bottom)) calc(var(--space-4) + env(safe-area-inset-left));
  }

  .title-field input {
    width: 100%;
    min-height: var(--tap);
    padding: 0 var(--space-2);
    margin-left: calc(-1 * var(--space-2));
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 1.2rem;
    font-weight: 650;
    text-overflow: ellipsis;
  }

  .title-field input:hover,
  .title-field input:focus {
    border-color: var(--border);
    background: var(--surface);
  }

  .title-placeholder {
    margin: 0;
    font-size: 1.2rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
  }

  .actions .btn {
    flex: 1 1 auto;
  }

  .status,
  .muted {
    color: var(--text-muted);
  }

  .error {
    padding: var(--space-3) var(--space-4);
    border-left: 4px solid var(--danger);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--danger);
    overflow-wrap: anywhere;
  }

  .empty {
    padding: var(--space-6) var(--space-4);
    text-align: center;
  }

  .empty h2 {
    margin: 0 0 var(--space-2);
    font-size: 1.2rem;
  }

  .empty p {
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

  .page {
    display: flex;
    flex-direction: column;
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
    overflow: hidden;
  }

  .page-thumb {
    display: block;
    aspect-ratio: 3 / 4;
    width: 100%;
    padding: var(--space-2);
    border: 0;
    background: var(--surface-2);
    cursor: zoom-in;
  }

  .page-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: var(--space-3);
  }

  .page-number {
    font-size: 0.9rem;
    color: var(--text-muted);
  }

  .sheet {
    width: min(420px, 100vw);
    max-width: 100vw;
    margin: auto auto 0;
    padding: var(--space-3) var(--space-2) calc(var(--space-3) + env(safe-area-inset-bottom));
    border: 0;
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
    background: var(--surface);
    color: var(--text);
  }

  .sheet::backdrop,
  .viewer::backdrop {
    background: rgb(0 0 0 / 0.45);
  }

  .sheet h2 {
    margin: var(--space-1) var(--space-3) var(--space-2);
    font-size: 1rem;
    color: var(--text-muted);
  }

  .sheet-item {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    min-height: 48px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }

  .sheet-item:hover:not(:disabled) {
    background: var(--surface-2);
  }

  .sheet-item:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .sheet-item.danger {
    color: var(--danger);
  }

  .viewer {
    width: 100vw;
    height: 100dvh;
    max-width: 100vw;
    max-height: 100dvh;
    margin: 0;
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom)
      env(safe-area-inset-left);
    border: 0;
    background: var(--camera-bg);
    color: var(--camera-text);
  }

  .viewer[open] {
    display: flex;
    flex-direction: column;
  }

  .viewer-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-2);
  }

  .viewer-count {
    font-variant-numeric: tabular-nums;
  }

  .viewer-image {
    flex: 1;
    min-height: 0;
    padding: 0 var(--space-2);
  }
</style>
