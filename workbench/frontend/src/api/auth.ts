/**
 * Runtime Bearer-token support for an explicitly external Workbench bind.
 *
 * The token is intentionally NOT a VITE_* build variable: anything compiled into
 * the public SPA bundle would be downloadable and could not act as an access
 * secret.  It lives only in sessionStorage for this tab and is attached to API
 * requests by the shared fetch wrapper.
 */

const TOKEN_STORAGE_KEY = 'marguerite.workbench.apiToken';

export function getApiToken(): string {
  if (typeof window === 'undefined') return '';
  try {
    return window.sessionStorage.getItem(TOKEN_STORAGE_KEY)?.trim() ?? '';
  } catch {
    // Storage may be disabled; prompting per 401 still works for this page.
    return '';
  }
}

export function setApiToken(token: string): void {
  if (typeof window === 'undefined') return;
  const normalized = token.trim();
  try {
    if (normalized) {
      window.sessionStorage.setItem(TOKEN_STORAGE_KEY, normalized);
    } else {
      window.sessionStorage.removeItem(TOKEN_STORAGE_KEY);
    }
  } catch {
    // Ignore storage failures; do not log the secret.
  }
}

function withAuthorization(headers?: HeadersInit): Headers {
  const merged = new Headers(headers);
  const token = getApiToken();
  if (token) {
    merged.set('Authorization', `Bearer ${token}`);
  }
  return merged;
}

async function promptForToken(): Promise<boolean> {
  if (typeof window === 'undefined' || typeof window.prompt !== 'function') return false;
  try {
    const token = window.prompt('请输入 Workbench API 令牌（仅保存在当前浏览器会话）');
    if (token === null) return false;
    setApiToken(token);
    return token.trim().length > 0;
  } catch {
    // Some embedded/test WebViews disallow prompt(); the API's 401 detail is
    // still surfaced by the caller.
    return false;
  }
}

/**
 * fetch() with Bearer-header propagation and one interactive 401 retry.
 * Network errors are left for each API client to normalize.
 */
export async function fetchWithAuth(
  input: RequestInfo | URL,
  init?: RequestInit,
  retryOnUnauthorized = true,
): Promise<Response> {
  const response = await fetch(input, {
    ...init,
    headers: withAuthorization(init?.headers),
  });
  if (response.status === 401 && retryOnUnauthorized && await promptForToken()) {
    return fetchWithAuth(input, init, false);
  }
  return response;
}
