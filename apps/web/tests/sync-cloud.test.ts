import { describe, expect, it } from "vitest";
import { TokenSource, dropboxProvider, googleProvider } from "../src/sync/oauth";
import { DropboxRemote, headerJson, revokeDropbox } from "../src/sync/providers/dropbox";
import { GoogleDriveRemote, revokeGoogle } from "../src/sync/providers/google-drive";
import { json, mockFetch, type Handler } from "./support/mock-fetch";

function tokens(fetcher: typeof fetch, provider = googleProvider("g-client")): TokenSource {
  return new TokenSource(
    provider,
    { accessToken: "at", refreshToken: "rt", expiresAt: Date.now() + 3_600_000 },
    async () => undefined,
    fetcher,
  );
}

function drive(handler: Handler) {
  const mock = mockFetch(handler);
  return { remote: new GoogleDriveRemote(tokens(mock.fetch), mock.fetch), requests: mock.requests };
}

const FOLDER = "application/vnd.google-apps.folder";
const listing = {
  files: [
    { id: "root", name: "fastscan", mimeType: FOLDER, appProperties: { fastscanRoot: "1" } },
    { id: "docs", name: "documents", mimeType: FOLDER, parents: ["root"] },
    { id: "d1", name: "d1", mimeType: FOLDER, parents: ["docs"] },
    {
      id: "m1",
      name: "manifest.json",
      mimeType: "application/json",
      parents: ["d1"],
      version: "7",
      size: "120",
    },
    // A duplicate name: the lowest id wins on every device.
    {
      id: "m0",
      name: "manifest.json",
      mimeType: "application/json",
      parents: ["d1"],
      version: "3",
      size: "99",
    },
    {
      id: "f1",
      name: "folders.json",
      mimeType: "application/json",
      parents: ["root"],
      version: "2",
      size: "2",
    },
    {
      id: "other",
      name: "elsewhere.txt",
      mimeType: "text/plain",
      parents: ["unknown"],
      version: "1",
    },
  ],
};

