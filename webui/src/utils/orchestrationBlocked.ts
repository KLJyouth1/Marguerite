// 阻塞原因码表（契约 §3.1）：后端只发 `{ code, params }`，文案由前端查表 + 插值。
//
// 为什么不让后端发中文句子：一个句子只对应一种语言，英文界面就必然看到中文；
// 而且每加一种语言都要后端发版。码表是唯一真源，两个表面（编排泳道 / 子代理卡）共用。

/** 与后端 `BlockedCode::ALL` 同序同集合（契约 §3.1）。顺序即契约，不许重排。 */
export const BLOCKED_CODES = [
  'dependency',
  'await_approval',
  'await_user_input',
  'resource',
  'tool_retry',
  'contract_unmet',
  'unknown',
] as const
export type BlockedCode = (typeof BLOCKED_CODES)[number]

/** code → i18n 键后缀（纯 ASCII，不含翻译）。 */
export const BLOCKED_DISPLAY_KEY: Record<BlockedCode, string> = {
  dependency: 'dependency',
  await_approval: 'awaitApproval',
  await_user_input: 'awaitUserInput',
  resource: 'resource',
  tool_retry: 'toolRetry',
  contract_unmet: 'contractUnmet',
  unknown: 'unknown',
}

/** 每个码唯一一个插值参数（契约 §3.1 的 `params` 列）；`''` = 无插值。 */
export const BLOCKED_PARAM_KEY: Record<BlockedCode, string> = {
  dependency: 'memberId',
  await_approval: 'action',
  await_user_input: 'field',
  resource: 'reason',
  tool_retry: '',
  contract_unmet: 'assertion',
  unknown: 'rawCode',
}

const CODE_SET = new Set<string>(BLOCKED_CODES)

export interface BlockedResolution {
  code: BlockedCode
  params: Record<string, unknown>
  /**
   * 诊断用的原始码 / 原始字符串；`''` 表示「阻塞了但没有可识别的原因」。
   *
   * 渲染层据此区分两种情况：`rawCode === ''` → 写 `—`（不编造原因）；
   * 非空 → 渲染 `unknown` 档文案并把原码带进 `data-raw-code`。
   */
  rawCode: string
}

/** 缺键补 '—'：否则 i18n 会把 `{memberId}` 原样吐到界面上。 */
export function fillParams(code: BlockedCode, params: Record<string, unknown> = {}): Record<string, string> {
  const key = BLOCKED_PARAM_KEY[code]
  if (!key) return {}
  const raw = params[key]
  const value = typeof raw === 'string' && raw.trim() ? raw.trim() : typeof raw === 'number' ? String(raw) : '—'
  return { [key]: value }
}

/**
 * 把 `blockedOn` / `blocked_on` 的原始值归一化成可渲染的结构。
 *
 * 硬规则（被用户点名的判据，改之前先读）：
 * 1. **未知码不得渲染成空白**：落到 `unknown` 档，并保留原始码供诊断（`params.rawCode`）。
 *    `switch` / 查表必须带 `default`，否则后端加码、前端没跟上时界面就是一片空。
 * 2. **`params` 只做插值**：不放句子；缺键由 `fillParams` 补 `'—'`。
 *
 * 返回 `null` 表示「不该渲染阻塞行」（键不存在 / 显式 `null` = 后端声明已解除）。
 * 返回 `{ code: 'unknown', rawCode: '' }` 表示「确实阻塞了，但没说清原因」→ 渲染 `—`。
 */
export function resolveBlockedOn(raw: unknown): BlockedResolution | null {
  if (raw === null || raw === undefined) return null
  // 旧帧：字符串原句。不解析、不猜，整串塞进 rawCode 供诊断。
  if (typeof raw === 'string') return degrade(raw)
  if (typeof raw !== 'object') return degrade(String(raw))

  const record = raw as Record<string, unknown>
  const params = record.params && typeof record.params === 'object' && !Array.isArray(record.params)
    ? { ...(record.params as Record<string, unknown>) }
    : {}
  const code = typeof record.code === 'string' ? record.code.trim() : ''
  // `{}` / `{ code: '' }`：阻塞了但没给原因 → `—`，不是 unknown 文案配空括号。
  if (!code) return { code: 'unknown', params, rawCode: '' }
  if (!CODE_SET.has(code)) return degrade(code, params)
  if (code === 'unknown') {
    // 后端自己分类失败时会把原码放在 params.rawCode；没有就是「未知的未知」→ `—`
    // （`fillParams` 对缺失键补 `—`，这里不往 params 里塞空串冒充有值）。
    const rawCode = typeof params.rawCode === 'string' ? params.rawCode.trim() : ''
    return { code: 'unknown', params, rawCode }
  }
  return { code: code as BlockedCode, params, rawCode: '' }
}

function degrade(rawCode: string, params: Record<string, unknown> = {}): BlockedResolution {
  const existing = typeof params.rawCode === 'string' && params.rawCode.trim() ? params.rawCode.trim() : rawCode.trim()
  return { code: 'unknown', params: { ...params, rawCode: existing }, rawCode: existing }
}
