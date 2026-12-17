// Provider-agnostic remote storage (spec section 13.4).
//
// A provider (WebDAV, Google Drive, Dropbox) maps this interface onto its API. Paths are
// relative to the sync folder and use "/" as separator. The `etag` is the provider's change
// token for one file (WebDAV ETag, Drive version, Dropbox rev): it changes whenever the
// content changes.

export interface RemoteEntry {
  path: string;
  etag: string;
  size: number;
}

export interface RemoteFile {
  data: Blob;
  etag: string;
}

export interface RemoteStore {
  /** Every file under the sync folder, recursively. A missing sync folder is empty. */
  list(): Promise<RemoteEntry[]>;
  /** Rejects with RemoteError "notFound" when the file does not exist. */
  get(path: string): Promise<RemoteFile>;
  /**
   * Creates or replaces a file and returns its new etag.
   * `ifMatch`: a string writes only when the current etag is equal; `null` writes only when
   * the file does not exist; `undefined` always writes. Rejects with "precondition" otherwise.
   * A provider without conditional writes checks just before the write (see section 13.4).
   */
  put(path: string, data: Blob, ifMatch?: string | null): Promise<string>;
  /** Deletes a file; a missing file is not an error. `ifMatch` as for `put`. */
  delete(path: string, ifMatch?: string): Promise<void>;
}

export type RemoteErrorKind =
  /** The file does not exist. */
  | "notFound"
  /** A conditional write found a different version. */
  | "precondition"
  /** The credentials are not valid any more; the user must connect again. */
  | "auth"
  /** Network failure, rate limit or server error; a retry can succeed. */
  | "transient"
  /** Any other refusal; a retry does not help. */
  | "fatal";

export class RemoteError extends Error {
  constructor(
    readonly kind: RemoteErrorKind,
    message: string,
    /** Seconds from a Retry-After header, if any. */
    readonly retryAfter?: number,
  ) {
    super(message);
    this.name = "RemoteError";
  }
}

/** Maps an HTTP status to an error kind. */
export function statusKind(status: number): RemoteErrorKind {
  if (status === 404 || status === 410) return "notFound";
  if (status === 409 || status === 412) return "precondition";
  if (status === 401 || status === 403) return "auth";
  if (status === 408 || status === 425 || status === 429 || status >= 500) return "transient";
  return "fatal";
}

export async function httpError(response: Response, what: string): Promise<RemoteError> {
  const retry = Number(response.headers.get("Retry-After"));
  return new RemoteError(
    statusKind(response.status),
    `${what}: HTTP ${response.status}`,
    Number.isFinite(retry) && retry > 0 ? retry : undefined,
  );
}

/** Calls fetch; a network failure becomes a transient RemoteError. */
export async function send(
  fetcher: typeof fetch,
  url: string,
  init: RequestInit,
  what: string,
): Promise<Response> {
  try {
    return await fetcher(url, init);
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === "AbortError") throw cause;
    throw new RemoteError("transient", `${what}: network error`);
  }
}

export interface RetryOptions {
  /** Attempts in total, including the first. */
  attempts: number;
  /** Delay before the second attempt; it doubles each time. */
  baseDelayMs: number;
  maxDelayMs: number;
  sleep(ms: number): Promise<void>;
}

export const DEFAULT_RETRY: RetryOptions = {
  attempts: 5,
  baseDelayMs: 500,
  maxDelayMs: 30_000,
  sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
};

/** Runs `fn` again after a transient error, with exponential backoff and jitter. */
export async function withRetry<T>(fn: () => Promise<T>, options: RetryOptions): Promise<T> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await fn();
    } catch (error) {
      if (!(error instanceof RemoteError) || error.kind !== "transient") throw error;
      if (attempt >= options.attempts) throw error;
      const backoff = Math.min(options.baseDelayMs * 2 ** (attempt - 1), options.maxDelayMs);
      const delay = error.retryAfter
        ? Math.min(error.retryAfter * 1000, options.maxDelayMs)
        : backoff / 2 + Math.random() * (backoff / 2);
      await options.sleep(delay);
    }
  }
}

/** Runs `tasks` with at most `limit` at the same time; collects every result. */
export async function pool<T, R>(
  items: readonly T[],
  limit: number,
  task: (item: T) => Promise<R>,
): Promise<PromiseSettledResult<R>[]> {
  const results: PromiseSettledResult<R>[] = Array.from({ length: items.length });
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const index = next++;
      try {
        results[index] = { status: "fulfilled", value: await task(items[index]!) };
      } catch (reason) {
        results[index] = { status: "rejected", reason };
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
  return results;
}
