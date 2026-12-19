import { spawn, execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { basename, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { once } from "node:events";

const base = resolve(import.meta.dirname, "../../../packages/scanner-wasm-pkg/scanner_wasm");
const { initSync, Scanner } = await import(pathToFileURL(base + ".js"));
initSync({ module: readFileSync(base + "_bg.wasm") });
const stride = 6;
if (process.argv.length < 3) throw Error("Pass one or more PUCIT MP4 files");
for (const input of process.argv.slice(2)) {
  const file = resolve(input);
  const {
    frames,
    streams: [stream],
  } = JSON.parse(
    execFileSync(
      "ffprobe",
      [
        "-v",
        "fatal",
        "-select_streams",
        "v:0",
        "-show_entries",
        "frame=best_effort_timestamp_time:stream=width,height:stream_side_data=rotation",
        "-of",
        "json",
        file,
      ],
      { maxBuffer: 16000000 },
    ),
  );
  const rotated = stream.side_data_list?.some((d) => Math.abs(d.rotation) === 90);
  const { width, height } = stream;
  const buffer = Buffer.alloc(width * height * 4);
  const scan = new Scanner(null);
  const proc = spawn(
    "ffmpeg",
    [
      "-v",
      "fatal",
      "-nostdin",
      "-i",
      file,
      "-map",
      "0:v:0",
      "-vf",
      "select=not(mod(n\\," + stride + "))",
      "-fps_mode",
      "passthrough",
      "-pix_fmt",
      "rgba",
      "-f",
      "rawvideo",
      "-",
    ],
    { stdio: ["ignore", "pipe", "inherit"] },
  );
  const done = once(proc, "close");
  const decisions = {};
  const captures = [];
  let i = 0,
    used = 0;
  try {
    for await (const chunk of proc.stdout) {
      for (let offset = 0; offset < chunk.length;) {
        const n = chunk.copy(buffer, used, offset);
        used += n;
        offset += n;
        if (used !== buffer.length) continue;
        const ms = Number(frames[i].best_effort_timestamp_time) * 1000;
        if (!Number.isFinite(ms)) throw Error(file);
        const { decision } = scan.analyzeFrame(
          rotated ? height : width,
          rotated ? width : height,
          buffer,
          ms,
        );
        const key = decision.type === "blocked" ? decision.issue : decision.type;
        decisions[key] = (decisions[key] ?? 0) + 1;
        if (decision.type === "capture") captures.push(i + 1);
        used = 0;
        i += stride;
      }
    }
  } finally {
    scan.free();
    if (proc.exitCode === null && !proc.stdout.readableEnded) proc.kill();
  }
  if ((await done)[0] !== 0 || used || Math.ceil(frames.length / stride) !== i / stride)
    throw Error(file);
  console.log(
    JSON.stringify({
      file: basename(file),
      decoded: frames.length,
      analyzed: i / stride,
      decisions,
      captures,
    }),
  );
}
