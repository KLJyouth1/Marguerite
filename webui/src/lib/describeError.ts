import i18n from '@/i18n'

/**
 * One exit for user-facing error copy.
 *
 * Before this module, thirteen files re-implemented
 * `error instanceof Error ? error.message : String(error)` and pushed the raw
 * English RPC text straight into toasts. `detail` still carries that raw text
 * (for the collapsible block / diagnostics), but what users read first is a
 * Chinese conclusion plus a next step — selected by stable error code, with a
 * message-pattern fallback for errors that arrive without one.
 */
export interface DescribedError {
  /** 中文结论：发生了什么 */
  title: string
  /** 下一步：用户能做什么 */
  hint: string
  /** 原始错误文本：只进折叠详情与诊断日志 */
  detail: string
}

type ErrorKind = 'generic' | 'timeout' | 'offline' | 'unauthorized' | 'notFound' | 'unsupported' | 'sidecarStarting' | 'sidecarUnavailable'

// HTTP status text fallback for gateways that only return a message. These are
// protocol constants, not environment-specific configuration.
const HTTP_UNAUTHORIZED_STATUS = 401
const HTTP_FORBIDDEN_STATUS = 403

interface ErrorShape {
  code?: unknown
  message?: unknown
  name?: unknown
}

function textOf(shape: ErrorShape): string {
  return typeof shape.message === 'string' ? shape.message : ''
}

function rawDetail(error: unknown): string {
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  if (error && typeof error === 'object') {
    const message = (error as ErrorShape).message
    if (typeof message === 'string' && message.trim()) return message
    try {
      return JSON.stringify(error)
    } catch {
      console.warn('[F10] swallowed error at webui/src/lib/describeError.ts:42')
      return String(error)
    }
  }
  return String(error ?? '')
}

/** 方法不存在/未实现：能力探测的判据（多个页面此前各写一份）。 */
export function isMethodNotFoundError(error: unknown): boolean {
  const shape = (error && typeof error === 'object' ? error : {}) as ErrorShape
  const code = typeof shape.code === 'string' ? shape.code : ''
  if (code === 'METHOD_NOT_FOUND') return true
  const text = `${code} ${textOf(shape)} ${error instanceof Error ? error.message : ''}`
  return /method not found|-32601|unknown method|not[_ ]?implemented|方法不存在|未实现/i.test(text)
}

function kindOf(error: unknown): ErrorKind {
  const shape = (error && typeof error === 'object' ? error : {}) as ErrorShape
  const code = (typeof shape.code === 'string' ? shape.code : '').toUpperCase()
  const text = `${code} ${textOf(shape)} ${error instanceof Error ? error.message : ''}`
  // Availability of the Python sidecar is not a gateway-version capability
  // mismatch. In particular, never feed it to markMethodUnavailable.
  if (code === 'SIDECAR_STARTING') return 'sidecarStarting'
  if (code === 'SIDECAR_UNAVAILABLE') return 'sidecarUnavailable'
  if (isMethodNotFoundError(error)) return 'unsupported'
  const statusPattern = new RegExp(
    `unauthor|forbidden|${HTTP_UNAUTHORIZED_STATUS}|${HTTP_FORBIDDEN_STATUS}`,
    'i',
  )
  if (code === 'UNAUTHORIZED' || code === 'FORBIDDEN' || statusPattern.test(text)) {
    return 'unauthorized'
  }
  if (code === 'RPC_TIMEOUT' || /timed out|timeout|超时/i.test(text)) return 'timeout'
  if (code === 'NOT_FOUND' || /not found|no such|404/i.test(text)) return 'notFound'
  if (/transport closed|connection (?:closed|lost|reset)|disconnect|ECONN|network error|offline|socket/i.test(text)) {
    return 'offline'
  }
  if (code === 'NOT_IMPLEMENTED' || /not implemented|unsupported/i.test(text)) return 'unsupported'
  return 'generic'
}

/** 结构化错误描述：title/hint 面向用户，detail 面向折叠详情。 */
export function describeError(error: unknown): DescribedError {
  const kind = kindOf(error)
  const t = i18n.global.t
  return {
    title: t(`errors.describe.${kind}.title`),
    hint: t(`errors.describe.${kind}.hint`),
    detail: rawDetail(error),
  }
}

/** toast / 行内错误的一行文案：中文结论 + 下一步（不含英文原文）。 */
export function errorSummary(error: unknown): string {
  const { title, hint } = describeError(error)
  return `${title}。${hint}`
}

/** 需要保留技术原文的地方（折叠详情、diagnostics）用它。 */
export function errorDetail(error: unknown): string {
  return rawDetail(error)
}
