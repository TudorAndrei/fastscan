<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import SyncSettings from "../components/SyncSettings.svelte";
  import TopBar from "../components/TopBar.svelte";
  import { download } from "../lib/download";
  import { engineBuildLabel, formatBytes, healthMessage } from "../lib/format";
  import { makeThumbnail } from "../lib/thumbnail";
  import { router } from "../lib/router.svelte";
  import {
    parseEnhanceMode,
    parseOcrLanguage,
    parsePresetPageSize,
    type PresetPageSize,
  } from "../lib/preferences";
  import { settings } from "../lib/settings.svelte";
  import type { BackupConflict, EnhanceMode, OcrLanguage, StorageEstimate, StorageHealth } from "../lib/types";
  import { ocrWorker, terminateOcr } from "../ocr/client";
  import { MODELS_SIZE, deleteModels, downloadModels, modelBaseUrl, modelsPresent } from "../ocr/models";
  import { modelStore } from "../ocr/store";
  import { UVDOC_BYTES, UVDOC_PATH, downloadUvdoc, uvdocPresent } from "../uvdoc/model";
  import runtimeUrl from "$ocrwasm/scanner_ocr_wasm_bg.wasm?url";
  import { scanner } from "../scanner/client";
  import { BACKUP_EXTENSION, PartialImportError, backupFileName, documentStore } from "../storage";
  import { sync } from "../sync/controller.svelte";
  import { version as appVersion } from "../../package.json";

  const MODES: { value: EnhanceMode; label: string }[] = [
    { value: "auto", label: "Auto" },
    { value: "original", label: "Original" },
    { value: "grayscale", label: "Grayscale" },
    { value: "blackAndWhite", label: "Black and white" },
  ];

  const SIZES: { value: PresetPageSize; label: string }[] = [
    { value: "fitImage", label: "Fit image" },
    { value: "a4", label: "A4" },
    { value: "usLetter", label: "Letter" },
    { value: "usLegal", label: "Legal" },
    { value: "a3", label: "A3" },
  ];

  const MARGINS: { value: number; label: string }[] = [
    { value: 0, label: "None" },
    { value: 18, label: "Small (18 pt)" },
    { value: 36, label: "Normal (36 pt)" },
  ];

  const LANGUAGES: { value: OcrLanguage; label: string }[] = [
    { value: "english", label: "English" },
    { value: "romanian", label: "Romanian" },
    { value: "german", label: "German" },
    { value: "french", label: "French" },
    { value: "spanish", label: "Spanish" },
    { value: "italian", label: "Italian" },
  ];

  type ModelState = "checking" | "missing" | "downloading" | "ready";
  let modelState = $state<ModelState>("checking");
  let modelProgress = $state(0);
  let modelError = $state<string | null>(null);

  const sizeKey = $derived<PresetPageSize>(
    settings.value.pdfPageSize.type === "custom" ? "a4" : settings.value.pdfPageSize.type,
  );

  let estimate = $state<StorageEstimate | null>(null);
  let health = $state<StorageHealth | null>(null);
  let storageMessage = $state<string | null>(null);
  let storageBusy = $state(false);
  let engineVersion = $state<string | null>(null);
  let engineBuild = $state<string | null>(null);
  let engineError = $state(false);

  let backupBusy = $state<"export" | "import" | null>(null);
  let backupMessage = $state<{ text: string; error: boolean } | null>(null);
  let onConflict = $state<BackupConflict>("copy");
  let backupInput = $state<HTMLInputElement>();

  function message(cause: unknown): string {
    return cause instanceof Error ? cause.message : String(cause);
  }

  async function loadEstimate(): Promise<void> {
    documentStore
      .checkHealth()
      .then((result) => (health = result))
      .catch(() => (health = null));
    try {
      estimate = await documentStore.estimate();
    } catch {
      estimate = null;
    }
  }

  let uvdocState = $state<ModelState>("checking");
  let uvdocProgress = $state(0);
  let uvdocError = $state<string | null>(null);
  let uvdocDownload = $state.raw<AbortController | null>(null);

  async function checkUvdoc(): Promise<void> {
    uvdocState = (await uvdocPresent(modelStore)) ? "ready" : "missing";
  }

  async function changeUvdoc(): Promise<void> {
    const remove = uvdocState === "ready";
    const controller = new AbortController();
    uvdocError = null;
    uvdocProgress = 0;
    uvdocState = remove ? "checking" : "downloading";
    try {
      if (remove) {
        await modelStore.delete(UVDOC_PATH);
      } else {
        uvdocDownload = controller;
        // The service worker caches this shared module on first use. Fetch it
        // now so that the first correction can run without a network connection.
        const runtime = await fetch(runtimeUrl, { signal: controller.signal });
        if (!runtime.ok) throw new Error("Could not load the page correction engine.");
        await runtime.arrayBuffer();
        await downloadUvdoc({
          store: modelStore,
          baseUrl: modelBaseUrl(),
          signal: controller.signal,
          onProgress: (received) => (uvdocProgress = received),
        });
      }
    } catch (cause) {
      if (!controller.signal.aborted) {
        uvdocError = `Could not ${remove ? "remove" : "download"} UVDoc. ${message(cause)}`;
      }
    } finally {
      uvdocDownload = null;
      await checkUvdoc();
      await loadEstimate();
    }
  }

  async function checkModels(): Promise<void> {
    try {
      modelState = (await modelsPresent(modelStore)) ? "ready" : "missing";
    } catch {
      modelState = "missing";
    }
  }

  async function downloadOcrModels(): Promise<void> {
    modelState = "downloading";
    modelProgress = 0;
    modelError = null;
    try {
      // Same origin as the app, so the CSP needs no new connect-src host.
      const baseUrl = modelBaseUrl();
      await downloadModels({
        store: modelStore,
        baseUrl,
        onProgress: (received) => {
          modelProgress = received;
        },
      });
      // A running worker holds the old models; the next job starts a new one.
      terminateOcr();
      // Loads the OCR module and checks the stored models once more, so OCR works offline.
      await ocrWorker().init();
      modelState = "ready";
    } catch (cause) {
      terminateOcr();
      const deleted = cause instanceof Error && cause.name === "ModelIntegrityError";
      modelError = deleted
        ? `${message(cause)} The file was deleted and is not used.`
        : `The download failed: ${message(cause)}`;
      await checkModels();
      if (modelState !== "ready") settings.update({ ocrEnabled: false });
    } finally {
      await loadEstimate();
    }
  }

  async function removeOcrModels(): Promise<void> {
    terminateOcr();
    settings.update({ ocrEnabled: false });
    modelError = null;
    try {
      await deleteModels(modelStore);
    } catch (cause) {
      modelError = `Could not delete the models: ${message(cause)}`;
    }
    await checkModels();
    await loadEstimate();
  }

  function setOcrLanguage(value: string): void {
    const language = parseOcrLanguage(value);
    if (language) settings.update({ ocrLanguage: language });
  }

  onMount(() => {
    void loadEstimate();
    void checkModels();
    void checkUvdoc();
    Promise.resolve()
      .then(() => scanner().init())
      .then((info) => {
        engineVersion = info.engineVersion;
        engineBuild = engineBuildLabel(info.engineBuild, info.threads);
      })
      .catch(() => {
        engineError = true;
      });
    return () => uvdocDownload?.abort();
  });

  function setMode(value: string): void {
    const mode = parseEnhanceMode(value);
    if (mode) settings.update({ defaultMode: mode });
  }

  function setSize(value: string): void {
    const size = parsePresetPageSize(value);
    if (size) settings.update({ pdfPageSize: { type: size } });
  }

  async function persist(): Promise<void> {
    storageBusy = true;
    try {
      const persisted = await documentStore.requestPersistence();
      storageMessage = persisted
        ? "Your documents are protected from automatic clean-up."
        : "The browser did not allow it. Install the app or use it more often, then try again.";
      await loadEstimate();
    } catch (cause) {
      storageMessage = `Request failed: ${message(cause)}`;
    } finally {
      storageBusy = false;
    }
  }

  function plural(n: number, one: string, many: string): string {
    return `${n} ${n === 1 ? one : many}`;
  }

  async function exportBackup(): Promise<void> {
    backupBusy = "export";
    backupMessage = null;
    try {
      const archive = await documentStore.exportBackup({
        appVersion: `fastscan ${appVersion}`,
        engineVersion: engineVersion ?? "unknown",
      });
      download(new File([archive], backupFileName(), { type: "application/zip" }));
      backupMessage = { text: `Backup saved (${formatBytes(archive.size)}).`, error: false };
    } catch (cause) {
      backupMessage = { text: `Backup failed: ${message(cause)}`, error: true };
    } finally {
      backupBusy = null;
    }
  }

  async function importBackup(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    backupBusy = "import";
    backupMessage = null;
    try {
      const report = await documentStore.importBackup(file, { onConflict, makeThumbnail });
      const parts = [`Restored ${plural(report.imported + report.copied, "document", "documents")}`];
      if (report.copied > 0) parts.push(`${report.copied} as ${report.copied === 1 ? "a copy" : "copies"}`);
      if (report.skipped > 0) parts.push(`skipped ${report.skipped} already on this device`);
      backupMessage = { text: `${parts.join(", ")}.`, error: false };
      await loadEstimate();
    } catch (cause) {
      backupMessage =
        cause instanceof PartialImportError
          ? { text: `Import incomplete. ${message(cause)}`, error: true }
          : { text: `Import failed. Nothing was changed. ${message(cause)}`, error: true };
      await loadEstimate();
    } finally {
      backupBusy = null;
    }
  }

  async function cleanup(): Promise<void> {
    storageBusy = true;
    try {
      const removed = await documentStore.cleanupOrphans();
      storageMessage =
        removed === 0 ? "No unused files found." : `Removed ${removed} unused ${removed === 1 ? "file" : "files"}.`;
      await loadEstimate();
    } catch (cause) {
      storageMessage = `Clean-up failed: ${message(cause)}`;
    } finally {
      storageBusy = false;
    }
  }
