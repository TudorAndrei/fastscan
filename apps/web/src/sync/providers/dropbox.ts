// Dropbox RemoteStore (API v2) with App folder access: paths are relative to the app's own
// folder (Apps/<app name>), and the app sees nothing else. The etag is the file's `rev`.

import { authorized, type TokenSource } from "../oauth";
import { RemoteError, httpError, send, type RemoteEntry, type RemoteStore } from "../remote";

const API = "https://api.dropboxapi.com/2";
const CONTENT = "https://content.dropboxapi.com/2";
const MAX_FILES = 50_000;

/** JSON for the Dropbox-API-Arg header: characters above 0x7E are escaped. */
export function headerJson(value: unknown): string {
  return JSON.stringify(value).replace(
    /[\u007f-\uffff]/g,
    (char) => `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}`,
  );
}

/** The error summary of a Dropbox 409 response, such as "path/not_found/..". */
async function errorSummary(response: Response): Promise<string> {
  try {
    const raw = (await response.json()) as { error_summary?: unknown };
    return typeof raw.error_summary === "string" ? raw.error_summary : "";
  } catch {
    return "";
  }
}

function isNotFound(summary: string): boolean {
  return /^(path|path_lookup)\/not_found/.test(summary);
}

export class DropboxRemote implements RemoteStore {
  constructor(
    private readonly tokens: TokenSource,
    private readonly fetcher: typeof fetch = fetch,
  ) {}

  private call(url: string, init: RequestInit, what: string): Promise<Response> {
    return authorized(this.tokens, (token) => {
      const headers = new Headers(init.headers);
      headers.set("Authorization", `Bearer ${token}`);
      return send(this.fetcher, url, { ...init, headers }, what);
    });
  }

  private rpc(endpoint: string, body: unknown, what: string): Promise<Response> {
    return this.call(
      `${API}/${endpoint}`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      },
      what,
    );
  }

  async list(): Promise<RemoteEntry[]> {
    const entries: RemoteEntry[] = [];
    let response = await this.rpc(
      "files/list_folder",
      { path: "", recursive: true, include_deleted: false, limit: 2000 },
      "list files",
    );
    for (;;) {
      if (response.status === 409 && isNotFound(await errorSummary(response.clone()))) return [];
      if (!response.ok) throw await httpError(response, "list files");
      const page = (await response.json()) as {
        entries?: unknown[];
        cursor?: unknown;
        has_more?: unknown;
      };
      for (const item of page.entries ?? []) {
        const entry = item as Record<string, unknown>;
        if (entry[".tag"] !== "file") continue;
        if (typeof entry.path_display !== "string" || typeof entry.rev !== "string") continue;
        entries.push({
          path: entry.path_display.replace(/^\//, ""),
          etag: entry.rev,
          size: typeof entry.size === "number" ? entry.size : 0,
        });
      }
      if (entries.length > MAX_FILES)
        throw new RemoteError("fatal", "the folder has too many files");
      if (page.has_more !== true || typeof page.cursor !== "string") return entries;
      response = await this.rpc(
        "files/list_folder/continue",
        { cursor: page.cursor },
        "list files",
      );
    }
  }

  async get(path: string) {
    const response = await this.call(
      `${CONTENT}/files/download`,
      { method: "POST", headers: { "Dropbox-API-Arg": headerJson({ path: `/${path}` }) } },
      `download ${path}`,
    );
    if (response.status === 409) {
      const summary = await errorSummary(response);
      throw new RemoteError(
        isNotFound(summary) ? "notFound" : "fatal",
        `download ${path}: ${summary}`,
      );
    }
    if (!response.ok) throw await httpError(response, `download ${path}`);
    let rev: unknown;
    try {
      rev = (JSON.parse(response.headers.get("Dropbox-API-Result") ?? "{}") as { rev?: unknown })
        .rev;
    } catch {
      rev = undefined;
    }
    if (typeof rev !== "string") throw new RemoteError("fatal", `download ${path}: no revision`);
    return { data: await response.blob(), etag: rev };
  }

  async put(path: string, data: Blob, ifMatch?: string | null): Promise<string> {
    const mode =
      ifMatch === null
        ? "add"
        : ifMatch === undefined
          ? "overwrite"
          : { ".tag": "update", update: ifMatch };
    const response = await this.call(
      `${CONTENT}/files/upload`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/octet-stream",
          "Dropbox-API-Arg": headerJson({
            path: `/${path}`,
            mode,
            autorename: false,
            mute: true,
            strict_conflict: true,
          }),
        },
        body: data,
      },
      `upload ${path}`,
    );
    if (response.status === 409) {
      const summary = await errorSummary(response);
      const conflict = summary.startsWith("path/conflict");
      throw new RemoteError(conflict ? "precondition" : "fatal", `upload ${path}: ${summary}`);
    }
    if (!response.ok) throw await httpError(response, `upload ${path}`);
    const metadata = (await response.json()) as { rev?: unknown };
    if (typeof metadata.rev !== "string")
      throw new RemoteError("fatal", `upload ${path}: no revision`);
    return metadata.rev;
  }

  async delete(path: string, ifMatch?: string): Promise<void> {
    const response = await this.rpc(
      "files/delete_v2",
      { path: `/${path}`, ...(ifMatch !== undefined ? { parent_rev: ifMatch } : {}) },
      `delete ${path}`,
    );
    if (response.ok) return;
    if (response.status === 409) {
      const summary = await errorSummary(response);
      if (isNotFound(summary)) return;
      throw new RemoteError(
        ifMatch !== undefined ? "precondition" : "fatal",
        `delete ${path}: ${summary}`,
      );
    }
    throw await httpError(response, `delete ${path}`);
  }
}

/** Revokes the access token at Dropbox. */
export async function revokeDropbox(token: string, fetcher: typeof fetch = fetch): Promise<void> {
  await send(
    fetcher,
    `${API}/auth/token/revoke`,
    { method: "POST", headers: { Authorization: `Bearer ${token}` } },
    "revoke",
  );
}
