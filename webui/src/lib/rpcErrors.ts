import i18n from '@/i18n'
import type { RpcClientError } from '@/lib/rpc'

// Stable backend error codes (raised by gateway/rpc_onboarding.py) mapped to
// i18n message keys. A code not listed here falls back to the raw English
// err.message, so adding a backend code without a key degrades gracefully
// rather than rendering blank.
const RPC_ERROR_KEYS: Record<string, string> = {
  'onboarding.provider.invalid': 'errors.onboarding.provider',
  'onboarding.router.invalid': 'errors.onboarding.router',
  'onboarding.search.invalid': 'errors.onboarding.search',
  'onboarding.imageGeneration.invalid': 'errors.onboarding.image',
  'onboarding.channel.invalid': 'errors.onboarding.channel',
  'onboarding.channel.not_found': 'errors.onboarding.channelNotFound',
}

/**
 * Localized message for an RPC error: a translated lead for known stable codes
 * (with the original English detail appended in parentheses so the specifics are
 * never lost), otherwise the raw error message.
 */
export function localizeRpcError(err: unknown): string {
  const t = i18n.global.t
  const code = (err as RpcClientError | undefined)?.code
  const detail = err instanceof Error ? err.message : String(err ?? '')
  if (code && code in RPC_ERROR_KEYS) {
    const lead = t(RPC_ERROR_KEYS[code])
    return detail ? `${lead} (${detail})` : lead
  }
  return detail
}

/** "Save failed: <localized>" — the common onboarding save-toast string. */
export function saveFailedMessage(err: unknown): string {
  return `${i18n.global.t('errors.saveFailed')}: ${localizeRpcError(err)}`
}

export function requireRpcSuccess(
  result: { ok?: boolean; error?: string; code?: string | number },
  fallback: string,
): void {
  if (result.ok === true) return
  const detail = result.error || (result.code ? String(result.code) : '')
  if (result.ok === false || detail) throw new Error(detail || fallback)
}

/** 仅在桌面动作明确失败时提取错误，避免把成功回执误报为失败。 */
export function desktopActionFailure(payload: unknown): string | null {
  if (!payload || typeof payload !== 'object') return null
  const row = payload as Record<string, unknown>
  const action = typeof row.action === 'string'
    ? row.action.trim()
    : (typeof row.method === 'string' ? row.method.trim() : '')
  if (!action) return null

  const receipt = row.receipt && typeof row.receipt === 'object'
    ? row.receipt as Record<string, unknown>
    : null
  const detail = receipt?.detail && typeof receipt.detail === 'object'
    ? receipt.detail as Record<string, unknown>
    : null
  const nestedError = typeof detail?.error === 'string' ? detail.error : ''
  const receiptError = typeof receipt?.error === 'string' ? receipt.error : ''
  const topLevelError = typeof row.error === 'string' ? row.error : ''
  const code = typeof row.code === 'string' ? row.code : ''
  if (receipt?.ok !== false && !topLevelError && !code) return null

  const receiptDetail = typeof receipt?.detail === 'string' ? receipt.detail : ''
  return `${action}: ${nestedError || receiptError || topLevelError || code || receiptDetail || 'desktop action failed'}`
}
