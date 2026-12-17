// A small in-memory WebDAV server for the sync feature: PROPFIND, GET, PUT, DELETE and MKCOL
// with ETags, conditional requests, Basic authentication and CORS, as a Nextcloud server set up
// for the app would answer (spec section 13.4).

import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";

/** Must match VITE_WEBDAV_ORIGINS in playwright.config.ts: the CSP of the test build lists it. */
export const WEBDAV_PORT = 4181;
export const WEBDAV_ORIGIN = `http://127.0.0.1:${WEBDAV_PORT}`;
export const WEBDAV_FOLDER = `${WEBDAV_ORIGIN}/dav/fastscan/`;
export const WEBDAV_USER = "alice";
export const WEBDAV_PASSWORD = "app-password-1";

const ROOT = "/dav/";

function escapeXml(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

async function body(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

export class FakeWebDav {
  readonly files = new Map<string, { data: Buffer; etag: string }>();
  readonly directories = new Set<string>([ROOT]);
  private server: Server | undefined;
  private counter = 0;

  async start(): Promise<void> {
    this.server = createServer((request, response) => {
      this.handle(request, response).catch((error: unknown) => {
        response.writeHead(500).end(String(error));
      });
    });
    await new Promise<void>((resolve, reject) => {
      this.server!.once("error", reject);
      this.server!.listen(WEBDAV_PORT, "127.0.0.1", resolve);
    });
  }

  async stop(): Promise<void> {
    await new Promise<void>((resolve) => {
      this.server?.closeAllConnections();
      this.server?.close(() => resolve());
    });
  }

  /** Text of a stored file, by path relative to the sync folder. */
  text(path: string): string | undefined {
    return this.files.get(`/dav/fastscan/${path}`)?.data.toString("utf8");
  }

  private resource(path: string): string {
    const file = this.files.get(path);
    const href = path.split("/").map(encodeURIComponent).join("/");
    const props = file
      ? `<d:resourcetype/><d:getetag>${escapeXml(file.etag)}</d:getetag><d:getcontentlength>${file.data.length}</d:getcontentlength>`
      : `<d:resourcetype><d:collection/></d:resourcetype>`;
    return `<d:response><d:href>${href}</d:href><d:propstat><d:prop>${props}</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>`;
  }

  private async handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
    response.setHeader("Access-Control-Allow-Origin", request.headers.origin ?? "*");
    response.setHeader("Vary", "Origin");
    response.setHeader(
      "Access-Control-Allow-Methods",
      "GET, PUT, DELETE, PROPFIND, MKCOL, OPTIONS",
    );
    response.setHeader(
      "Access-Control-Allow-Headers",
      "Authorization, Content-Type, Depth, If-Match, If-None-Match",
    );
    response.setHeader("Access-Control-Expose-Headers", "ETag");
    if (request.method === "OPTIONS") {
      response.writeHead(204).end();
      return;
    }
    const expected = `Basic ${Buffer.from(`${WEBDAV_USER}:${WEBDAV_PASSWORD}`).toString("base64")}`;
    if (request.headers.authorization !== expected) {
      response.writeHead(401).end();
      return;
    }
    const url = new URL(request.url ?? "/", WEBDAV_ORIGIN);
    const path = decodeURIComponent(url.pathname);
    const isDirectory = path.endsWith("/");
    const parent = `${path.replace(/\/$/, "").replace(/[^/]+$/, "")}`;
    const file = this.files.get(path);
    const ifMatch = request.headers["if-match"];
    const ifNoneMatch = request.headers["if-none-match"];

    switch (request.method) {
      case "PROPFIND": {
        if (!file && !this.directories.has(path)) {
          response.writeHead(404).end();
          return;
        }
        const depth = request.headers.depth ?? "infinity";
        const paths = [path];
        if (!file && depth !== "0") {
          for (const candidate of [...this.directories, ...this.files.keys()]) {
            if (candidate === path || !candidate.startsWith(path)) continue;
            const rest = candidate.slice(path.length).replace(/\/$/, "");
            if (depth === "infinity" || !rest.includes("/")) paths.push(candidate);
          }
        }
        response.writeHead(207, { "Content-Type": "application/xml; charset=utf-8" });
        response.end(
          `<?xml version="1.0" encoding="utf-8"?><d:multistatus xmlns:d="DAV:">${paths.map((p) => this.resource(p)).join("")}</d:multistatus>`,
        );
        return;
      }
      case "MKCOL": {
        if (this.directories.has(path) || file) {
          response.writeHead(405).end();
        } else if (!this.directories.has(parent)) {
          response.writeHead(409).end();
        } else {
          this.directories.add(isDirectory ? path : `${path}/`);
          response.writeHead(201).end();
        }
        return;
      }
      case "PUT": {
        const data = await body(request);
        if (!this.directories.has(parent)) {
          response.writeHead(409).end();
          return;
        }
        if ((ifNoneMatch === "*" && file) || (ifMatch !== undefined && file?.etag !== ifMatch)) {
          response.writeHead(412).end();
          return;
        }
        const etag = `"${++this.counter}"`;
        this.files.set(path, { data, etag });
        response.writeHead(file ? 204 : 201, { ETag: etag }).end();
        return;
      }
      case "GET": {
        if (!file) {
          response.writeHead(404).end();
          return;
        }
        response
          .writeHead(200, { ETag: file.etag, "Content-Length": file.data.length })
          .end(file.data);
        return;
      }
      case "DELETE": {
        if (!file) {
          response.writeHead(404).end();
          return;
        }
        if (ifMatch !== undefined && file.etag !== ifMatch) {
          response.writeHead(412).end();
          return;
        }
        this.files.delete(path);
        response.writeHead(204).end();
        return;
      }
      default:
        response.writeHead(405).end();
    }
  }
}
