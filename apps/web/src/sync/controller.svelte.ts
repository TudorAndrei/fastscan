// Sync state for the interface, and when to sync (spec section 13.4).
//
// After the user connects a provider, the app syncs when it starts, when the device comes
// online, when the app becomes visible again, every ten minutes, and when the user asks.
// Offline, local changes simply wait: the engine finds them at the next run.

import { version as appVersion } from "../../package.json";
import { makeThumbnail } from "../lib/thumbnail";
import { scanner } from "../scanner/client";
import { documentStore } from "../storage";
import {
  loadOAuthClients,
  saveOAuthClient,
  validateClientId,
  validateWebDavUrl,
  type OAuthClients,
  type ProviderId,
} from "./config";
import {
  clientChangeEnds,
  createRemote,
  deleteConnection,
  loadConnection,
  revoke,
  saveConnection,
  type Connection,
} from "./connection";
import { pendingChanges, synchronize, type SyncProblem } from "./engine";
import {
  completeAuthorization,
  isAuthorizationReturn,
  oauthProvider,
  startAuthorization,
  type OAuthProviderId,
} from "./oauth";
import { RemoteError } from "./remote";
import { idbSyncState, openSyncDb, type SyncConflict } from "./state";
import type { WebDavConfig } from "./providers/webdav";

const INTERVAL_MS = 10 * 60 * 1000;
const VISIBLE_AGAIN_MS = 2 * 60 * 1000;

export type SyncStatus = "idle" | "syncing" | "offline" | "error";

interface SyncView {
  ready: boolean;
  provider: ProviderId | null;
  /** The WebDAV folder, for display. */
  detail: string | null;
  status: SyncStatus;
  message: string | null;
  lastSync: Date | null;
  pending: number;
  conflicts: SyncConflict[];
  problems: SyncProblem[];
  /** The Google client id and Dropbox app key that the user entered. */
  clients: OAuthClients;
}

const view = $state<SyncView>({
  ready: false,
  provider: null,
  detail: null,
  status: "idle",
  message: null,
  lastSync: null,
  pending: 0,
  conflicts: [],
  problems: [],
  clients: {},
});

let database: ReturnType<typeof openSyncDb> | undefined;
const db = () => (database ??= openSyncDb());
const state = () => idbSyncState(db());
const local = () => documentStore.syncReplica(makeThumbnail);

let connection: Connection | undefined;
let running: Promise<void> | undefined;
let started = false;

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The app's own URL: the redirect URI that the user registers in their Google or Dropbox app. */
export function redirectUri(): string {
  return new URL(import.meta.env.BASE_URL, location.origin).href;
}

function show(next: Connection | undefined): void {
  connection = next;
  view.provider = next?.provider ?? null;
  view.detail =
    next?.provider === "webdav" ? `${next.username} at ${new URL(next.url).host}` : null;
}

async function save(next: Connection): Promise<void> {
  connection = next;
  await saveConnection(db(), next);
}

async function refresh(): Promise<void> {
  try {
    const store = state();
    const [pending, conflicts, lastSync] = await Promise.all([
      pendingChanges(local(), store),
      store.listConflicts(),
      store.getLastSync(),
    ]);
    view.pending = pending;
    view.conflicts = conflicts.sort((a, b) => b.detectedAt.localeCompare(a.detectedAt));
    view.lastSync = lastSync ?? null;
  } catch (error) {
    console.warn("Sync state could not be read", error);
  }
}

async function engineVersion(): Promise<string> {
  try {
    return (await scanner().init()).engineVersion;
  } catch {
    return "unknown";
  }
}

async function run(): Promise<void> {
  if (!connection) return;
  if (typeof navigator !== "undefined" && navigator.onLine === false) {
    view.status = "offline";
    view.message = "Offline. Changes are synchronized when the device is online again.";
    return;
  }
  view.status = "syncing";
  view.message = null;
  try {
    const remote = createRemote(connection, save);
    const report = await synchronize({
      remote,
      local: local(),
      state: state(),
      info: { appVersion: `fastscan ${appVersion}`, engineVersion: await engineVersion() },
    });
    view.problems = report.problems;
    view.status = report.problems.length > 0 ? "error" : "idle";
    view.message =
      report.problems.length > 0
        ? `Sync finished with ${report.problems.length} ${report.problems.length === 1 ? "problem" : "problems"}. The app tries again at the next sync.`
        : "Sync complete.";
  } catch (error) {
    view.status = "error";
    view.message =
      error instanceof RemoteError && error.kind === "auth"
        ? "The storage refused the sign-in. Disconnect and connect again."
        : `Sync failed: ${message(error)}`;
  } finally {
    await refresh();
  }
}

