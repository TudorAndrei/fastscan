// Benchmark of the scanner WASM builds in a real browser (Playwright): baseline, SIMD128 and
// the threaded build with several pool sizes, on 12 MP synthetic photos.
// Usage: node scripts/bench-browser.ts [chromium|firefox|webkit] [runs]
// Needs `mise run build-wasm`. The server sends COOP and COEP, so the page is cross-origin
// isolated and the threaded build can run.

import { createReadStream, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, resolve, sep } from "node:path";
import { chromium, firefox, webkit } from "@playwright/test";

const browserName = process.argv[2] ?? "chromium";
const runs = Number(process.argv[3] ?? "7");
const engines = { chromium, firefox, webkit };
const engine = engines[browserName as keyof typeof engines];
if (!engine) throw new Error("usage: bench-browser.ts [chromium|firefox|webkit] [runs]");

const repo = resolve(import.meta.dirname, "../../..");
const scripts = resolve(import.meta.dirname);
const types: Record<string, string> = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".wasm": "application/wasm",
};

/** Maps a URL path to a file: /packages/ to the repository, the rest to scripts/. */
function fileFor(path: string): string | undefined {
  const root = path.startsWith("/packages/") ? repo : scripts;
  let file = resolve(join(root, decodeURIComponent(path)));
  if (!file.startsWith(root + sep)) return undefined;
  // The pool workers import the threaded glue as its package directory.
  if (path.endsWith("/")) file = join(file, "scanner_wasm.js");
  try {
    return statSync(file).isFile() ? file : undefined;
  } catch {
    return undefined;
  }
}

const server = createServer((request, response) => {
  const path = new URL(request.url ?? "/", "http://localhost").pathname;
  const file = fileFor(path === "/" ? "/bench-browser/index.html" : path);
  if (!file) {
    response.writeHead(404).end();
    return;
  }
  response.writeHead(200, {
    "content-type": types[extname(file)] ?? "application/octet-stream",
    "cross-origin-opener-policy": "same-origin",
    "cross-origin-embedder-policy": "require-corp",
  });
  createReadStream(file).pipe(response);
});
await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
const address = server.address();
if (address === null || typeof address === "string") throw new Error("no server address");
const origin = `http://127.0.0.1:${address.port}`;

type Timings = Record<string, [number, number]>;
const browser = await engine.launch(browserName === "chromium" ? { channel: "chromium" } : {});
const cores = await (async () => {
  const page = await browser.newPage();
  await page.goto(`${origin}/`);
  return page.evaluate(() => navigator.hardwareConcurrency);
})();
const configs: { name: string; build: string; threads: number }[] = [
  { name: "baseline", build: "baseline", threads: 0 },
  { name: "simd", build: "simd", threads: 0 },
  ...[2, 3, 4, 6, 8]
    .filter((n) => n <= cores)
    .map((n) => ({ name: `threads (${n})`, build: "threads", threads: n })),
];

const results: Record<string, Timings> = {};
/** SHA-256 of the output pages, per build; all builds must make the same bytes. */
const digests = new Map<string, string>();
for (const config of configs) {
  // A new page per build: each one loads one module, like the app.
  const page = await browser.newPage();
  await page.goto(`${origin}/`);
  if (!(await page.evaluate(() => crossOriginIsolated))) throw new Error("not isolated");
  const outcome = await page.evaluate(
    ({ build, threads, runs }) =>
      new Promise<{ results?: Timings; digest?: string; error?: string }>((done) => {
        const worker = new Worker("/bench-browser/worker.js", { type: "module" });
        worker.onmessage = ({ data }) => {
          worker.terminate();
          done(data);
        };
        worker.onerror = (event) => done({ error: event.message });
        worker.postMessage({ build, threads, runs });
      }),
    { build: config.build, threads: config.threads, runs },
  );
  await page.close();
  if (outcome.error || !outcome.results) throw new Error(`${config.name}: ${outcome.error}`);
  results[config.name] = outcome.results;
  digests.set(config.name, outcome.digest ?? "");
}
await browser.close();
server.close();

const reference = digests.get("simd");
for (const [name, digest] of digests) {
  if (digest !== reference) throw new Error(`${name} makes other pages than the SIMD build`);
}
console.log("All builds make the same pages (SHA-256 of the 12 MP outputs).");

const operations = Object.keys(results["simd"] ?? {});
console.log(`${browserName} ${browser.version()}, ${cores} logical cores, ${runs} runs; median ms`);
console.log(["build".padEnd(14), ...operations.map((op) => op.padStart(18))].join(" "));
for (const [name, timings] of Object.entries(results)) {
  const cells = operations.map((op) => (timings[op]?.[1] ?? Number.NaN).toFixed(1).padStart(18));
  console.log([name.padEnd(14), ...cells].join(" "));
}
