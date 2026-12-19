/** Run one UVDoc request. Cancellation must stop the synchronous model call. */
export async function predictGrid(input: Float32Array, signal: AbortSignal): Promise<number[]> {
  signal.throwIfAborted();
  const worker = new Worker(new URL("../workers/uvdoc.worker.ts", import.meta.url), {
    type: "module",
    name: "uvdoc",
  });
  let cancel: (() => void) | undefined;
  let timeout: ReturnType<typeof setTimeout> | undefined;
  try {
    return await new Promise<number[]>((resolve, reject) => {
      cancel = () => reject(signal.reason);
      signal.addEventListener("abort", cancel, { once: true });
      timeout = setTimeout(() => reject(new Error("UVDoc took too long.")), 90_000);
      worker.onerror = () => reject(new Error("The UVDoc worker stopped."));
      worker.onmessage = ({ data }: MessageEvent<{ grid: Float32Array } | { error: string }>) => {
        if ("error" in data) reject(new Error(data.error));
        else resolve(Array.from(data.grid));
      };
      worker.postMessage(input, [input.buffer]);
    });
  } finally {
    if (cancel) signal.removeEventListener("abort", cancel);
    clearTimeout(timeout);
    worker.terminate();
  }
}
