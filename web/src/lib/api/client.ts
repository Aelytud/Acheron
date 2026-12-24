import { createApiClient } from '@aelytud/kronos-ui';

/** The one HTTP client of the app (problem+json errors, 401 → /login). */
export const api = createApiClient();

/** Same client for the last requests of a page: the browser finishes them after it is gone. */
export const partingApi = createApiClient({
  fetch: (input, init) => fetch(input, { ...init, keepalive: true })
});

/**
 * Same client for requests that create something: they can be aborted only until the server has
 * answered. After that the answer is read to the end, it names what has to be deleted again.
 */
export const creatingApi = createApiClient({
  fetch: async (input, init) => {
    const outer = init?.signal;
    const inner = new AbortController();
    const abort = (): void => inner.abort();
    if (outer?.aborted) abort();
    outer?.addEventListener('abort', abort);
    try {
      return await fetch(input, { ...init, signal: inner.signal });
    } finally {
      outer?.removeEventListener('abort', abort);
    }
  }
});

/** Same client for plain text answers (WebVTT); the kit's client only reads JSON. */
export const textApi = createApiClient({
  fetch: async (input, init) => {
    const res = await fetch(input, init);
    return res.ok ? new Response(JSON.stringify(await res.text()), { status: 200 }) : res;
  }
});

/** Same client for a file as the body; the kit's client only sends JSON. */
export const sendFile = (path: string, file: Blob): Promise<void> =>
  createApiClient({
    fetch: (input, init) => {
      const headers = new Headers(init?.headers);
      headers.set('content-type', file.type);
      return fetch(input, { ...init, headers, body: file });
    }
  }).put<void>(path);

/** `/titles/series/tt0944947`: ids may contain colons and slashes. */
export const titlePath = (kind: string, id: string): string => `/titles/${kind}/${encodeURIComponent(id)}`;
