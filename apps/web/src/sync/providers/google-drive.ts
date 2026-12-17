// Google Drive RemoteStore (Drive API v3) with the `drive.file` scope: the app sees only the
// files that it created. The sync folder is a "fastscan" folder in My Drive, marked with an
// app property so the app finds it again.
//
// Drive has no conditional writes, so a conditional `put` or `delete` reads the file's version
// just before the write. Two devices that write the same file in that short window can still
// overwrite each other; the manifest digests make the result detectable (spec section 13.4).

import { authorized, type TokenSource } from "../oauth";
import { RemoteError, httpError, send, type RemoteEntry, type RemoteStore } from "../remote";

const API = "https://www.googleapis.com/drive/v3/files";
const UPLOAD = "https://www.googleapis.com/upload/drive/v3/files";
const FOLDER = "application/vnd.google-apps.folder";
const ROOT_NAME = "fastscan";
const ROOT_PROPERTY = "fastscanRoot";
const FIELDS = "id,name,mimeType,parents,version,size,appProperties";
const MAX_FILES = 50_000;

interface DriveFile {
  id: string;
  name: string;
  mimeType: string;
  parents?: string[];
  version?: string;
  size?: string;
  appProperties?: Record<string, string>;
}

function parseFile(value: unknown): DriveFile | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const raw = value as Record<string, unknown>;
  if (
    typeof raw.id !== "string" ||
    typeof raw.name !== "string" ||
    typeof raw.mimeType !== "string"
  ) {
    return undefined;
  }
  return raw as unknown as DriveFile;
}

/** A string literal for a Drive query. */
function quote(value: string): string {
  return `'${value.replace(/\\/g, "\\\\").replace(/'/g, "\\'")}'`;
}

export class GoogleDriveRemote implements RemoteStore {
  /** Path to file, from the last listing and this session's writes. */
  private readonly files = new Map<string, DriveFile>();
  /** Folder path ("" is the sync folder) to folder id. */
  private readonly folders = new Map<string, string>();

  constructor(
    private readonly tokens: TokenSource,
    private readonly fetcher: typeof fetch = fetch,
  ) {}

  private async call(url: string, init: RequestInit, what: string): Promise<Response> {
    return authorized(this.tokens, (token) => {
      const headers = new Headers(init.headers);
      headers.set("Authorization", `Bearer ${token}`);
      return send(this.fetcher, url, { ...init, headers }, what);
    });
  }

  private async json(url: string, init: RequestInit, what: string): Promise<unknown> {
    const response = await this.call(url, init, what);
    if (!response.ok) throw await httpError(response, what);
    return response.json();
  }

  /** All files that the app created and that are not in the trash. */
  private async listAll(): Promise<DriveFile[]> {
    const all: DriveFile[] = [];
    let pageToken: string | undefined;
    do {
      const url = new URL(API);
      url.search = new URLSearchParams({
        q: "trashed = false",
        spaces: "drive",
        pageSize: "1000",
        fields: `nextPageToken,files(${FIELDS})`,
        ...(pageToken ? { pageToken } : {}),
      }).toString();
      const page = (await this.json(url.href, { method: "GET" }, "list files")) as {
        files?: unknown[];
        nextPageToken?: unknown;
      };
      for (const item of page.files ?? []) {
        const file = parseFile(item);
        if (file) all.push(file);
      }
      if (all.length > MAX_FILES) throw new RemoteError("fatal", "the folder has too many files");
      pageToken = typeof page.nextPageToken === "string" ? page.nextPageToken : undefined;
    } while (pageToken);
    return all;
  }

  async list(): Promise<RemoteEntry[]> {
    this.files.clear();
    this.folders.clear();
    const all = await this.listAll();
    // The oldest root wins if there is more than one; ids sort the same way on every device.
    const roots = all
      .filter((file) => file.mimeType === FOLDER && file.appProperties?.[ROOT_PROPERTY] === "1")
      .sort((a, b) => a.id.localeCompare(b.id));
    const root = roots[0];
    if (!root) return [];
    this.folders.set("", root.id);
    const children = new Map<string, DriveFile[]>();
    for (const file of all) {
      for (const parent of file.parents ?? []) {
        const list = children.get(parent) ?? [];
        list.push(file);
        children.set(parent, list);
      }
    }
    const entries: RemoteEntry[] = [];
    const walk = (folderId: string, prefix: string, depth: number) => {
      if (depth > 8) return;
      // Drive allows two files with the same name; the lowest id wins on every device.
      const sorted = [...(children.get(folderId) ?? [])].sort((a, b) => a.id.localeCompare(b.id));
      for (const file of sorted) {
        const path = `${prefix}${file.name}`;
        if (file.mimeType === FOLDER) {
          if (this.folders.has(path)) continue;
          this.folders.set(path, file.id);
          walk(file.id, `${path}/`, depth + 1);
        } else if (!this.files.has(path)) {
          this.files.set(path, file);
          entries.push({ path, etag: file.version ?? "", size: Number(file.size ?? 0) });
        }
      }
    };
    walk(root.id, "", 0);
    return entries;
  }

