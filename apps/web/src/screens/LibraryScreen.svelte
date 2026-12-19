<script lang="ts">
  import { defaultEnhancement } from "../lib/enhancement";
  import { onMount } from "svelte";
  import ConfirmDialog from "../components/ConfirmDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import IconButton from "../components/IconButton.svelte";
  import PageThumb from "../components/PageThumb.svelte";
  import PromptDialog from "../components/PromptDialog.svelte";
  import SearchResults from "../components/SearchResults.svelte";
  import ShareImportDialog from "../components/ShareImportDialog.svelte";
  import TopBar from "../components/TopBar.svelte";
  import { debounce } from "../lib/debounce";
  import { defaultTitle, formatBytes } from "../lib/format";
  import { discardSharedFiles, onLaunchFiles, pendingSharedFiles } from "../lib/incoming";
  import { DOCUMENT_TYPE_LABELS } from "../lib/receipt";
  import { router } from "../lib/router.svelte";
  import { settings } from "../lib/settings.svelte";
  import type {
    DocumentRecord,
    FolderRecord,
    LoadedPhoto,
    PageProcessOptions,
    ProcessedPage,
    Quadrilateral,
    StorageEstimate,
  } from "../lib/types";
  import { recognizeLater } from "../ocr";
  import { scanner } from "../scanner/client";
  import { documentStore, type SearchHit } from "../storage";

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
  /** Photos of a share that the user did not confirm or cancel yet. */
  let sharedFiles = $state<File[]>([]);

  /** Folder filter: "" for all documents, NO_FOLDER, or a folder id. */
  const NO_FOLDER = "none";
  let folders = $state<FolderRecord[]>([]);
  let tags = $state<string[]>([]);
  let folderFilter = $state("");
  /** Tag filter: "" for all tags. */
  let tagFilter = $state("");
  let folderPrompt = $state<"create" | "rename" | null>(null);
  let folderError = $state<string | null>(null);
  let confirmDeleteFolder = $state(false);
  let organizeError = $state<string | null>(null);
  let folderSelect = $state<HTMLSelectElement>();

  const selectedFolder = $derived(folders.find((folder) => folder.id === folderFilter));
  const folderNames = $derived(new Map(folders.map((folder) => [folder.id, folder.name])));

  function inFilters(doc: DocumentRecord): boolean {
    return (
      (folderFilter === "" ||
        (folderFilter === NO_FOLDER ? doc.folderId === undefined : doc.folderId === folderFilter)) &&
      (tagFilter === "" || doc.tags.includes(tagFilter))
    );
  }

  const filtered = $derived(
    [...documents].sort((a, b) => b.updatedAt.getTime() - a.updatedAt.getTime()).filter(inFilters),
  );

  /** Full-text search results for `searchedQuery`; null while there is no query. */
  let hits = $state<SearchHit[] | null>(null);
  let searchedQuery = $state("");
  let searchError = $state<string | null>(null);
  const visibleHits = $derived(hits?.filter((hit) => inFilters(hit.document)) ?? []);
  let searchRun = 0;

  async function runSearch(text: string): Promise<void> {
    const run = ++searchRun;
    try {
      const found = await documentStore.search(text);
      if (run !== searchRun) return;
      hits = found;
      searchedQuery = text;
      searchError = null;
      void loadThumbs(found.map((hit) => hit.document));
    } catch (error) {
      if (run !== searchRun) return;
      searchError = `Search failed: ${message(error)}`;
    }
  }

  const searchLater = debounce((text: string) => void runSearch(text), 200);

  $effect(() => {
    const text = query.trim();
    if (text === "") {
      searchLater.cancel();
      searchRun++;
      hits = null;
      searchedQuery = "";
      searchError = null;
      return;
    }
    searchLater(text);
  });

  function message(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  async function load(): Promise<void> {
    try {
      [documents, folders, tags] = await Promise.all([
        documentStore.listDocuments(),
        documentStore.listFolders(),
        documentStore.listTags(),
      ]);
      if (folderFilter !== "" && folderFilter !== NO_FOLDER && !folders.some((f) => f.id === folderFilter)) {
        folderFilter = "";
      }
      if (tagFilter !== "" && !tags.includes(tagFilter)) tagFilter = "";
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
    // Photos shared from another app (imported only after the user confirms), or opened with
    // fastscan from the file manager.
    pendingSharedFiles()
      .then((files) => (sharedFiles = files))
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
          aspect: { type: "auto" },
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

  /** The user confirmed the share: the photos are in memory, so the cache can go. */
  async function importShared(): Promise<void> {
    const files = sharedFiles;
    sharedFiles = [];
    try {
      await discardSharedFiles();
    } catch {
      // A cache that stays is deleted at the age limit.
    }
    await importFiles(files);
  }

  function cancelShared(): void {
    sharedFiles = [];
    discardSharedFiles().catch(() => {});
  }

  async function saveFolder(name: string): Promise<void> {
    try {
      if (folderPrompt === "rename" && selectedFolder) {
        await documentStore.renameFolder(selectedFolder.id, name);
      } else {
        folderFilter = (await documentStore.createFolder(name)).id;
      }
      folderPrompt = null;
      folderError = null;
      await load();
    } catch (error) {
      folderError = message(error);
    }
  }

  async function deleteFolder(): Promise<void> {
    confirmDeleteFolder = false;
    if (!selectedFolder) return;
    try {
      await documentStore.deleteFolder(selectedFolder.id);
      folderFilter = "";
      organizeError = null;
      await load();
      // The folder buttons are gone; keep focus on the folder filter.
      folderSelect?.focus();
    } catch (error) {
      organizeError = `Could not delete the folder: ${message(error)}`;
    }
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
        <input
          type="search"
          placeholder="Search titles, tags and text"
          bind:value={query}
          autocomplete="off"
          enterkeyhint="search"
        />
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

    {#if documents.length > 0 || folders.length > 0}
      <div class="filters" role="group" aria-label="Filter and organize">
        <label class="filter">
          <span>Folder</span>
          <select bind:this={folderSelect} bind:value={folderFilter}>
            <option value="">All documents</option>
            <option value={NO_FOLDER}>Not in a folder</option>
            {#each folders as folder (folder.id)}
              <option value={folder.id}>{folder.name}</option>
            {/each}
          </select>
        </label>
        {#if tags.length > 0}
          <label class="filter">
            <span>Tag</span>
            <select bind:value={tagFilter}>
              <option value="">All tags</option>
              {#each tags as tag (tag)}
                <option value={tag}>{tag}</option>
              {/each}
            </select>
          </label>
        {/if}
        <div class="filter-actions">
          <button type="button" class="btn" onclick={() => (folderPrompt = "create")}>
            <Icon name="plus" size={20} />
            <span>New folder</span>
          </button>
          {#if selectedFolder}
            <button type="button" class="btn" onclick={() => (folderPrompt = "rename")}>
              <Icon name="edit" size={20} />
              <span>Rename folder</span>
            </button>
            <button type="button" class="btn" onclick={() => (confirmDeleteFolder = true)}>
              <Icon name="trash" size={20} />
              <span>Delete folder</span>
            </button>
          {/if}
        </div>
      </div>
    {/if}

    {#if organizeError}
      <p class="notice error" role="alert">{organizeError}</p>
    {/if}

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
    {:else if query.trim() !== ""}
      <p class="muted" role="status">
        {#if hits === null}
          Searching…
        {:else if visibleHits.length === 0}
          No documents match “{searchedQuery}” here.
        {:else}
          {visibleHits.length === 1 ? "1 document found" : `${visibleHits.length} documents found`}
        {/if}
      </p>
      {#if searchError}
        <p class="notice error" role="alert">{searchError}</p>
      {/if}
      {#if visibleHits.length > 0}
        <SearchResults
          hits={visibleHits}
          {thumbs}
          onOpen={(documentId, pageId) =>
            router.navigate(pageId === undefined ? { name: "document", documentId } : { name: "document", documentId, pageId })}
        />
      {/if}
    {:else if filtered.length === 0}
      <p class="muted">No documents here yet.</p>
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
                {#if doc.folderId && folderFilter === ""}
                  <span class="card-meta">Folder: {folderNames.get(doc.folderId) ?? ""}</span>
                {/if}
                {#if doc.documentType}
                  <span class="card-meta">Type: {DOCUMENT_TYPE_LABELS[doc.documentType]}</span>
                {/if}
                {#if doc.tags.length > 0}
                  <span class="card-meta card-tags">Tags: {doc.tags.join(", ")}</span>
                {/if}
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

  <PromptDialog
    open={folderPrompt !== null}
    title={folderPrompt === "rename" ? "Rename folder" : "New folder"}
    label="Folder name"
    value={folderPrompt === "rename" ? (selectedFolder?.name ?? "") : ""}
    confirmLabel={folderPrompt === "rename" ? "Rename" : "Create folder"}
    error={folderError}
    onConfirm={(name) => void saveFolder(name)}
    onCancel={() => {
      folderPrompt = null;
      folderError = null;
    }}
  />

  <ShareImportDialog files={sharedFiles} onImport={() => void importShared()} onCancel={cancelShared} />

  <ConfirmDialog
    open={confirmDeleteFolder}
    title="Delete this folder?"
    message="The documents in the folder stay in your library."
    confirmLabel="Delete folder"
    danger
    onConfirm={() => void deleteFolder()}
    onCancel={() => (confirmDeleteFolder = false)}
  />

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

  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2) var(--space-3);
    margin-bottom: var(--space-4);
  }

  .filter {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    flex: 1 1 160px;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .filter select {
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    font-size: 1rem;
  }

  .filter-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .card-tags {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
