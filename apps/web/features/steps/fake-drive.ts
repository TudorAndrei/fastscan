// A small in-memory Google Drive (API v3) for the sync feature: only the calls that
// src/sync/providers/google-drive.ts makes. Every call needs an access token from the fake
// sign-in server (fake-oauth.ts); without a valid one the answer is HTTP 401.

import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import type { FakeOAuth } from "./fake-oauth";

export const FOLDER = "application/vnd.google-apps.folder";

export interface DriveFile {
  id: string;
  name: string;
  mimeType: string;
  parents: string[];
  version: string;
  appProperties?: Record<string, string>;
  data: Buffer;
}

async function body(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

function json(response: ServerResponse, status: number, value: unknown): void {
  response.writeHead(status, { "Content-Type": "application/json; charset=UTF-8" });
  response.end(JSON.stringify(value));
}

/** The metadata part and the content part of a multipart/related upload. */
function multipart(data: Buffer, contentType: string): { metadata: unknown; content: Buffer } {
  const boundary = /boundary=([^;]+)/.exec(contentType)?.[1];
  if (!boundary) throw new Error("no multipart boundary");
  const delimiter = Buffer.from(`--${boundary}`);
  const parts: Buffer[] = [];
  let start = data.indexOf(delimiter);
  while (start >= 0) {
    const next = data.indexOf(delimiter, start + delimiter.length);
    if (next < 0) break;
    // Each part is "\r\n<headers>\r\n\r\n<content>\r\n" between two delimiters.
    const part = data.subarray(start + delimiter.length + 2, next - 2);
    parts.push(part.subarray(part.indexOf("\r\n\r\n") + 4));
    start = next;
  }
  if (parts.length !== 2) throw new Error(`multipart upload with ${parts.length} parts`);
  return { metadata: JSON.parse(parts[0]!.toString("utf8")), content: parts[1]! };
}

export class FakeDrive {
  /** Every file and folder of the account, by id. The app sees only what it created. */
  readonly files = new Map<string, DriveFile>();
  private server: Server | undefined;
  private counter = 0;

  constructor(private readonly oauth: FakeOAuth) {}

  async start(): Promise<void> {
    this.server = createServer((request, response) => {
      this.handle(request, response).catch((error: unknown) => {
        json(response, 500, { error: { code: 500, message: String(error) } });
      });
    });
    await new Promise<void>((resolve, reject) => {
      this.server!.once("error", reject);
      this.server!.listen(0, "127.0.0.1", resolve);
    });
  }

  async stop(): Promise<void> {
    await new Promise<void>((resolve) => {
      this.server?.closeAllConnections();
      this.server?.close(() => resolve());
    });
  }

  get origin(): string {
    const address = this.server?.address();
    if (!address || typeof address === "string") throw new Error("the fake Drive is not running");
    return `http://127.0.0.1:${address.port}`;
  }

  /** The path of a file below the sync folder, as the app names it. */
  path(file: DriveFile): string {
    const names = [file.name];
    let parent = this.files.get(file.parents[0] ?? "");
    while (parent && parent.appProperties?.fastscanRoot !== "1") {
      names.unshift(parent.name);
      parent = this.files.get(parent.parents[0] ?? "");
    }
    return names.join("/");
  }

  /** Text of the files below the sync folder, by path. */
  documents(): Map<string, string> {
    const result = new Map<string, string>();
    for (const file of this.files.values()) {
      if (file.mimeType !== FOLDER) result.set(this.path(file), file.data.toString("utf8"));
    }
    return result;
  }

  private metadata(file: DriveFile): Record<string, unknown> {
    const { data, ...rest } = file;
    return { ...rest, size: String(data.length) };
  }

  private nextVersion(): string {
    return String(++this.counter);
  }

  private create(metadata: Record<string, unknown>, data: Buffer): DriveFile {
    const file: DriveFile = {
      id: `id-${String(++this.counter).padStart(6, "0")}`,
      name: String(metadata.name),
      mimeType: typeof metadata.mimeType === "string" ? metadata.mimeType : "application/pdf",
      parents: Array.isArray(metadata.parents) ? metadata.parents.map(String) : ["root"],
      version: this.nextVersion(),
      data,
    };
    if (typeof metadata.appProperties === "object" && metadata.appProperties !== null) {
      file.appProperties = metadata.appProperties as Record<string, string>;
    }
    this.files.set(file.id, file);
    return file;
  }

  /** The two queries that the app sends: all files, or one name in one folder. */
  private query(q: string): DriveFile[] {
    const all = [...this.files.values()].sort((a, b) => a.id.localeCompare(b.id));
    if (q === "trashed = false") return all;
    const match = /^name = '((?:[^'\\]|\\.)*)' and '([^']*)' in parents and trashed = false$/.exec(
      q,
    );
    if (!match) throw new Error(`query not supported: ${q}`);
    const name = match[1]!.replace(/\\(.)/g, "$1");
    return all.filter((file) => file.name === name && file.parents.includes(match[2]!));
  }

  private async handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
    response.setHeader("Access-Control-Allow-Origin", request.headers.origin ?? "*");
    response.setHeader("Vary", "Origin");
    response.setHeader("Access-Control-Allow-Methods", "GET, POST, PATCH, DELETE, OPTIONS");
    response.setHeader("Access-Control-Allow-Headers", "Authorization, Content-Type");
    if (request.method === "OPTIONS") {
      response.writeHead(204).end();
      return;
    }
    if (!this.oauth.accepts(request.headers.authorization)) {
      json(response, 401, { error: { code: 401, message: "Invalid Credentials" } });
      return;
    }
    const url = new URL(request.url ?? "/", this.origin);
    const route = /^(\/upload)?\/drive\/v3\/files(?:\/([^/]+))?$/.exec(url.pathname);
    if (!route) {
      json(response, 404, { error: { code: 404, message: "Not Found" } });
      return;
    }
    const upload = route[1] !== undefined;
    const id = route[2] === undefined ? undefined : decodeURIComponent(route[2]);
    const file = id === undefined ? undefined : this.files.get(id);
    if (id !== undefined && !file) {
      json(response, 404, { error: { code: 404, message: `File not found: ${id}` } });
      return;
    }

    if (request.method === "GET" && !file) {
      const files = this.query(url.searchParams.get("q") ?? "");
      const size = Number(url.searchParams.get("pageSize") ?? 100);
      const offset = Number(url.searchParams.get("pageToken") ?? 0);
      const page = files.slice(offset, offset + size);
      json(response, 200, {
        files: page.map((item) => this.metadata(item)),
        ...(offset + size < files.length ? { nextPageToken: String(offset + size) } : {}),
      });
    } else if (request.method === "GET" && file) {
      if (url.searchParams.get("alt") === "media") {
        response.writeHead(200, { "Content-Type": file.mimeType }).end(file.data);
      } else {
        json(response, 200, { ...this.metadata(file), trashed: false });
      }
    } else if (request.method === "POST" && !upload && !file) {
      const metadata = JSON.parse((await body(request)).toString("utf8")) as Record<
        string,
        unknown
      >;
      json(response, 200, this.metadata(this.create(metadata, Buffer.alloc(0))));
    } else if (request.method === "POST" && upload && !file) {
      if (url.searchParams.get("uploadType") !== "multipart") throw new Error("not multipart");
      const { metadata, content } = multipart(
        await body(request),
        request.headers["content-type"] ?? "",
      );
      json(response, 200, this.metadata(this.create(metadata as Record<string, unknown>, content)));
    } else if (request.method === "PATCH" && upload && file) {
      file.data = await body(request);
      file.version = this.nextVersion();
      json(response, 200, this.metadata(file));
    } else if (request.method === "DELETE" && file) {
      this.files.delete(file.id);
      response.writeHead(204).end();
    } else {
      json(response, 405, { error: { code: 405, message: "Method not allowed" } });
    }
  }
}