  /** The file at `path`, from the listing or, if unknown, from a query. */
  private async lookup(path: string): Promise<DriveFile | undefined> {
    const known = this.files.get(path);
    if (known) return known;
    const slash = path.lastIndexOf("/");
    const parent = this.folders.get(slash < 0 ? "" : path.slice(0, slash));
    if (parent === undefined) return undefined;
    const url = new URL(API);
    url.search = new URLSearchParams({
      q: `name = ${quote(path.slice(slash + 1))} and ${quote(parent)} in parents and trashed = false`,
      spaces: "drive",
      fields: `files(${FIELDS})`,
    }).toString();
    const result = (await this.json(url.href, { method: "GET" }, `find ${path}`)) as {
      files?: unknown[];
    };
    const file = (result.files ?? []).map(parseFile).find((item) => item !== undefined);
    if (file) this.files.set(path, file);
    return file;
  }

  /** The current version, read from Drive just before a conditional write. */
  private async version(file: DriveFile): Promise<string | undefined> {
    const url = `${API}/${encodeURIComponent(file.id)}?fields=version,trashed`;
    const response = await this.call(url, { method: "GET" }, "read version");
    if (response.status === 404) return undefined;
    if (!response.ok) throw await httpError(response, "read version");
    const raw = (await response.json()) as { version?: unknown; trashed?: unknown };
    return raw.trashed === true ? undefined : String(raw.version ?? "");
  }

  async get(path: string) {
    const file = await this.lookup(path);
    if (!file) throw new RemoteError("notFound", `${path}: not found`);
    // The version is read before the content, so a change in between is seen at the next sync.
    const etag = (await this.version(file)) ?? "";
    const response = await this.call(
      `${API}/${encodeURIComponent(file.id)}?alt=media`,
      { method: "GET" },
      `download ${path}`,
    );
    if (!response.ok) throw await httpError(response, `download ${path}`);
    return { data: await response.blob(), etag };
  }

  private async createFolder(
    name: string,
    parent: string | undefined,
    root: boolean,
  ): Promise<string> {
    const metadata: Record<string, unknown> = { name, mimeType: FOLDER };
    if (parent) metadata.parents = [parent];
    if (root) metadata.appProperties = { [ROOT_PROPERTY]: "1" };
    const created = (await this.json(
      `${API}?fields=id`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json; charset=UTF-8" },
        body: JSON.stringify(metadata),
      },
      `create folder ${name}`,
    )) as { id?: unknown };
    if (typeof created.id !== "string")
      throw new RemoteError("fatal", "Drive returned no folder id");
    return created.id;
  }

  private async folderOf(path: string): Promise<string> {
    let root = this.folders.get("");
    if (root === undefined) {
      root = await this.createFolder(ROOT_NAME, undefined, true);
      this.folders.set("", root);
    }
    const parts = path.split("/").slice(0, -1);
    let current = root;
    for (let i = 0; i < parts.length; i++) {
      const dir = parts.slice(0, i + 1).join("/");
      let id = this.folders.get(dir);
      if (id === undefined) {
        id = await this.createFolder(parts[i]!, current, false);
        this.folders.set(dir, id);
      }
      current = id;
    }
    return current;
  }

  async put(path: string, data: Blob, ifMatch?: string | null): Promise<string> {
    const existing = await this.lookup(path);
    const current = existing ? await this.version(existing) : undefined;
    if (ifMatch === null && current !== undefined)
      throw new RemoteError("precondition", `${path}: exists`);
    if (typeof ifMatch === "string" && current !== ifMatch) {
      throw new RemoteError("precondition", `${path}: changed`);
    }
    let response: Response;
    if (existing && current !== undefined) {
      response = await this.call(
        `${UPLOAD}/${encodeURIComponent(existing.id)}?uploadType=media&fields=${FIELDS}`,
        {
          method: "PATCH",
          headers: { "Content-Type": data.type || "application/octet-stream" },
          body: data,
        },
        `upload ${path}`,
      );
    } else {
      const parent = await this.folderOf(path);
      const boundary = `fastscan-${crypto.randomUUID()}`;
      const name = path.slice(path.lastIndexOf("/") + 1);
      const body = new Blob([
        `--${boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n`,
        JSON.stringify({ name, parents: [parent] }),
        `\r\n--${boundary}\r\nContent-Type: ${data.type || "application/octet-stream"}\r\n\r\n`,
        data,
        `\r\n--${boundary}--`,
      ]);
      response = await this.call(
        `${UPLOAD}?uploadType=multipart&fields=${FIELDS}`,
        {
          method: "POST",
          headers: { "Content-Type": `multipart/related; boundary=${boundary}` },
          body,
        },
        `upload ${path}`,
      );
    }
    if (!response.ok) throw await httpError(response, `upload ${path}`);
    const file = parseFile(await response.json());
    if (!file) throw new RemoteError("fatal", "Drive returned no file");
    this.files.set(path, file);
    return String(file.version ?? "");
  }

  async delete(path: string, ifMatch?: string): Promise<void> {
    const file = await this.lookup(path);
    if (!file) return;
    if (ifMatch !== undefined) {
      const current = await this.version(file);
      if (current === undefined) return;
      if (current !== ifMatch) throw new RemoteError("precondition", `${path}: changed`);
    }
    const response = await this.call(
      `${API}/${encodeURIComponent(file.id)}`,
      { method: "DELETE" },
      `delete ${path}`,
    );
    this.files.delete(path);
    if (response.status === 404 || response.ok) return;
    throw await httpError(response, `delete ${path}`);
  }
}

/** Revokes the token at Google. A failure does not stop the disconnection. */
export async function revokeGoogle(token: string, fetcher: typeof fetch = fetch): Promise<void> {
  await send(
    fetcher,
    "https://oauth2.googleapis.com/revoke",
    {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: new URLSearchParams({ token }).toString(),
    },
    "revoke",
  );
}
