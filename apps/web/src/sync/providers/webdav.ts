// WebDAV RemoteStore (RFC 4918), for Nextcloud, ownCloud and other WebDAV servers.
//
// The browser calls the server directly, so the server must allow this app's origin with CORS:
// methods PROPFIND, GET, PUT, DELETE, MKCOL; request headers Authorization, Content-Type, Depth,
// If-Match, If-None-Match; and it must expose the ETag response header (spec section 13.4).

import { RemoteError, httpError, send, type RemoteEntry, type RemoteStore } from "../remote";

export interface WebDavConfig {
  /** URL of the sync folder, for example https://cloud.example.org/remote.php/dav/files/me/fastscan/ */
  url: string;
  username: string;
  /** An app password, not the account password. */
  password: string;
}

/** Limits for untrusted PROPFIND responses. */
const MAX_LISTING_BYTES = 16 * 1024 ** 2;
const MAX_ENTRIES = 50_000;

const PROPFIND_BODY =
  '<?xml version="1.0" encoding="utf-8"?>' +
  '<d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:getetag/><d:getcontentlength/></d:prop></d:propfind>';

function decodeXml(text: string): string {
  return text.replace(/&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos);/gi, (_, entity: string) => {
    const lower = entity.toLowerCase();
    if (lower === "amp") return "&";
    if (lower === "lt") return "<";
    if (lower === "gt") return ">";
    if (lower === "quot") return '"';
    if (lower === "apos") return "'";
    const code = lower.startsWith("#x")
      ? parseInt(lower.slice(2), 16)
      : parseInt(lower.slice(1), 10);
    return Number.isFinite(code) && code <= 0x10ffff ? String.fromCodePoint(code) : "";
  });
}

/** Elements in any namespace prefix: `<d:href>`, `<D:href>` or `<href>`. */
function elements(xml: string, name: string): string[] {
  const pattern = new RegExp(
    `<(?:[\\w.-]+:)?${name}\\b[^>]*>([\\s\\S]*?)</(?:[\\w.-]+:)?${name}>`,
    "gi",
  );
  return [...xml.matchAll(pattern)].map((match) => match[1] ?? "");
}

function hasElement(xml: string, name: string): boolean {
  return new RegExp(`<(?:[\\w.-]+:)?${name}\\b`, "i").test(xml);
}

export interface DavResource {
  href: string;
  collection: boolean;
  etag?: string;
  size?: number;
}

/** Parses a 207 Multi-Status response. Only properties with status 200 count. */
export function parseMultistatus(xml: string): DavResource[] {
  const resources: DavResource[] = [];
  for (const response of elements(xml, "response")) {
    const href = elements(response, "href")[0];
    if (href === undefined) continue;
    const resource: DavResource = { href: decodeXml(href.trim()), collection: false };
    for (const propstat of elements(response, "propstat")) {
      const status = elements(propstat, "status")[0] ?? "";
      if (!/\s200\s/.test(` ${status} `)) continue;
      if (hasElement(propstat, "collection")) resource.collection = true;
      const etag = elements(propstat, "getetag")[0];
      if (etag !== undefined && etag.trim() !== "") resource.etag = decodeXml(etag.trim());
      const size = Number(elements(propstat, "getcontentlength")[0]);
      if (Number.isInteger(size) && size >= 0) resource.size = size;
    }
    resources.push(resource);
  }
  return resources;
}

function encodePath(path: string): string {
  return path.split("/").map(encodeURIComponent).join("/");
}

export class WebDavRemote implements RemoteStore {
  private readonly root: URL;
  private readonly authorization: string;
  /** Directories that exist (relative paths, "" is the sync folder). */
  private readonly directories = new Set<string>();

  constructor(
    config: WebDavConfig,
    private readonly fetcher: typeof fetch = fetch,
  ) {
    const url = new URL(config.url);
    if (!url.pathname.endsWith("/")) url.pathname += "/";
    url.search = "";
    url.hash = "";
    this.root = url;
    const credentials = new TextEncoder().encode(`${config.username}:${config.password}`);
    let binary = "";
    for (const byte of credentials) binary += String.fromCharCode(byte);
    this.authorization = `Basic ${btoa(binary)}`;
  }

  private url(path: string): string {
    return new URL(encodePath(path), this.root).href;
  }

  private request(path: string, init: RequestInit, what: string): Promise<Response> {
    const headers = new Headers(init.headers);
    headers.set("Authorization", this.authorization);
    return send(this.fetcher, this.url(path), { ...init, headers, credentials: "omit" }, what);
  }