/** Runs one sync at a time in this tab, and in one tab at a time when Web Locks exist. */
function syncNow(): Promise<void> {
  running ??= (async () => {
    try {
      if (typeof navigator !== "undefined" && navigator.locks) {
        await navigator.locks.request("fastscan-sync", run);
      } else {
        await run();
      }
    } finally {
      running = undefined;
    }
  })();
  return running;
}

function schedule(): void {
  if (started) return;
  started = true;
  window.addEventListener("online", () => void syncNow());
  document.addEventListener("visibilitychange", () => {
    const last = view.lastSync?.getTime() ?? 0;
    if (document.visibilityState === "visible" && Date.now() - last > VISIBLE_AGAIN_MS)
      void syncNow();
  });
  setInterval(() => void syncNow(), INTERVAL_MS);
}

export const sync = {
  get view(): SyncView {
    return view;
  },

  /**
   * Loads the connection, finishes an OAuth sign-in after the redirect back to the app, and
   * starts automatic sync. Returns true when the app just came back from a sign-in.
   */
  async init(): Promise<boolean> {
    let returned = false;
    const url = new URL(location.href);
    if (isAuthorizationReturn(url, sessionStorage)) {
      returned = true;
      // The code must not stay in the address bar or the history.
      history.replaceState(history.state, "", `${url.pathname}${url.hash}`);
      try {
        const result = await completeAuthorization(url, sessionStorage);
        if (result) {
          await state().clear();
          await save(result);
        }
      } catch (error) {
        view.status = "error";
        view.message = `Could not connect: ${message(error)}`;
      }
    }
    try {
      view.clients = await loadOAuthClients(db());
      show(await loadConnection(db()));
    } catch (error) {
      console.warn("Sync settings could not be read", error);
    }
    view.ready = true;
    await refresh();
    if (connection) {
      schedule();
      void syncNow();
    }
    return returned;
  },

  refresh,
  syncNow,

  /** Checks the server and the credentials with one listing, then connects. */
  async connectWebDav(config: WebDavConfig): Promise<void> {
    const next: Connection = { provider: "webdav", ...config, url: validateWebDavUrl(config.url) };
    try {
      await createRemote(next, save).list();
    } catch (error) {
      if (error instanceof RemoteError && error.kind === "auth") {
        throw new Error("The server refused the user name or the app password.");
      }
      throw new Error(
        `Could not reach the folder (${message(error)}). Check the address, and that the server allows this app (CORS).`,
      );
    }
    await state().clear();
    await save(next);
    show(next);
    schedule();
    await syncNow();
  },

  /**
   * Stores the user's client id, then goes to the provider's sign-in page; the app continues in
   * `init` after the redirect.
   */
  async connectOAuth(provider: OAuthProviderId, clientId: string): Promise<void> {
    const checked = validateClientId(provider, clientId);
    await sync.setOAuthClient(provider, checked);
    location.assign(
      await startAuthorization(oauthProvider(provider, checked), redirectUri(), sessionStorage),
    );
  },

  /**
   * Stores (or with undefined, forgets) the client id of a provider. When the app is connected
   * through that provider with another client id, it disconnects first, because the tokens
   * belong to the old client.
   */
  async setOAuthClient(provider: OAuthProviderId, clientId: string | undefined): Promise<void> {
    const checked = clientId === undefined ? undefined : validateClientId(provider, clientId);
    if (clientChangeEnds(connection, provider, checked)) await sync.disconnect();
    view.clients = await saveOAuthClient(db(), provider, checked);
  },

  /** Revokes the tokens where the provider allows it, then deletes the credentials and sync state. */
  async disconnect(): Promise<void> {
    const current = connection;
    if (current) await revoke(current).catch(() => undefined);
    await deleteConnection(db());
    await state().clear();
    show(undefined);
    view.status = "idle";
    view.message = "Disconnected. Your documents stay on this device.";
    view.problems = [];
    await refresh();
  },

  async dismiss(conflictId: string): Promise<void> {
    await state().removeConflict(conflictId);
    await refresh();
  },
};