describe("Google Drive remote", () => {
  it("lists the app's files under its marked folder", async () => {
    const { remote, requests } = drive(() => json(listing));
    expect(await remote.list()).toEqual([
      { path: "documents/d1/manifest.json", etag: "3", size: 99 },
      { path: "folders.json", etag: "2", size: 2 },
    ]);
    const url = requests[0]!.url;
    expect(url.origin + url.pathname).toBe("https://www.googleapis.com/drive/v3/files");
    expect(url.searchParams.get("q")).toBe("trashed = false");
    expect(url.searchParams.get("fields")).toContain("nextPageToken");
    expect(requests[0]!.headers.get("Authorization")).toBe("Bearer at");
  });

  it("follows the next page token", async () => {
    const pages = [
      { files: listing.files.slice(0, 3), nextPageToken: "p2" },
      { files: listing.files.slice(3) },
    ];
    const { remote, requests } = drive(() => json(pages.shift()));
    expect(await remote.list()).toHaveLength(2);
    expect(requests[1]!.url.searchParams.get("pageToken")).toBe("p2");
  });

  it("creates the marked root and nested folders, then uploads with a multipart request", async () => {
    let ids = 0;
    const { remote, requests } = drive((request) => {
      if (request.method === "GET") return json({ files: [] });
      if (request.url.pathname === "/drive/v3/files") return json({ id: `folder${++ids}` });
      return json({ id: "new", name: "page.json", mimeType: "application/json", version: "1" });
    });
    await remote.list();
    expect(
      await remote.put(
        "documents/d1/page.json",
        new Blob(['{"a":1}'], { type: "application/json" }),
        null,
      ),
    ).toBe("1");

    const creates = requests.filter(
      (r) => r.method === "POST" && r.url.pathname === "/drive/v3/files",
    );
    expect(creates.map((r) => JSON.parse(r.body) as unknown)).toEqual([
      { name: "fastscan", mimeType: FOLDER, appProperties: { fastscanRoot: "1" } },
      { name: "documents", mimeType: FOLDER, parents: ["folder1"] },
      { name: "d1", mimeType: FOLDER, parents: ["folder2"] },
    ]);
    const upload = requests.at(-1)!;
    expect(upload.url.origin + upload.url.pathname).toBe(
      "https://www.googleapis.com/upload/drive/v3/files",
    );
    expect(upload.url.searchParams.get("uploadType")).toBe("multipart");
    const boundary = /boundary=(.+)$/.exec(upload.headers.get("Content-Type") ?? "")?.[1];
    expect(upload.headers.get("Content-Type")).toMatch(/^multipart\/related; boundary=/);
    expect(upload.body).toBe(
      `--${boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n` +
        `{"name":"page.json","parents":["folder3"]}` +
        `\r\n--${boundary}\r\nContent-Type: application/json\r\n\r\n{"a":1}\r\n--${boundary}--`,
    );
  });

  it("checks the version before a conditional update and uploads the media", async () => {
    const { remote, requests } = drive((request) => {
      if (request.url.searchParams.get("q") === "trashed = false") return json(listing);
      if (request.method === "GET") return json({ version: "2" });
      return json({ id: "f1", name: "folders.json", mimeType: "application/json", version: "3" });
    });
    await remote.list();
    await expect(remote.put("folders.json", new Blob(["[]"]), "1")).rejects.toMatchObject({
      kind: "precondition",
    });
    expect(requests.some((r) => r.method === "PATCH")).toBe(false);

    expect(await remote.put("folders.json", new Blob(["[]"]), "2")).toBe("3");
    const patch = requests.at(-1)!;
    expect(patch.method).toBe("PATCH");
    expect(patch.url.pathname).toBe("/upload/drive/v3/files/f1");
    expect(patch.url.searchParams.get("uploadType")).toBe("media");
    expect(patch.body).toBe("[]");
  });

  it("downloads the content after it reads the version", async () => {
    const { remote, requests } = drive((request) => {
      if (request.url.searchParams.get("q") === "trashed = false") return json(listing);
      if (request.url.searchParams.get("alt") === "media") return new Response("[]");
      return json({ version: "5" });
    });
    await remote.list();
    const got = await remote.get("folders.json");
    expect(got.etag).toBe("5");
    expect(await got.data.text()).toBe("[]");
    expect(requests.slice(1).map((r) => r.url.search)).toEqual([
      "?fields=version,trashed",
      "?alt=media",
    ]);
  });

  it("deletes a file and refreshes the token once after HTTP 401", async () => {
    let refused = false;
    const { remote, requests } = drive((request) => {
      if (request.url.hostname === "oauth2.googleapis.com")
        return json({ access_token: "at2", expires_in: 3600 });
      if (request.method === "DELETE" && !refused) {
        refused = true;
        return new Response("", { status: 401 });
      }
      if (request.method === "DELETE") return new Response(null, { status: 204 });
      return json(listing);
    });
    await remote.list();
    await remote.delete("folders.json");
    const tail = requests.slice(1);
    expect(tail.map((r) => `${r.method} ${r.url.host}${r.url.pathname}`)).toEqual([
      "DELETE www.googleapis.com/drive/v3/files/f1",
      "POST oauth2.googleapis.com/token",
      "DELETE www.googleapis.com/drive/v3/files/f1",
    ]);
    expect(tail[2]!.headers.get("Authorization")).toBe("Bearer at2");
  });

  it("revokes the token", async () => {
    const mock = mockFetch(() => new Response(""));
    await revokeGoogle("at", mock.fetch);
    expect(mock.requests[0]?.url.href).toBe("https://oauth2.googleapis.com/revoke");
    expect(mock.requests[0]?.body).toBe("token=at");
  });
});

function dropbox(handler: Handler) {
  const mock = mockFetch(handler);
  return {
    remote: new DropboxRemote(tokens(mock.fetch, dropboxProvider("d-client")), mock.fetch),
    requests: mock.requests,
  };
}

