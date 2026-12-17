// A fetch mock that records each request and answers from a handler.

export interface RecordedRequest {
  method: string;
  url: URL;
  headers: Headers;
  body: string;
}

export type Handler = (request: RecordedRequest) => Response | Promise<Response>;

export function mockFetch(handler: Handler): { fetch: typeof fetch; requests: RecordedRequest[] } {
  const requests: RecordedRequest[] = [];
  const fetcher = async (input: RequestInfo | URL, init: RequestInit = {}): Promise<Response> => {
    const body = init.body;
    const request: RecordedRequest = {
      method: init.method ?? "GET",
      url: new URL(
        typeof input === "string" ? input : input instanceof URL ? input.href : input.url,
      ),
      headers: new Headers(init.headers),
      body:
        body === undefined || body === null
          ? ""
          : body instanceof Blob
            ? await body.text()
            : String(body),
    };
    requests.push(request);
    return handler(request);
  };
  return { fetch: fetcher as typeof fetch, requests };
}

export function json(value: unknown, init: ResponseInit = {}): Response {
  return new Response(JSON.stringify(value), {
    ...init,
    headers: { "Content-Type": "application/json", ...init.headers },
  });
}
