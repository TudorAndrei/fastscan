<script lang="ts">
  import { onMount } from "svelte";
  import { errorMessage } from "../lib/error";
  import { router } from "../lib/router.svelte";
  import { PROVIDERS, PROVIDER_NAMES, type ProviderId } from "../sync/config";
  import { redirectUri, sync } from "../sync/controller.svelte";
  import type { SyncConflict } from "../sync/state";

  let choice = $state<ProviderId>("webdav");
  let url = $state("https://");
  let username = $state("");
  let password = $state("");
  /** What the user typed per provider; undefined shows the stored value. */
  let typed = $state<{ google?: string; dropbox?: string }>({});
  let busy = $state(false);
  let error = $state<string | null>(null);
  let copied = $state(false);

  const view = $derived(sync.view);
  const redirect = redirectUri();
  const clientLabel = $derived(choice === "google" ? "OAuth client ID" : "App key");
  const storedClient = $derived(choice === "webdav" ? undefined : view.clients[choice]);
  const lastSync = $derived(
    view.lastSync
      ? view.lastSync.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })
      : "Never",
  );

  onMount(() => {
    void sync.refresh();
  });

  async function act(task: () => Promise<void>): Promise<void> {
    busy = true;
    error = null;
    try {
      await task();
    } catch (cause) {
      error = errorMessage(cause);
    } finally {
      busy = false;
    }
  }

  function connect(event: SubmitEvent): void {
    event.preventDefault();
    if (choice === "webdav") {
      void act(async () => {
        await sync.connectWebDav({ url: url.trim(), username: username.trim(), password });
        password = "";
      });
    } else {
      const provider = choice;
      void act(() => sync.connectOAuth(provider, typed[provider] ?? view.clients[provider] ?? ""));
    }
  }

  function forgetClient(): void {
    if (choice === "webdav") return;
    const provider = choice;
    void act(async () => {
      await sync.setOAuthClient(provider, undefined);
      typed[provider] = "";
    });
  }

  async function copyRedirect(): Promise<void> {
    try {
      await navigator.clipboard.writeText(redirect);
      copied = true;
    } catch {
      copied = false;
    }
  }

  function describe(conflict: SyncConflict): string {
    switch (conflict.kind) {
      case "edited":
        return `“${conflict.title}” changed on two devices. This device's version is kept as “${conflict.title} (conflict copy)”.`;
      case "deletedRemotely":
        return `“${conflict.title}” was deleted on another device but changed here, so it is kept.`;
      case "deletedLocally":
        return `“${conflict.title}” was deleted here but changed on another device, so it is restored.`;
    }
  }

  function open(documentId: string): void {
    router.navigate({ name: "document", documentId });
  }
</script>

