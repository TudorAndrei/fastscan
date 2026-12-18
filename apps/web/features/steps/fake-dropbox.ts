// A small in-memory Dropbox (API v2, App folder) for the sync feature: only the calls that
// src/sync/providers/dropbox.ts makes. The RPC host is served under /api, the content host
// under /content. Every call needs an access token from the fake sign-in server
// (fake-oauth.ts); without a valid one the answer is HTTP 401.

import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import type { FakeOAuth } from "./fake-oauth";

interface DropboxFile {
  /** The path as the app wrote it, with a leading "/". */
  pathDisplay: string;
  rev: string;
  data: Buffer;
}

async function body(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

function json(response: ServerResponse, status: number, value: unknown): void {
  response.writeHead(status, { "Content-Type": "application/json" });
  response.end(JSON.stringify(value));
}

/** A Dropbox route error: HTTP 409 with an error summary. */
function routeError(response: ServerResponse, summary: string): void {
  json(response, 409, { error_summary: summary, error: { ".tag": summary.split("/")[0] } });
}

function argument(request: IncomingMessage): Record<string, unknown> {
  return JSON.parse(String(request.headers["dropbox-api-arg"] ?? "{}")) as Record<string, unknown>;
}

export class FakeDropbox {
  /** The files in the app folder, by lower-case path: Dropbox paths ignore case. */
  readonly files = new Map<string, DropboxFile>();
  private server: Server | undefined;
  private counter = 0;

  constructor(private readonly oauth: FakeOAuth) {}

  async start(): Promise<void> {
    this.server = createServer((request, response) => {
      this.handle(request, response).catch((error: unknown) => {
        json(response, 500, { error_summary: String(error) });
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
    if (!address || typeof address === "string") throw new Error("the fake Dropbox is not running");
    return `http://127.0.0.1:${address.port}`;
  }

  /** Text of the files in the app folder, by path without the leading "/". */
  documents(): Map<string, string> {
    return new Map(
      [...this.files.values()].map((file) => [
        file.pathDisplay.slice(1),
        file.data.toString("utf8"),
      ]),
    );
  }

  private nextRev(): string {
    return `015${(++this.counter).toString(16).padStart(9, "0")}`;
  }

  private metadata(file: DropboxFile): Record<string, unknown> {
    const name = file.pathDisplay.slice(file.pathDisplay.lastIndexOf("/") + 1);
    return {
      ".tag": "file",
      name,
      path_lower: file.pathDisplay.toLowerCase(),
      path_display: file.pathDisplay,
      rev: file.rev,
      size: file.data.length,
    };
  }

  /** Files, then a page of at most `limit` entries from `offset`, with a cursor for the rest. */
  private listPage(offset: number, limit: number): Record<string, unknown> {
    const all = [...this.files.values()].sort((a, b) => a.pathDisplay.localeCompare(b.pathDisplay));
    const end = offset + limit;
    return {
      entries: all.slice(offset, end).map((file) => this.metadata(file)),
      cursor: `${end}:${limit}`,
      has_more: end < all.length,
    };
  }

  private async handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
    response.setHeader("Access-Control-Allow-Origin", request.headers.origin ?? "*");
    response.setHeader("Vary", "Origin");
    response.setHeader("Access-Control-Allow-Methods", "POST, OPTIONS");
    response.setHeader(
      "Access-Control-Allow-Headers",
      "Authorization, Content-Type, Dropbox-API-Arg",
    );
    response.setHeader("Access-Control-Expose-Headers", "Dropbox-API-Result");
    if (request.method === "OPTIONS") {
      response.writeHead(204).end();
      return;
    }
    if (request.method !== "POST") {
      json(response, 405, { error_summary: "method not allowed" });
      return;
    }
    if (!this.oauth.accepts(request.headers.authorization)) {
      json(response, 401, {
        error_summary: "expired_access_token/",
        error: { ".tag": "expired_access_token" },
      });
      return;
    }
    const endpoint = new URL(request.url ?? "/", this.origin).pathname;
    const data = await body(request);
    const rpc = () => JSON.parse(data.toString("utf8") || "null") as Record<string, unknown>;

    switch (endpoint) {
      case "/api/2/files/list_folder": {
        const { path, recursive } = rpc();
        if (path !== "" || recursive !== true) throw new Error("only the recursive root listing");
        json(response, 200, this.listPage(0, Number(rpc().limit ?? 2000)));
        return;
      }
      case "/api/2/files/list_folder/continue": {
        const [offset, limit] = String(rpc().cursor).split(":").map(Number);
        json(response, 200, this.listPage(offset!, limit!));
        return;
      }
      case "/content/2/files/download": {
        const path = String(argument(request).path);
        const file = this.files.get(path.toLowerCase());
        if (!file) {
          routeError(response, "path/not_found/..");
          return;
        }
        response.writeHead(200, {
          "Content-Type": "application/octet-stream",
          "Dropbox-API-Result": JSON.stringify(this.metadata(file)),
        });
        response.end(file.data);
        return;
      }
      case "/content/2/files/upload": {
        const arg = argument(request);
        const path = String(arg.path);
        const existing = this.files.get(path.toLowerCase());
        const mode = arg.mode as string | { ".tag": string; update: string };
        const conflict =
          (mode === "add" && existing !== undefined) ||
          (typeof mode === "object" && existing?.rev !== mode.update);
        if (conflict) {
          routeError(response, "path/conflict/file/..");
          return;
        }
        const file: DropboxFile = { pathDisplay: path, rev: this.nextRev(), data };
        this.files.set(path.toLowerCase(), file);
        json(response, 200, this.metadata(file));
        return;
      }
      case "/api/2/files/delete_v2": {
        const { path, parent_rev: parentRev } = rpc();
        const file = this.files.get(String(path).toLowerCase());
        if (!file) {
          routeError(response, "path_lookup/not_found/..");
          return;
        }
        if (parentRev !== undefined && parentRev !== file.rev) {
          routeError(response, "path_write/conflict/file/..");
          return;
        }
        this.files.delete(String(path).toLowerCase());
        json(response, 200, { metadata: this.metadata(file) });
        return;
      }
      case "/api/2/auth/token/revoke": {
        this.oauth.revoke(String(request.headers.authorization).replace(/^Bearer /, ""));
        json(response, 200, null);
        return;
      }
      default:
        json(response, 400, { error_summary: `unknown endpoint ${endpoint}` });
    }
  }
}
