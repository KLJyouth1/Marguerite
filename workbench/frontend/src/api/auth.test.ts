import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fetchWithAuth, getApiToken, setApiToken } from './auth';

describe('Workbench Bearer API transport', () => {
  beforeEach(() => {
    const values = new Map<string, string>();
    const sessionStorage = {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => values.set(key, value),
      removeItem: (key: string) => values.delete(key),
      clear: () => values.clear(),
    };
    // The repo does not ship jsdom; this transport only needs these two
    // browser APIs, so a tiny deterministic stub avoids a new dependency.
    vi.stubGlobal('window', { sessionStorage, prompt: vi.fn() });
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it('adds the session token as a Bearer header without baking it into source', async () => {
    setApiToken('runtime-secret-value');
    const fetchMock = vi.fn().mockResolvedValue(new Response('{}', { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);

    await fetchWithAuth('/api/agent/tools');

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const init = fetchMock.mock.calls[0][1] as RequestInit;
    const headers = new Headers(init.headers);
    expect(headers.get('Authorization')).toBe('Bearer runtime-secret-value');
  });

  it('prompts once and retries after 401 with the corrected token', async () => {
    setApiToken('old-token');
    const prompt = vi.spyOn(window, 'prompt').mockReturnValue('new-token');
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response('{"detail":"unauthorized"}', { status: 401 }))
      .mockResolvedValueOnce(new Response('{"tools":[]}', { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);

    const response = await fetchWithAuth('/api/agent/tools');

    expect(response.status).toBe(200);
    expect(prompt).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(2);
    const retryHeaders = new Headers(fetchMock.mock.calls[1][1].headers as HeadersInit);
    expect(retryHeaders.get('Authorization')).toBe('Bearer new-token');
    expect(getApiToken()).toBe('new-token');
  });

  it('does not prompt for a successful public health request', async () => {
    const prompt = vi.spyOn(window, 'prompt');
    const fetchMock = vi.fn().mockResolvedValue(new Response('{"status":"ok"}', { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);

    await fetchWithAuth('/api/health');

    expect(prompt).not.toHaveBeenCalled();
    const headers = new Headers(fetchMock.mock.calls[0][1].headers as HeadersInit);
    expect(headers.has('Authorization')).toBe(false);
  });
});
