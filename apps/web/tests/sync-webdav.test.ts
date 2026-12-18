import { describe, expect, it } from "vitest";
import { WebDavRemote, parseMultistatus } from "../src/sync/providers/webdav";
import { json, mockFetch } from "./support/mock-fetch";

const ROOT = "https://cloud.example.org/remote.php/dav/files/alice/fast%20scan/";
const config = { url: ROOT, username: "alice", password: "app pass" };

function multistatus(...responses: string[]): Response {
  return new Response(
    `<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">${responses.join("")}</d:multistatus>`,
    { status: 207, headers: { "Content-Type": "application/xml" } },
  );
}

function collection(href: string): string {
  return `<d:response><d:href>${href}</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype><d:getetag>"dir"</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>`;
}

function file(href: string, etag: string, size: number): string {
  return `<d:response><d:href>${href}</d:href><d:propstat><d:prop><d:resourcetype/><d:getetag>&quot;${etag}&quot;</d:getetag><d:getcontentlength>${size}</d:getcontentlength></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>`;
}

const ROOT_PATH = "/remote.php/dav/files/alice/fast%20scan/";

describe("WebDAV remote", () => {
  it("lists the sync folder with one PROPFIND of infinite depth", async () => {
    const mock = mockFetch(() =>
      multistatus(
        collection(ROOT_PATH),
        collection(`${ROOT_PATH}documents/`),
        file(`${ROOT_PATH}folders.json`, "a1", 2),
        file(`https://cloud.example.org${ROOT_PATH}documents/d1/manifest.json`, "b2", 120),
      ),
    );
    const remote = new WebDavRemote(config, mock.fetch);
    expect(await remote.list()).toEqual([
      { path: "folders.json", etag: '"a1"', size: 2 },
      { path: "documents/d1/manifest.json", etag: '"b2"', size: 120 },
    ]);
    const [request] = mock.requests;
    expect(request?.method).toBe("PROPFIND");
    expect(request?.url.href).toBe(ROOT);
    expect(request?.headers.get("Depth")).toBe("infinity");
    expect(request?.headers.get("Authorization")).toBe(`Basic ${btoa("alice:app pass")}`);
    expect(request?.body).toContain("<d:getetag/>");
  });

  it("lists one level at a time when the server refuses infinite depth", async () => {
    const mock = mockFetch((request) => {
      const depth = request.headers.get("Depth");
      if (depth === "infinity") return new Response("", { status: 403 });
      if (request.url.pathname === ROOT_PATH) {
        return multistatus(collection(ROOT_PATH), collection(`${ROOT_PATH}documents/`));
      }
      return multistatus(
        collection(`${ROOT_PATH}documents/`),
        file(`${ROOT_PATH}documents/x.json`, "c3", 5),
      );
    });
    const remote = new WebDavRemote(config, mock.fetch);
    expect(await remote.list()).toEqual([{ path: "documents/x.json", etag: '"c3"', size: 5 }]);
    expect(mock.requests.map((r) => r.headers.get("Depth"))).toEqual(["infinity", "1", "1"]);
  });

  it("lists a sync folder that does not exist yet as empty", async () => {
    const mock = mockFetch(() => new Response("", { status: 404 }));
    expect(await new WebDavRemote(config, mock.fetch).list()).toEqual([]);
  });

  it("creates the parent folders and writes a new file only if it does not exist", async () => {
    const mock = mockFetch((request) => {
      if (request.method === "MKCOL")
        return new Response("", { status: request.url.pathname === ROOT_PATH ? 405 : 201 });
      return new Response("", { status: 201, headers: { ETag: '"new"' } });
    });
    const remote = new WebDavRemote(config, mock.fetch);
    const etag = await remote.put(
      "documents/d1/manifest.json",
      new Blob(["{}"], { type: "application/json" }),
      null,
    );
    expect(etag).toBe('"new"');
    expect(mock.requests.map((r) => `${r.method} ${r.url.pathname}`)).toEqual([
      `MKCOL ${ROOT_PATH}`,
      `MKCOL ${ROOT_PATH}documents/`,
      `MKCOL ${ROOT_PATH}documents/d1/`,
      `PUT ${ROOT_PATH}documents/d1/manifest.json`,
    ]);
    const put = mock.requests[3]!;
    expect(put.headers.get("If-None-Match")).toBe("*");
    expect(put.headers.get("Content-Type")).toBe("application/json");
    expect(put.body).toBe("{}");
  });

  it("sends If-Match and reports a changed file as a failed precondition", async () => {
    const mock = mockFetch((request) =>
      request.method === "PUT"
        ? new Response("", { status: 412 })
        : new Response("", { status: 201 }),
    );
    const remote = new WebDavRemote(config, mock.fetch);
    await expect(remote.put("folders.json", new Blob(["[]"]), '"old"')).rejects.toMatchObject({
      kind: "precondition",
    });
    expect(mock.requests.at(-1)?.headers.get("If-Match")).toBe('"old"');
  });

  it("reads the ETag with PROPFIND when PUT does not return it", async () => {
    const mock = mockFetch((request) => {
      if (request.method === "PROPFIND")
        return multistatus(file(`${ROOT_PATH}folders.json`, "p9", 2));
      return new Response(null, { status: request.method === "MKCOL" ? 405 : 204 });
    });
    expect(await new WebDavRemote(config, mock.fetch).put("folders.json", new Blob(["[]"]))).toBe(
      '"p9"',
    );
    expect(mock.requests.at(-1)?.headers.get("Depth")).toBe("0");
  });

  it("downloads a file with its ETag and explains a hidden ETag header", async () => {
    let expose = true;
    const mock = mockFetch(() => new Response("data", { headers: expose ? { ETag: '"g1"' } : {} }));
    const remote = new WebDavRemote(config, mock.fetch);
    const got = await remote.get("documents/d1/document.json");
    expect(await got.data.text()).toBe("data");
    expect(got.etag).toBe('"g1"');
    expose = false;
    await expect(remote.get("folders.json")).rejects.toThrow(/CORS/);
  });

  it("deletes conditionally and ignores a missing file", async () => {
    const statuses = [204, 404, 412];
    const mock = mockFetch(() => new Response(null, { status: statuses.shift() }));
    const remote = new WebDavRemote(config, mock.fetch);
    await remote.delete("a.json", '"e1"');
    await remote.delete("b.json");
    await expect(remote.delete("c.json", '"e2"')).rejects.toMatchObject({ kind: "precondition" });
    expect(mock.requests[0]?.method).toBe("DELETE");
    expect(mock.requests[0]?.headers.get("If-Match")).toBe('"e1"');
    expect(mock.requests[1]?.headers.has("If-Match")).toBe(false);
  });

  it("maps refused credentials and server errors to error kinds", async () => {
    const statuses = [401, 503];
    const mock = mockFetch(() => json({}, { status: statuses.shift() }));
    const remote = new WebDavRemote(config, mock.fetch);
    await expect(remote.get("a")).rejects.toMatchObject({ kind: "auth" });
    await expect(remote.get("a")).rejects.toMatchObject({ kind: "transient" });
  });

  it("ignores properties that the server could not read", () => {
    const xml = `<D:multistatus xmlns:D="DAV:"><D:response><D:href>/x/a.jpg</D:href>
      <D:propstat><D:prop><D:getetag>"ok"</D:getetag></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat>
      <D:propstat><D:prop><D:getcontentlength>9</D:getcontentlength></D:prop><D:status>HTTP/1.1 404 Not Found</D:status></D:propstat>
      </D:response></D:multistatus>`;
    expect(parseMultistatus(xml)).toEqual([{ href: "/x/a.jpg", collection: false, etag: '"ok"' }]);
  });
});