describe("Dropbox remote", () => {
  it("lists the app folder recursively and follows the cursor", async () => {
    const pages = [
      {
        entries: [
          { ".tag": "folder", path_display: "/documents" },
          { ".tag": "file", path_display: "/documents/d1/manifest.json", rev: "015a", size: 120 },
        ],
        cursor: "c1",
        has_more: true,
      },
      {
        entries: [{ ".tag": "file", path_display: "/folders.json", rev: "015b", size: 2 }],
        cursor: "c2",
        has_more: false,
      },
    ];
    const { remote, requests } = dropbox(() => json(pages.shift()));
    expect(await remote.list()).toEqual([
      { path: "documents/d1/manifest.json", etag: "015a", size: 120 },
      { path: "folders.json", etag: "015b", size: 2 },
    ]);
    expect(requests[0]!.url.href).toBe("https://api.dropboxapi.com/2/files/list_folder");
    expect(JSON.parse(requests[0]!.body)).toEqual({
      path: "",
      recursive: true,
      include_deleted: false,
      limit: 2000,
    });
    expect(requests[1]!.url.href).toBe("https://api.dropboxapi.com/2/files/list_folder/continue");
    expect(JSON.parse(requests[1]!.body)).toEqual({ cursor: "c1" });
  });

  it("lists an app folder that does not exist yet as empty", async () => {
    const { remote } = dropbox(() => json({ error_summary: "path/not_found/.." }, { status: 409 }));
    expect(await remote.list()).toEqual([]);
  });

  it("uploads in add, update and overwrite mode", async () => {
    const { remote, requests } = dropbox(() => json({ rev: "0200" }));
    await remote.put("a.json", new Blob(["1"]), null);
    await remote.put("a.json", new Blob(["2"]), "0100");
    await remote.put("a.json", new Blob(["3"]));
    expect(requests[0]!.url.href).toBe("https://content.dropboxapi.com/2/files/upload");
    expect(requests[0]!.headers.get("Content-Type")).toBe("application/octet-stream");
    expect(requests.map((r) => JSON.parse(r.headers.get("Dropbox-API-Arg")!) as unknown)).toEqual([
      { path: "/a.json", mode: "add", autorename: false, mute: true, strict_conflict: true },
      {
        path: "/a.json",
        mode: { ".tag": "update", update: "0100" },
        autorename: false,
        mute: true,
        strict_conflict: true,
      },
      { path: "/a.json", mode: "overwrite", autorename: false, mute: true, strict_conflict: true },
    ]);
    expect(requests.map((r) => r.body)).toEqual(["1", "2", "3"]);
  });

  it("reports a write conflict as a failed precondition", async () => {
    const { remote } = dropbox(() =>
      json({ error_summary: "path/conflict/file/..", error: {} }, { status: 409 }),
    );
    await expect(remote.put("a.json", new Blob(["1"]), "0100")).rejects.toMatchObject({
      kind: "precondition",
    });
  });

  it("downloads with the revision from the result header", async () => {
    const { remote, requests } = dropbox(
      () =>
        new Response("data", {
          headers: { "Dropbox-API-Result": JSON.stringify({ rev: "0300" }) },
        }),
    );
    const got = await remote.get("documents/d1/document.json");
    expect(got.etag).toBe("0300");
    expect(await got.data.text()).toBe("data");
    expect(requests[0]!.url.href).toBe("https://content.dropboxapi.com/2/files/download");
    expect(JSON.parse(requests[0]!.headers.get("Dropbox-API-Arg")!)).toEqual({
      path: "/documents/d1/document.json",
    });
  });

  it("deletes with the parent revision and ignores a missing file", async () => {
    const answers = [
      json({ metadata: {} }),
      json({ error_summary: "path_lookup/not_found/" }, { status: 409 }),
    ];
    const { remote, requests } = dropbox(() => answers.shift()!);
    await remote.delete("a.json", "0400");
    await remote.delete("b.json");
    expect(requests[0]!.url.href).toBe("https://api.dropboxapi.com/2/files/delete_v2");
    expect(JSON.parse(requests[0]!.body)).toEqual({ path: "/a.json", parent_rev: "0400" });
    expect(JSON.parse(requests[1]!.body)).toEqual({ path: "/b.json" });
  });

  it("escapes characters outside ASCII in the argument header", () => {
    expect(headerJson({ path: "/Résumé" })).toBe('{"path":"/R\\u00e9sum\\u00e9"}');
  });

  it("revokes the token", async () => {
    const mock = mockFetch(() => json(null));
    await revokeDropbox("at", mock.fetch);
    expect(mock.requests[0]?.url.href).toBe("https://api.dropboxapi.com/2/auth/token/revoke");
    expect(mock.requests[0]?.headers.get("Authorization")).toBe("Bearer at");
  });
});
