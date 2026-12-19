// Benchmark of the OCR WASM module and models in a real browser (spec section 8, section 12.3:
// single-page OCR under 3 s): module load, model fetch, engine start and recognition of an A4
// text page.
// Usage: node scripts/bench-ocr.ts [chromium|firefox|webkit] [runs]
//        node scripts/bench-ocr.ts serve [port]   (serves the page for a phone or a simulator)
// Needs `mise run build-wasm-ocr` and `mise run fetch-models`.

import { createReadStream, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, resolve, sep } from "node:path";
import { chromium, firefox, webkit } from "@playwright/test";

const mode = process.argv[2] ?? "chromium";
const engines = { chromium, firefox, webkit };

const repo = resolve(import.meta.dirname, "../../..");
const scripts = resolve(import.meta.dirname);
const models = resolve(import.meta.dirname, "../public");
const types: Record<string, string> = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".wasm": "application/wasm",
};

/** Maps a URL path to a file: /packages/ to the repository, /models/ to public/, the rest to scripts/. */
function fileFor(path: string): string | undefined {
  const root = path.startsWith("/packages/")
    ? repo
    : path.startsWith("/models/")
      ? models
      : scripts;
  const file = resolve(join(root, decodeURIComponent(path)));
  if (!file.startsWith(root + sep)) return undefined;
  try {
    return statSync(file).isFile() ? file : undefined;
  } catch {
    return undefined;
  }
}

const server = createServer((request, response) => {
  const path = new URL(request.url ?? "/", "http://localhost").pathname;
  const file = fileFor(path === "/" ? "/bench-ocr/index.html" : path);
  if (!file) {
    response.writeHead(404).end();
    return;
  }
  response.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
  createReadStream(file).pipe(response);
});

if (mode === "serve") {
  const port = Number(process.argv[3] ?? "8094");
  server.listen(port, "127.0.0.1", () => {
    console.log(`Open http://localhost:${port}/?runs=3 on the device. Ctrl+C stops the server.`);
  });
} else {
  const engine = engines[mode as keyof typeof engines];
  if (!engine) throw new Error("usage: bench-ocr.ts [chromium|firefox|webkit|serve] [runs|port]");
  const runs = Number(process.argv[3] ?? "3");
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const address = server.address();
  if (address === null || typeof address === "string") throw new Error("no server address");
  const browser = await engine.launch(mode === "chromium" ? { channel: "chromium" } : {});
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${address.port}/?runs=${runs}`);
  await page.waitForFunction(() => "benchResult" in window, undefined, { timeout: 300_000 });
  const result = await page.evaluate(
    () => (window as unknown as { benchResult: unknown }).benchResult,
  );
  console.log(`${mode} ${browser.version()}, ${runs} runs`);
  console.log(JSON.stringify(result, null, 2));
  await browser.close();
  server.close();
}