<section aria-labelledby="sync-heading">
  <h2 id="sync-heading">Sync</h2>
  <div class="card">
    {#if view.provider === null}
      <p class="row text">
        <span>
          Keep your documents in step across devices through storage that you choose. Documents
          leave this device only to that storage.
        </span>
      </p>
      <form class="connect" onsubmit={connect}>
        <fieldset class="row column">
          <legend>Storage</legend>
          {#each PROVIDERS as provider (provider)}
            <label class="choice">
              <input type="radio" name="sync-provider" value={provider} bind:group={choice} />
              {PROVIDER_NAMES[provider]}
            </label>
          {/each}
        </fieldset>
        {#if choice === "webdav"}
          <label class="row column field">
            <span>Folder address</span>
            <input
              type="url"
              required
              autocomplete="url"
              inputmode="url"
              aria-describedby="sync-url-help"
              bind:value={url}
            />
            <small id="sync-url-help">
              For Nextcloud: https://your.server/remote.php/dav/files/your-user-name/fastscan/
            </small>
          </label>
          <label class="row column field">
            <span>User name</span>
            <input type="text" required autocomplete="username" bind:value={username} />
          </label>
          <label class="row column field">
            <span>App password</span>
            <input
              type="password"
              required
              autocomplete="current-password"
              aria-describedby="sync-password-help"
              bind:value={password}
            />
            <small id="sync-password-help">
              Make an app password in the server's security settings. It stays on this device.
            </small>
          </label>
        {:else}
          <div class="row column">
            <span id="sync-redirect-label">Redirect URI</span>
            <div class="redirect">
              <code aria-labelledby="sync-redirect-label">{redirect}</code>
              <button type="button" class="btn" onclick={copyRedirect}>
                {copied ? "Copied" : "Copy"}<span class="sr-only">&nbsp;the redirect URI</span>
              </button>
            </div>
            <small>Register this exact address, with the last slash, in your own app.</small>
          </div>
          <div class="row column setup">
            <span>Set up your own {PROVIDER_NAMES[choice]} app</span>
            {#if choice === "google"}
              <ol>
                <li>In Google Cloud Console, make a project and enable the Google Drive API.</li>
                <li>
                  Configure the OAuth consent screen with the scope
                  <code>.../auth/drive.file</code> and add your account as a test user.
                </li>
                <li>
                  Make an OAuth client of type “Web application”. Add
                  <code>{location.origin}</code> to “Authorized JavaScript origins” and the
                  redirect URI above to “Authorized redirect URIs”.
                </li>
                <li>Copy the client ID here. Do not enter the client secret.</li>
              </ol>
            {:else}
              <ol>
                <li>
                  In the Dropbox App Console, make an app with “Scoped access” and “App folder”.
                </li>
                <li>
                  On the Permissions tab, select <code>files.metadata.read</code>,
                  <code>files.content.read</code> and <code>files.content.write</code>.
                </li>
                <li>
                  On the Settings tab, add the redirect URI above under OAuth 2 → Redirect URIs,
                  and allow public clients (PKCE).
                </li>
                <li>Copy the app key here. Do not enter the app secret.</li>
              </ol>
            {/if}
          </div>
          <label class="row column field">
            <span>{clientLabel}</span>
            <input
              type="text"
              required
              autocomplete="off"
              autocapitalize="off"
              spellcheck="false"
              aria-describedby="sync-client-help"
              value={typed[choice] ?? storedClient ?? ""}
              oninput={(event) => {
                if (choice !== "webdav") typed[choice] = event.currentTarget.value;
              }}
            />
            <small id="sync-client-help">
              It is not secret and stays on this device. A change disconnects this provider.
            </small>
          </label>
        {/if}
        <div class="buttons">
          <button type="submit" class="btn btn-primary" disabled={busy}>
            {busy ? "Connecting…" : `Connect ${PROVIDER_NAMES[choice]}`}
          </button>
          {#if storedClient}
            <button type="button" class="btn" disabled={busy} onclick={forgetClient}>
              Forget {clientLabel.toLowerCase()}
            </button>
          {/if}
        </div>
      </form>
    {:else}
      <div class="row">
        <span>Connected to</span>
        <span class="value">
          {PROVIDER_NAMES[view.provider]}{#if view.detail}<br />{view.detail}{/if}
        </span>
      </div>
      <div class="row">
        <span>Last sync</span>
        <span class="value">{lastSync}</span>
      </div>
      <div class="row">
        <span>Changes waiting</span>
        <span class="value">{view.pending}</span>
      </div>
      <div class="buttons">
        <button
          type="button"
          class="btn"
          disabled={busy || view.status === "syncing"}
          onclick={() => act(sync.syncNow)}
        >
          {view.status === "syncing" ? "Syncing…" : "Sync now"}
        </button>
        <button type="button" class="btn" disabled={busy} onclick={() => act(sync.disconnect)}>
          Disconnect
        </button>
        {#if view.provider !== "webdav"}
          {@const provider = view.provider}
          <button
            type="button"
            class="btn"
            disabled={busy}
            onclick={() => act(() => sync.setOAuthClient(provider, undefined))}
          >
            Disconnect and forget {provider === "google" ? "client ID" : "app key"}
          </button>
        {/if}
      </div>
      {#if view.problems.length > 0}
        <ul class="problems" aria-label="Sync problems">
          {#each view.problems as problem (problem.documentId + problem.message)}
            <li>{problem.title}: {problem.message}</li>
          {/each}
        </ul>
      {/if}
    {/if}
    <p class="note" class:error={view.status === "error"} role="status">
      {view.status === "syncing" ? "Syncing…" : (view.message ?? "")}
    </p>
    {#if error}
      <p class="note error" role="alert">{error}</p>
    {/if}
    {#if view.conflicts.length > 0}
      <h3 id="sync-conflicts-heading">Conflicts</h3>
      <ul class="conflicts" aria-labelledby="sync-conflicts-heading">
        {#each view.conflicts as conflict (conflict.id)}
          <li>
            <p>{describe(conflict)}</p>
            <div class="conflict-actions">
              <button type="button" class="btn" onclick={() => open(conflict.copyId ?? conflict.documentId)}>
                Open<span class="sr-only">&nbsp;“{conflict.title}”{conflict.copyId ? " (conflict copy)" : ""}</span>
              </button>
              <button type="button" class="btn" onclick={() => sync.dismiss(conflict.id)}>
                Dismiss<span class="sr-only">&nbsp;the note about “{conflict.title}”</span>
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  h2 {
    margin: var(--space-5) var(--space-1) var(--space-2);
    font-size: 0.85rem;
    font-weight: 650;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  h3 {
    margin: var(--space-3) 0 var(--space-1);
    font-size: 1rem;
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

  .text {
    margin: 0;
    color: var(--text-muted);
  }

  .value {
    color: var(--text-muted);
    text-align: end;
    overflow-wrap: anywhere;
  }

  small,
  .note {
    display: block;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .note {
    margin: 0 0 var(--space-3);
  }

  .note:empty {
    display: none;
  }

  .note.error,
  .problems {
    color: var(--danger);
  }

  .field input {
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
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

  .redirect {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .redirect code {
    flex: 1 1 12rem;
    overflow-wrap: anywhere;
  }

  .setup ol {
    margin: 0;
    padding-inline-start: 1.25rem;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .setup li + li {
    margin-top: var(--space-1);
  }

  .setup code {
    overflow-wrap: anywhere;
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

  .problems,
  .conflicts {
    margin: 0 0 var(--space-3);
    padding: 0;
    list-style: none;
  }

  .problems li {
    font-size: 0.85rem;
  }

  .conflicts li {
    padding: var(--space-2) 0;
    border-top: 1px solid var(--border);
  }

  .conflicts p {
    margin: 0 0 var(--space-2);
  }

  .conflict-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
