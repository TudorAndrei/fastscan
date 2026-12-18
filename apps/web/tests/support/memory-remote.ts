// An in-memory RemoteStore with conditional writes and fault injection, for sync tests.

import { RemoteError, type RemoteEntry, type RemoteStore } from "../../src/sync/remote";

export type RemoteOperation = "list" | "get" | "put" | "delete";

export class MemoryRemote implements RemoteStore {
  readonly files = new Map<string, { data: Blob; etag: string }>();
  /** Every call, in order. */
  readonly calls: { op: RemoteOperation; path: string }[] = [];
  /** Returns an error to throw instead of running the call. */
  fault: ((op: RemoteOperation, path: string) => Error | undefined) | undefined;
  private counter = 0;

  private check(op: RemoteOperation, path: string): void {
    this.calls.push({ op, path });
    const error = this.fault?.(op, path);
    if (error) throw error;
  }

  async list(): Promise<RemoteEntry[]> {
    this.check("list", "");
    return [...this.files].map(([path, file]) => ({ path, etag: file.etag, size: file.data.size }));
  }

  async get(path: string) {
    this.check("get", path);
    const file = this.files.get(path);
    if (!file) throw new RemoteError("notFound", `${path}: not found`);
    return { ...file };
  }

  async put(path: string, data: Blob, ifMatch?: string | null): Promise<string> {
    this.check("put", path);
    const current = this.files.get(path);
    if (ifMatch === null && current) throw new RemoteError("precondition", `${path}: exists`);
    if (typeof ifMatch === "string" && current?.etag !== ifMatch) {
      throw new RemoteError("precondition", `${path}: changed`);
    }
    const etag = `e${++this.counter}`;
    this.files.set(path, { data, etag });
    return etag;
  }

  async delete(path: string, ifMatch?: string): Promise<void> {
    this.check("delete", path);
    const current = this.files.get(path);
    if (!current) return;
    if (ifMatch !== undefined && current.etag !== ifMatch) {
      throw new RemoteError("precondition", `${path}: changed`);
    }
    this.files.delete(path);
  }

  async text(path: string): Promise<string> {
    const file = this.files.get(path);
    if (!file) throw new Error(`${path} is missing`);
    return file.data.text();
  }

  /** Replaces a file as another device would, with a new etag. */
  async write(path: string, text: string): Promise<void> {
    this.files.set(path, { data: new Blob([text]), etag: `x${++this.counter}` });
  }
}
