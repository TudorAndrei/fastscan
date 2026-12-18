<script lang="ts">
  import { onMount } from "svelte";
  import ConfirmDialog from "../components/ConfirmDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import IconButton from "../components/IconButton.svelte";
  import PageText from "../components/PageText.svelte";
  import PageThumb from "../components/PageThumb.svelte";
  import TextOverlay from "../components/TextOverlay.svelte";
  import ReceiptPanel from "../components/ReceiptPanel.svelte";
  import TopBar from "../components/TopBar.svelte";
  import { documentAnalyzer } from "../extract";
  import { fileName, pageFileName } from "../lib/format";
  import { MAX_TAG_LENGTH, parseTagInput } from "../lib/organization";
  import { ocrLines } from "../lib/ocr-text";
  import { renderOptions } from "../lib/page";
  import { DOCUMENT_TYPES, DOCUMENT_TYPE_LABELS, parseDocumentType } from "../lib/receipt";
  import { router } from "../lib/router.svelte";
  import { settings } from "../lib/settings.svelte";
  import type { DocumentRecord, FolderRecord, PageRecord } from "../lib/types";
  import { ocrQueue, recognizeNow } from "../ocr";
  import { modelsPresent } from "../ocr/models";
  import { ocrStatus } from "../ocr/status.svelte";
  import { modelStore } from "../ocr/store";
  import { scanner } from "../scanner/client";
  import { documentStore } from "../storage";

  interface Props {
    documentId: string;
    /** Page to open in the viewer, with its recognized text. */
    pageId?: string;
  }

  let { documentId, pageId }: Props = $props();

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
  let folders = $state<FolderRecord[]>([]);
  /** Tags of other documents, offered as suggestions. */
  let knownTags = $state<string[]>([]);
  let tagDraft = $state("");
  let tagInput = $state<HTMLInputElement>();

  /** Page whose action sheet is open. */
  let menuIndex = $state<number | null>(null);
  /** Page shown in the full-size viewer. */
  let viewerIndex = $state<number | null>(null);
  let confirm = $state<"deletePage" | "deleteDocument" | null>(null);
  let pendingPage = $state<PageRecord | null>(null);

  /** The viewer shows the recognized text next to the page. */
  let showText = $state(false);
  /** Line of the viewed page that is highlighted on the image. */
  let activeLine = $state<number | null>(null);
  let modelsReady = $state<boolean | null>(null);

  let menuDialog = $state<HTMLDialogElement>();
  let viewerDialog = $state<HTMLDialogElement>();

  const menuPage = $derived(menuIndex === null ? undefined : pages[menuIndex]);
  const viewerPage = $derived(viewerIndex === null ? undefined : pages[viewerIndex]);
  const viewerLines = $derived(viewerPage?.ocr ? ocrLines(viewerPage.ocr) : []);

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
      if (pageId !== undefined) {
        const index = pages.findIndex((page) => page.id === pageId);
        if (index !== -1) {
          viewerIndex = index;
          showText = true;
        }
      }
      [folders, knownTags] = await Promise.all([documentStore.listFolders(), documentStore.listTags()]);
    } catch (cause) {
      error = `Could not open the document: ${message(cause)}`;
    } finally {
      loading = false;
    }
  }

  async function checkModels(): Promise<void> {
    try {
      modelsReady = await modelsPresent(modelStore);
    } catch {
      modelsReady = false;
    }
  }

  onMount(() => {
    void load();
    void checkModels();
    // Recognized text arrives in the background; show it when a job of this document ends.
    const stopText = ocrQueue.subscribe((changed) => {
      if (pages.some((page) => page.id === changed) && ocrQueue.status(changed) === undefined) {
        void documentStore
          .getPages(documentId)
          .then((next) => (pages = next))
          .catch(() => undefined);
      }
    });
    // Classification runs in the background after text recognition.
    const stopAnalysis = documentAnalyzer.subscribe((changed) => {
      if (changed.id === documentId && doc) doc = changed;
    });
    return () => {
      stopText();
      stopAnalysis();
    };
  });

  function recognize(page: PageRecord): void {
    recognizeNow(page);
  }

  async function setType(value: string): Promise<void> {
    if (!doc) return;
    const type = parseDocumentType(value) ?? null;
    try {
      await documentStore.setDocumentType(doc.id, type);
      const stored = await documentStore.getDocument(doc.id);
      if (stored) doc = stored;
      if (type === null) {
        // Back to automatic: classify again from the stored text.
        await documentAnalyzer.analyze(documentId);
      } else if (type === "receipt" && !stored?.receipt) {
        // A document the user marks as a receipt gets its fields read now.
        const read = await documentAnalyzer.readReceipt(documentId);
        if (read) doc = read;
      }
    } catch (cause) {
      error = `Could not change the document type: ${message(cause)}`;
    }
  }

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

  async function moveToFolder(value: string): Promise<void> {
    if (!doc) return;
    const folderId = folders.some((folder) => folder.id === value) ? value : null;
    try {
      await documentStore.moveToFolder(doc.id, folderId);
      if (folderId === null) delete doc.folderId;
      else doc.folderId = folderId;
    } catch (cause) {
      error = `Could not change the folder: ${message(cause)}`;
    }
  }

  async function saveTags(next: string[]): Promise<void> {
    if (!doc) return;
    try {
      doc.tags = await documentStore.setTags(doc.id, next);
    } catch (cause) {
      error = `Could not change the tags: ${message(cause)}`;
    }
  }

  function addTags(event: SubmitEvent): void {
    event.preventDefault();
    if (!doc) return;
    const added = parseTagInput(tagDraft);
    tagDraft = "";
    if (added.length > 0) void saveTags([...doc.tags, ...added]);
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
      // The stored text becomes an invisible, searchable layer; pages without it stay images.
      const ocr = pages.map((page) => (page.ocr ? $state.snapshot(page.ocr) : null));
      const pdf = await scanner().generateSearchablePdf(images, ocr, {
        pageSize: $state.snapshot(settings.value.pdfPageSize),
        marginPt: settings.value.pdfMarginPt,
        dpi: 200,
        compression: { type: "jpeg", quality: settings.value.jpegQuality },
        title,
        author: null,
        conformance: { type: settings.value.pdfArchival ? "pdfA2b" : "standard" },
        password: null,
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

      <section class="organize" aria-label="Folder, type and tags">
        <label class="field">
          <span>Folder</span>
          <select value={doc.folderId ?? ""} onchange={(event) => void moveToFolder(event.currentTarget.value)}>
            <option value="">No folder</option>
            {#each folders as folder (folder.id)}
              <option value={folder.id}>{folder.name}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Document type</span>
          <select
            value={doc.documentType ?? ""}
            aria-describedby="type-note"
            onchange={(event) => void setType(event.currentTarget.value)}
          >
            <option value="">{doc.documentType ? "Detect automatically" : "Not detected yet"}</option>
            {#each DOCUMENT_TYPES as type (type)}
              <option value={type}>{DOCUMENT_TYPE_LABELS[type]}</option>
            {/each}
          </select>
          <span class="type-note" id="type-note">
            {#if doc.documentTypeSource === "user"}
              Chosen by you.
            {:else if doc.documentType}
              Detected from the page text.
            {:else}
              Detected after text recognition.
            {/if}
          </span>
        </label>
        <div class="field">
          <span id="tags-label">Tags</span>
          {#if doc.tags.length > 0}
            <ul class="chips" aria-labelledby="tags-label">
              {#each doc.tags as tag (tag)}
                <li class="chip">
                  <span>{tag}</span>
                  <IconButton
                    icon="close"
                    label={`Remove tag ${tag}`}
                    onclick={() => {
                      // The button goes away with the tag; keep focus in the tag controls.
                      tagInput?.focus();
                      void saveTags(doc?.tags.filter((t) => t !== tag) ?? []);
                    }}
                  />
                </li>
              {/each}
            </ul>
          {/if}
          <form class="tag-form" onsubmit={addTags}>
            <label class="tag-input">
              <span class="sr-only">New tags, separated by commas</span>
              <input
                bind:this={tagInput}
                type="text"
                bind:value={tagDraft}
                list="known-tags"
                maxlength={MAX_TAG_LENGTH * 4}
                placeholder="Add tags, e.g. tax, 2026"
                autocomplete="off"
                enterkeyhint="done"
              />
            </label>
            <button type="submit" class="btn" disabled={tagDraft.trim() === ""}>Add tag</button>
          </form>
          <datalist id="known-tags">
            {#each knownTags.filter((tag) => !doc?.tags.includes(tag)) as tag (tag)}
              <option value={tag}></option>
            {/each}
          </datalist>
        </div>
      </section>

      {#if doc.documentType === "receipt"}
        <ReceiptPanel document={doc} onChange={(changed) => (doc = changed)} />
      {/if}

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
      <span class="viewer-tools">
        <button
          type="button"
          class="text-toggle"
          aria-pressed={showText}
          onclick={() => {
            showText = !showText;
            activeLine = null;
          }}
        >
          <Icon name="text" size={20} />
          <span>Text</span>
        </button>
        <IconButton icon="edit" label="Edit page" onclick={() => editPage(page)} />
      </span>
    </div>
    <div class="viewer-body" class:with-text={showText}>
      <div class="viewer-image">
        {#key page.id}
          <PageThumb path={page.processedImagePath} alt={`Page ${index + 1}`} fit="contain" />
        {/key}
        {#if showText}
          <TextOverlay
            width={page.width}
            height={page.height}
            line={activeLine === null ? undefined : viewerLines[activeLine]}
          />
        {/if}
      </div>
      {#if showText}
        <PageText
          {page}
          job={ocrStatus(page.id)}
          {modelsReady}
          bind:activeLine
          onRecognize={() => recognize(page)}
          onOpenSettings={() => router.navigate({ name: "settings" })}
        />
      {/if}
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

  .organize {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3) var(--space-4);
    margin-bottom: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    flex: 1 1 220px;
    min-width: 0;
  }

  .field > span:first-child {
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .organize select,
  .tag-input input {
    width: 100%;
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }

  .type-note {
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    padding-left: var(--space-3);
    border: 1px solid var(--border);
    border-radius: 22px;
    overflow-wrap: anywhere;
  }

  .tag-form {
    display: flex;
    gap: var(--space-2);
  }

  .tag-input {
    flex: 1;
    min-width: 0;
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

  .viewer-tools {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .text-toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid rgb(255 255 255 / 0.4);
    border-radius: 22px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .text-toggle[aria-pressed="true"] {
    border-color: var(--camera-text);
    background: var(--camera-text);
    color: var(--camera-bg);
  }

  .text-toggle:focus-visible {
    outline: 2px solid var(--camera-text);
    outline-offset: 2px;
  }

  .viewer-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: 0 var(--space-2);
  }

  .viewer-image {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .viewer-body.with-text > :global(.page-text) {
    flex: 0 1 45%;
  }

  @media (min-width: 800px) {
    .viewer-body.with-text {
      flex-direction: row;
    }

    .viewer-body.with-text > :global(.page-text) {
      flex: 0 0 min(400px, 40%);
    }
  }
</style>
