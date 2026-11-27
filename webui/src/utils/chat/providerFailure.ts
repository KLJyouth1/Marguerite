/**
 * Provider 失败的「人话」归类（前端唯一入口）。
 *
 * 背景（真机 2026-11-02）：错误卡把后端内部串
 * `Chat completion failed: OTHER: The model provider request failed.` 原样摆在主文案里，
 * 用户既看不懂 `OTHER`，也不知道下一步做什么。后端已经给出稳定错误码
 * （`core/src/model/error_taxonomy.rs`），前端必须按码 + 安全文案归到六类可执行话术：
 *
 *   provider_unreachable（不可达） / timeout（超时） / rate_limited（限流或额度）
 *   / auth_invalid（鉴权失效） / refused（被拒答） / unknown（未知）
 *
 * 纪律：这里只做**归类与选文案键**，绝不编造 request id / 模型 / 状态码；
 * 缺失字段由调用方如实显示「未提供」。
 */
import {
  API_KEY_MISSING,
  AUTH_FAILED,
  NETWORK,
  OTHER,
  RATE_LIMITED,
  SERVER,
  TIMEOUT,
} from '@/utils/chat/errors'

export type ProviderFailureKind =
  | 'provider_unreachable'
  | 'timeout'
  | 'rate_limited'
  | 'auth_invalid'
  | 'refused'
  | 'unknown'

const KNOWN_CODES = new Set([
  AUTH_FAILED,
  API_KEY_MISSING,
  NETWORK,
  TIMEOUT,
  RATE_LIMITED,
  SERVER,
  OTHER,
])

/** 从后端文案里提取稳定错误码：`Chat completion failed: OTHER: ...` → `OTHER`。 */
export function extractProviderCode(message: string): string | null {
  const text = (message || '').trim()
  if (!text) return null
  // 形如 `AUTH_FAILED: ...` / `Chat completion failed: OTHER: ...`
  const colonCode = text.match(/(?:^|:\s*)([A-Z][A-Z0-9_]{2,})\s*:/)
  if (colonCode && KNOWN_CODES.has(colonCode[1])) return colonCode[1]
  for (const code of KNOWN_CODES) {
    if (text.includes(`${code}:`)) return code
  }
  return null
}

/** 从文案里读取 HTTP 状态码（仅用于技术细节，不作为主文案）。 */
export function extractHttpStatus(message: string): string | null {
  const text = message || ''
  const match = text.match(/HTTP\s*(\d{3})/i)
    || text.match(/status(?:Code)?\s*[=:]\s*(\d{3})/i)
    || text.match(/\(\s*(\d{3})\s*\)/)
  return match ? match[1] : null
}

/**
 * 归类优先级：鉴权 > 限流/额度 > 超时 > 网络/5xx > 被拒答 > 未知。
 * 文案兜底也会参与判断——旧网关可能没带 `code`，但安全文案是稳定的英文。
 */
export function classifyProviderFailure(
  code: string | null | undefined,
  message: string | null | undefined,
): ProviderFailureKind {
  const normalizedCode = String(code || '').trim().toUpperCase()
  const text = String(message || '').toLowerCase()

  if (normalizedCode === AUTH_FAILED || normalizedCode === API_KEY_MISSING) return 'auth_invalid'
  if (normalizedCode === RATE_LIMITED) return 'rate_limited'
  if (normalizedCode === TIMEOUT) return 'timeout'
  if (normalizedCode === NETWORK || normalizedCode === SERVER) return 'provider_unreachable'

  if (/api key|unauthorized|forbidden|invalid key|authentication|鉴权|密钥/.test(text)) {
    return 'auth_invalid'
  }
  if (/rate[- ]limit|quota|too many requests|429|额度|限流/.test(text)) return 'rate_limited'
  if (/timed? ?out|timeout|respond in time|超时/.test(text)) return 'timeout'
  if (/could not reach|network|connection|econnrefused|enotfound|连不上|网络|无法连接/.test(text)) {
    return 'provider_unreachable'
  }
  if (normalizedCode === OTHER) {
    // `The model provider request failed.` 是后端对未归类失败的安全兜底；
    // 它更接近「服务端拒绝/失败」而不是「内容被拒答」，归不可达并给可重试建议。
    if (/provider request failed|server error|upstream|503|502|500|服务不可用/.test(text)) {
      return 'provider_unreachable'
    }
    return 'unknown'
  }
  if (/content policy|moderation|refus|reject|invalid request|400|被拒绝|拒答/.test(text)) {
    return 'refused'
  }
  return 'unknown'
}

export interface ProviderFailureCopy {
  kind: ProviderFailureKind
  titleKey: string
  adviceKey: string
  /** 哪些次级入口该出现（主入口「重试」始终由错误卡渲染）。 */
  showSettings: boolean
}

export function providerFailureCopy(kind: ProviderFailureKind): ProviderFailureCopy {
  return {
    kind,
    titleKey: `chat.errorCard.kind.${kind}.title`,
    adviceKey: `chat.errorCard.kind.${kind}.advice`,
    showSettings: kind === 'auth_invalid',
  }
}

export type ErrorDelivery = 'saved' | 'not_sent' | 'unknown'

export interface ProviderErrorDetail {
  requestId?: string
  /** 真正服务的上游（配置里的 provider 名），用于回答「哪个上游失败了」。 */
  provider?: string
  model?: string
  status?: string
  rawMessage?: string
  delivery?: ErrorDelivery
  /**
   * 网关给出的权威判定：这次失败重试是否有意义。
   * 缺失表示旧网关未提供，调用方不得自行猜测后标成「可重试」。
   */
  retryable?: boolean
}

function stringField(payload: unknown, ...keys: string[]): string {
  if (!payload || typeof payload !== 'object') return ''
  const record = payload as Record<string, unknown>
  for (const key of keys) {
    const value = record[key]
    if (typeof value === 'string' && value.trim()) return value.trim()
    if (typeof value === 'number' && Number.isFinite(value)) return String(value)
  }
  return ''
}

function booleanField(payload: unknown, ...keys: string[]): boolean | undefined {
  if (!payload || typeof payload !== 'object') return undefined
  const record = payload as Record<string, unknown>
  for (const key of keys) {
    const value = record[key]
    if (typeof value === 'boolean') return value
  }
  return undefined
}

/** 从后端错误帧/发送失败对象里**如实**提取技术字段，缺什么就不填什么。 */
export function errorDetailFromPayload(
  payload: unknown,
  rawMessage: string,
  delivery: ErrorDelivery,
): ProviderErrorDetail {
  const status =
    stringField(payload, 'status_code', 'statusCode', 'http_status', 'httpStatus')
    || extractHttpStatus(rawMessage)
  const provider = stringField(payload, 'provider', 'provider_name', 'providerName')
  const retryable = booleanField(payload, 'retryable')
  return {
    ...(stringField(payload, 'request_id', 'requestId', 'trace_id', 'traceId')
      ? { requestId: stringField(payload, 'request_id', 'requestId', 'trace_id', 'traceId') }
      : {}),
    ...(provider ? { provider } : {}),
    ...(stringField(payload, 'model', 'model_name', 'modelName')
      ? { model: stringField(payload, 'model', 'model_name', 'modelName') }
      : {}),
    ...(status ? { status } : {}),
    ...(retryable !== undefined ? { retryable } : {}),
    ...(rawMessage ? { rawMessage } : {}),
    delivery,
  }
}