  private async propfind(
    path: string,
    depth: "0" | "1" | "infinity",
  ): Promise<DavResource[] | undefined> {
    const response = await this.request(
      path,
      {
        method: "PROPFIND",
        headers: { Depth: depth, "Content-Type": "application/xml; charset=utf-8" },
        body: PROPFIND_BODY,
      },
      `list ${path || "/"}`,
    );
    if (response.status === 404) return undefined;
    if (
      depth === "infinity" &&
      (response.status === 403 || response.status === 501 || response.status === 400)
    ) {
      // The server does not allow infinite depth (for example Nextcloud by default).
      return [];
    }
    if (response.status !== 207) throw await httpError(response, `list ${path || "/"}`);
    const length = Number(response.headers.get("Content-Length"));
    if (Number.isFinite(length) && length > MAX_LISTING_BYTES) {
      throw new RemoteError("fatal", "the folder listing is too large");
    }
    const text = await response.text();
    if (text.length > MAX_LISTING_BYTES)
      throw new RemoteError("fatal", "the folder listing is too large");
    return parseMultistatus(text);
  }

  /** The path of an href relative to the sync folder, or undefined when it is outside. */
  private relative(href: string): string | undefined {
    let pathname: string;
    try {
      pathname = decodeURIComponent(new URL(href, this.root).pathname);
    } catch {
      return undefined;
    }
    const rootPath = decodeURIComponent(this.root.pathname);
    if (!pathname.startsWith(rootPath)) return undefined;
    return pathname.slice(rootPath.length).replace(/\/$/, "");
  }

  async list(): Promise<RemoteEntry[]> {
    const files: RemoteEntry[] = [];
    const add = (resources: DavResource[], queue: string[] | undefined) => {
      for (const resource of resources) {
        const path = this.relative(resource.href);
        if (path === undefined) continue;
        if (resource.collection) {
          if (!this.directories.has(path)) {
            this.directories.add(path);
            if (queue && path !== "") queue.push(path);
          }
        } else if (path !== "") {
          if (resource.etag === undefined) throw new RemoteError("fatal", `${path} has no ETag`);
          files.push({ path, etag: resource.etag, size: resource.size ?? 0 });
        }
        if (files.length > MAX_ENTRIES)
          throw new RemoteError("fatal", "the folder has too many files");
      }
    };
    this.directories.clear();
    const all = await this.propfind("", "infinity");
    if (all === undefined) return [];
    if (all.length > 0) {
      // RFC 4918 9.1: a server supports infinite depth or refuses it with 403.
      add(all, undefined);
      return files;
    }
    // One level at a time.
    const queue = [""];
    this.directories.clear();
    while (queue.length > 0) {
      const dir = queue.shift()!;
      const resources = await this.propfind(dir === "" ? "" : `${dir}/`, "1");
      if (resources === undefined) {
        if (dir === "") return [];
        continue;
      }
      add(resources, queue);
    }
    return files;
  }

  async get(path: string) {
    const response = await this.request(path, { method: "GET" }, `download ${path}`);
    if (!response.ok) throw await httpError(response, `download ${path}`);
    const etag = response.headers.get("ETag");
    if (!etag) {
      throw new RemoteError(
        "fatal",
        "the server does not expose the ETag header (check its CORS settings)",
      );
    }
    return { data: await response.blob(), etag };
  }

  /** Creates the parent directories of `path`. */
  private async mkdirs(path: string): Promise<void> {
    const parts = path.split("/").slice(0, -1);
    const dirs = [""];
    for (let i = 1; i <= parts.length; i++) dirs.push(parts.slice(0, i).join("/"));
    for (const dir of dirs) {
      if (this.directories.has(dir)) continue;
      const response = await this.request(
        dir === "" ? "" : `${dir}/`,
        { method: "MKCOL" },
        `create folder ${dir || "/"}`,
      );
      // 405: it exists already.
      if (!response.ok && response.status !== 405)
        throw await httpError(response, `create folder ${dir || "/"}`);
      this.directories.add(dir);
    }
  }

  async put(path: string, data: Blob, ifMatch?: string | null): Promise<string> {
    await this.mkdirs(path);
    const headers: Record<string, string> = {
      "Content-Type": data.type || "application/octet-stream",
    };
    if (ifMatch === null) headers["If-None-Match"] = "*";
    else if (ifMatch !== undefined) headers["If-Match"] = ifMatch;
    const response = await this.request(
      path,
      { method: "PUT", headers, body: data },
      `upload ${path}`,
    );
    if (response.status === 412) throw new RemoteError("precondition", `upload ${path}: changed`);
    if (!response.ok) throw await httpError(response, `upload ${path}`);
    const etag = response.headers.get("ETag");
    if (etag) return etag;
    // Some servers send no ETag on PUT; read it.
    const [resource] = (await this.propfind(path, "0")) ?? [];
    if (!resource?.etag) throw new RemoteError("fatal", `${path} has no ETag`);
    return resource.etag;
  }

  async delete(path: string, ifMatch?: string): Promise<void> {
    const headers: Record<string, string> = {};
    if (ifMatch !== undefined) headers["If-Match"] = ifMatch;
    const response = await this.request(path, { method: "DELETE", headers }, `delete ${path}`);
    if (response.status === 404) return;
    if (response.status === 412) throw new RemoteError("precondition", `delete ${path}: changed`);
    if (!response.ok) throw await httpError(response, `delete ${path}`);
  }
}
