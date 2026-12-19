// Benchmark worker for bench-ocr.ts: loads the OCR module and the models like the app's OCR
// worker, and times each step on a rendered A4 text page. The server maps /packages/ to the
// repository's packages/ and /models/ to apps/web/public/models/.

const GLUE = "/packages/scanner-ocr-wasm-pkg/scanner_ocr_wasm.js";
const MODELS = ["PP-OCRv5_mobile_det.onnx", "latin_PP-OCRv5_mobile_rec.onnx"];
const DICTIONARY = "ppocrv5_latin_dict.txt";

/** The words of the test page; each line has 6 to 9 of them. */
const WORDS = (
  "the scanner reads each page of the document and keeps the text on this device only " +
  "invoice receipt total amount date number customer address payment account balance " +
  "report letter contract page section paragraph summary result value table figure"
).split(" ");

/** An A4 page at 300 dpi (2480 x 3508) with 60 lines of 40 px text, as PNG bytes. */
async function textPage() {
  const [w, h] = [2480, 3508];
  const canvas = new OffscreenCanvas(w, h);
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = "#111";
  ctx.font = "40px Arial, Helvetica, sans-serif";
  const lines = [];
  let seed = 7;
  for (let i = 0; i < 60; i++) {
    const words = [];
    for (let j = 0; j < 6 + (i % 4); j++) {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      words.push(WORDS[seed % WORDS.length]);
    }
    lines.push(words.join(" "));
    ctx.fillText(lines[i], 200, 250 + i * 52);
  }
  const blob = await canvas.convertToBlob({ type: "image/png" });
  return { bytes: new Uint8Array(await blob.arrayBuffer()), text: lines.join("\n") };
}

/** Character error rate: Levenshtein distance over the reference length. */
function cer(expected, actual) {
  const a = expected.replace(/\s+/g, " ").trim();
  const b = actual.replace(/\s+/g, " ").trim();
  let previous = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const current = [i];
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      current[j] = Math.min(previous[j] + 1, current[j - 1] + 1, previous[j - 1] + cost);
    }
    previous = current;
  }
  return previous[b.length] / a.length;
}

const ms = (start) => Math.round(performance.now() - start);

self.onmessage = async ({ data: { runs } }) => {
  try {
    const timings = {};
    let start = performance.now();
    const wasm = await import(GLUE);
    await wasm.default({
      module_or_path: new URL("scanner_ocr_wasm_bg.wasm", new URL(GLUE, location.origin)),
    });
    timings.moduleLoadMs = ms(start);

    start = performance.now();
    const [detection, recognition] = await Promise.all(
      MODELS.map(
        async (file) => new Uint8Array(await (await fetch(`/models/${file}`)).arrayBuffer()),
      ),
    );
    const dictionary = await (await fetch(`/models/${DICTIONARY}`)).text();
    timings.modelFetchMs = ms(start);

    start = performance.now();
    const engine = new wasm.OcrEngine(detection, recognition, dictionary);
    timings.engineInitMs = ms(start);

    const page = await textPage();
    const recognize = [];
    let result;
    for (let i = 0; i < runs; i++) {
      start = performance.now();
      result = engine.recognize(page.bytes, { languages: ["english"] });
      recognize.push(ms(start));
    }
    timings.recognizeFirstMs = recognize[0];
    timings.recognizeMedianMs = [...recognize].sort((a, b) => a - b)[Math.floor(runs / 2)];
    const lines = result.blocks.reduce((n, block) => n + block.lines.length, 0);
    self.postMessage({
      timings,
      page: "2480 x 3508 PNG, 60 lines",
      lines,
      cer: Number(cer(page.text, result.text).toFixed(4)),
      userAgent: navigator.userAgent,
    });
  } catch (err) {
    self.postMessage({ error: err instanceof Error ? err.message : String(err) });
  }
};