</script>

<div class="screen">
  <TopBar title="Settings" onBack={() => router.navigate({ name: "library" })} />

  <main>
    <section aria-labelledby="scan-heading">
      <h2 id="scan-heading">Scanning</h2>
      <div class="card">
        <label class="row">
          <span>Default filter</span>
          <select
            value={settings.value.defaultMode}
            onchange={(event) => setMode(event.currentTarget.value)}
          >
            {#each MODES as mode (mode.value)}
              <option value={mode.value}>{mode.label}</option>
            {/each}
          </select>
        </label>
        <label class="row">
          <span>
            Auto-capture
            <small>Take the photo when the page is steady</small>
          </span>
          <input
            type="checkbox"
            class="switch"
            checked={settings.value.autoCapture}
            onchange={(event) => settings.update({ autoCapture: event.currentTarget.checked })}
          />
        </label>
        <label class="row column">
          <span class="slider-label">
            <span>Image quality</span>
            <output>{settings.value.jpegQuality}</output>
          </span>
          <input
            type="range"
            min="60"
            max="95"
            step="1"
            value={settings.value.jpegQuality}
            oninput={(event) => settings.update({ jpegQuality: Number(event.currentTarget.value) })}
          />
          <small>Higher quality makes larger files.</small>
        </label>
      </div>
    </section>

    <section aria-labelledby="uvdoc-heading">
      <h2 id="uvdoc-heading">Page flattening</h2>
      <div class="card">
        <div class="row">
          <span>
            UVDoc · {formatBytes(UVDOC_BYTES)}
            <a href={`${import.meta.env.BASE_URL}models/uvdoc-LICENSE.txt`} target="_blank" rel="noopener">MIT license</a>
            <small>
              {uvdocState === "ready"
                ? "Select Flatten with UVDoc in the crop editor. Saved corrections work after removal."
                : "UVDoc downloads on first use. Download it now to flatten pages offline."}
            </small>
          </span>
          <span class="value" role="status">
            {#if uvdocState === "checking"}
              Checking…
            {:else if uvdocState === "downloading"}
              Downloading {Math.floor(100 * uvdocProgress / UVDOC_BYTES)}%
            {:else if uvdocState === "ready"}
              Downloaded
            {:else}
              Not downloaded
            {/if}
          </span>
        </div>
        {#if uvdocState === "downloading"}
          <progress max={UVDOC_BYTES} value={uvdocProgress} aria-label="UVDoc download"></progress>
        {/if}
        <div class="buttons">
          {#if uvdocState === "downloading"}
            <button type="button" class="btn" onclick={() => uvdocDownload?.abort()}>Cancel download</button>
          {:else}
            <button type="button" class="btn" disabled={uvdocState === "checking"} onclick={changeUvdoc}>
              {uvdocState === "ready" ? "Remove UVDoc model" : uvdocError ? "Retry UVDoc download" : "Download UVDoc model"}
            </button>
          {/if}
        </div>
        {#if uvdocError}<p class="note error" role="alert">{uvdocError}</p>{/if}
      </div>
    </section>

    <section aria-labelledby="pdf-heading">
      <h2 id="pdf-heading">PDF</h2>
      <div class="card">
        <label class="row">
          <span>Page size</span>
          <select value={sizeKey} onchange={(event) => setSize(event.currentTarget.value)}>
            {#each SIZES as size (size.value)}
              <option value={size.value}>{size.label}</option>
            {/each}
          </select>
        </label>
        <label class="row">
          <span>Margin</span>
          <select
            value={settings.value.pdfMarginPt}
            onchange={(event) => settings.update({ pdfMarginPt: Number(event.currentTarget.value) })}
          >
            {#each MARGINS as margin (margin.value)}
              <option value={margin.value}>{margin.label}</option>
            {/each}
          </select>
        </label>
        <label class="row">
          <span>
            Archival PDF
            <small>PDF/A-2b, for long-term storage</small>
          </span>
          <input
            type="checkbox"
            class="switch"
            checked={settings.value.pdfArchival}
            onchange={(event) => settings.update({ pdfArchival: event.currentTarget.checked })}
          />
        </label>
      </div>
    </section>

    <section aria-labelledby="storage-heading">
      <h2 id="storage-heading">Storage</h2>
      <div class="card">
        <div class="row">
          <span>Used</span>
          <span class="value">
            {#if estimate}
              {formatBytes(estimate.usage)}{#if estimate.quota > 0}&nbsp;of {formatBytes(estimate.quota)}{/if}
            {:else}
              Unknown
            {/if}
          </span>
        </div>
        <div class="row">
          <span>Kept on this device</span>
          <span class="value">{estimate ? (estimate.persisted ? "Yes" : "No") : "Unknown"}</span>
        </div>
        <div class="row">
          <span>Stored files</span>
          <span class="value">{health ? (health.state === "ok" ? "Complete" : "Missing") : "Unknown"}</span>
        </div>
        {#if health && health.state !== "ok"}
          <p class="note" role="alert">
            {healthMessage(health)}
            {#if estimate?.persisted === false}
              Then select “Keep data on this device”, so that the browser does not delete it again.
            {/if}
          </p>
        {/if}
        <div class="buttons">
          <button type="button" class="btn" disabled={storageBusy || estimate?.persisted === true} onclick={persist}>
            Keep data on this device
          </button>
          <button type="button" class="btn" disabled={storageBusy} onclick={cleanup}>Clean up unused files</button>
        </div>
        {#if storageMessage}
          <p class="note" role="status">{storageMessage}</p>
        {/if}
      </div>
    </section>

    <SyncSettings />

    <section aria-labelledby="data-heading">
      <h2 id="data-heading">Backups</h2>
      <div class="card">
        <p class="row text">
          <span>
            Save all documents, folders and tags in one {BACKUP_EXTENSION} file. Keep it somewhere safe:
            the browser can delete its storage.
          </span>
        </p>
        <fieldset class="row column">
          <legend>When a document is already on this device</legend>
          <label class="choice">
            <input type="radio" name="backup-conflict" value="copy" bind:group={onConflict} />
            Import a copy
          </label>
          <label class="choice">
            <input type="radio" name="backup-conflict" value="skip" bind:group={onConflict} />
            Skip it
          </label>
        </fieldset>
        <div class="buttons">
          <button type="button" class="btn" disabled={backupBusy !== null} onclick={exportBackup}>
            {backupBusy === "export" ? "Saving backup…" : "Export backup"}
          </button>
          <button type="button" class="btn" disabled={backupBusy !== null} onclick={() => backupInput?.click()}>
            {backupBusy === "import" ? "Restoring…" : "Import backup"}
          </button>
          <input
            bind:this={backupInput}
            id="backup-file"
            class="sr-only"
            type="file"
            accept={`${BACKUP_EXTENSION},.zip,application/zip`}
            tabindex="-1"
            aria-hidden="true"
            onchange={importBackup}
          />
        </div>
        {#if backupMessage}
          <p class="note" class:error={backupMessage.error} role={backupMessage.error ? "alert" : "status"}>
            {backupMessage.text}
          </p>
        {/if}
      </div>
    </section>

    <section aria-labelledby="ocr-heading">
      <h2 id="ocr-heading">Text recognition</h2>
      <div class="card">
        <div class="row">
          <span>
            Text recognition models
            <small>PaddleOCR PP-OCRv5 (Apache-2.0), {formatBytes(MODELS_SIZE)}. Stay on this device.</small>
          </span>
          <span class="value" role="status">
            {#if modelState === "checking"}
              Checking…
            {:else if modelState === "downloading"}
              Downloading {Math.floor((100 * modelProgress) / MODELS_SIZE)}%
            {:else if modelState === "ready"}
              Downloaded
            {:else}
              Not downloaded
            {/if}
          </span>
        </div>
        {#if modelState === "downloading"}
          <progress max={MODELS_SIZE} value={modelProgress} aria-label="Model download"></progress>
        {/if}
        {#if modelError}
          <div class="model-error" role="alert">
            <p>{modelError}</p>
            <button type="button" class="btn" onclick={downloadOcrModels}>Try again</button>
          </div>
        {/if}
        <div class="buttons">
          {#if modelState === "ready"}
            <button type="button" class="btn" onclick={removeOcrModels}>Delete models</button>
          {:else if !modelError}
            <button
              type="button"
              class="btn"
              disabled={modelState === "downloading" || modelState === "checking"}
              onclick={downloadOcrModels}
            >
              Download models
            </button>
          {/if}
        </div>
        <label class="row">
          <span>
            Recognize text
            <small>Read the text of each new or edited page</small>
          </span>
          <input
            type="checkbox"
            class="switch"
            disabled={modelState !== "ready"}
            checked={settings.value.ocrEnabled && modelState === "ready"}
            onchange={(event) => settings.update({ ocrEnabled: event.currentTarget.checked })}
          />
        </label>
        <label class="row">
          <span>Document language</span>
          <select
            value={settings.value.ocrLanguage}
            onchange={(event) => setOcrLanguage(event.currentTarget.value)}
          >
            {#each LANGUAGES as language (language.value)}
              <option value={language.value}>{language.label}</option>
            {/each}
          </select>
        </label>
      </div>
    </section>

    <section aria-labelledby="about-heading">
      <h2 id="about-heading">About</h2>
      <div class="card">
        <div class="row">
          <span>App</span>
          <span class="value">fastscan{import.meta.env.DEV ? " (development)" : ""}</span>
        </div>
        <div class="row">
          <span>Engine version</span>
          <span class="value">{engineVersion ?? (engineError ? "Not available" : "Loading…")}</span>
        </div>
        <div class="row">
          <span>Engine build</span>
          <span class="value">{engineBuild ?? (engineError ? "Not available" : "Loading…")}</span>
        </div>
        <p class="privacy">
          <Icon name="shield" size={20} />
          <span>
            {sync.view.provider === null
              ? "Photos and documents never leave this device."
              : "Photos and documents leave this device only to the sync storage that you connected."}
          </span>
        </p>
      </div>
    </section>
  </main>
</div>

<style>
  .screen {
    min-height: 100dvh;
  }

  main {
    max-width: 640px;
    margin: 0 auto;
    padding: var(--space-2) calc(var(--space-4) + env(safe-area-inset-right))
      calc(var(--space-6) + env(safe-area-inset-bottom)) calc(var(--space-4) + env(safe-area-inset-left));
  }

  h2 {
    margin: var(--space-5) var(--space-1) var(--space-2);
    font-size: 0.85rem;
    font-weight: 650;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .card {
    display: flex;
    flex-direction: column;
    padding: var(--space-1) var(--space-4);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-3);
    min-height: 56px;
    padding: var(--space-2) 0;
  }

  .row + .row {
    border-top: 1px solid var(--border);
  }

  .row.column {
    flex-direction: column;
    align-items: stretch;
  }

  .row small,
  .note {
    display: block;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .slider-label {
    display: flex;
    justify-content: space-between;
  }

  output,
  .value {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  select {
    min-height: var(--tap);
    max-width: 100%;
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }

  input[type="range"] {
    width: 100%;
    min-height: var(--tap);
    accent-color: var(--accent);
  }

  .switch {
    width: 24px;
    height: 24px;
    margin: 10px;
    accent-color: var(--accent);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-2) 0 var(--space-3);
    border-top: 1px solid var(--border);
  }

  .buttons .btn {
    flex: 1 1 auto;
  }

  .note {
    margin: 0 0 var(--space-3);
  }

  .note.error {
    color: var(--danger);
  }

  .text {
    margin: 0;
    color: var(--text-muted);
  }

  fieldset {
    margin: 0;
    border: 0;
    border-top: 1px solid var(--border);
    padding: var(--space-2) 0;
  }

  legend {
    float: left;
    width: 100%;
    padding: 0;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: var(--tap);
  }

  .choice input {
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: var(--accent);
  }

  progress {
    width: 100%;
    margin-bottom: var(--space-2);
    accent-color: var(--accent);
  }

  .model-error {
    padding: var(--space-2) 0 var(--space-3);
    color: var(--danger);
  }

  .model-error p {
    margin: 0 0 var(--space-2);
  }

  .privacy {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
    padding: var(--space-3) 0;
    border-top: 1px solid var(--border);
    color: var(--success);
  }
</style>
