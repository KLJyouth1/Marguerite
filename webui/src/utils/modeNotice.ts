// 提示载荷的唯一结构与唯一渲染规则。
//
// 两个 carrier 共用这一份实现（用户 2026-11-10 裁决）：
//   * 别名类：`mode.switch` 回包 / `mode.changed` 事件 → 前缀 `mode.aliasNotice.`
//   * 派发决策类：`run_started.notice` → 前缀 `chat.orchestration.notice.`
//
// 前缀必须是参数，不能写死：写死一处，第二个 carrier 就只能再抄一份「查表 + 插值 +
// 兜底」，三处各写一遍外观和降级规则，后人加提示类型时必然漂移。

export interface AppNotice {
  code: string
  /** 后端兜底文案（非 webui 客户端也读它）。缺键/无翻译时才用。 */
  message?: string
  /** 别名类才有：用户输入的别名。 */
  input?: string
  /** 别名类才有：解析后的规范档位。 */
  kind?: string
  /** 只放 ASCII 数据（原因码、人数、成本等），不放句子。 */
  params?: Record<string, unknown>
}

export type NoticeTranslate = (key: string, params?: Record<string, unknown>) => string
export type NoticeHasKey = (key: string) => boolean

/**
 * 查表 → 插值 → 兜底。三条降级顺序是判据，不许调换：
 *
 * 1. 前端有该 `code`（或其 `reason` 细分键）的翻译 → 用翻译（六语言各自正确）；
 * 2. 没有（后端先上线了新 code / 新 reason）→ 回退后端 `message`；
 * 3. `message` 也空 → 回退 `code` 本身，**永远不返回空串给「有 notice」的情况**。
 *
 * 特殊约束：`reason` 只是**查表用的稳定码**，查不到时走 code 主键的通用措辞，
 * 绝不把 reason 原码展示给用户（那是诊断信息，不是文案）。
 *
 * 返回 `''` 只代表「没有提示」（`null` / 无 code），渲染层据此整行不渲染，
 * 不会在顶栏或泳道卡里留一条空行。
 */
export function noticeText(
  n: AppNotice | null | undefined,
  tr: NoticeTranslate,
  has: NoticeHasKey,
  keyPrefix: string,
): string {
  if (!n || typeof n.code !== 'string' || !n.code.trim()) return ''
  const code = n.code.trim()
  const key = `${keyPrefix}${code}`
  // `input` / `kind` 是别名类 notice 的顶层字段（后端没把它们塞进 params），
  // 合并进来才能被文案里的 `{input}` / `{kind}` 插值；显式 params 优先。
  const params: Record<string, unknown> = {}
  if (n.input) params.input = n.input
  if (n.kind) params.kind = n.kind
  Object.assign(params, n.params ?? {})
  // `reason` 细分键优先：同一个 code 的不同原因要说不同的人话（成本闸的两个原因），
  // 但键不存在时**不得**把原始 reason 码显示给用户 —— 退回 code 主键的通用措辞。
  // 细分键挂在 `reason.<code>.<reason>` 下，而不是 `code.reason.*`：后者会让
  // `cost_gate` 既是字符串又是对象，JSON 里放不下。
  const reason = typeof params.reason === 'string' ? params.reason.trim() : ''
  const reasonKey = reason ? `${keyPrefix}reason.${code}.${reason}` : ''
  for (const candidate of [reasonKey, key]) {
    if (!candidate || !has(candidate)) continue
    const translated = tr(candidate, params)
    if (typeof translated === 'string' && translated.trim()) return translated.trim()
  }
  const message = typeof n.message === 'string' ? n.message.trim() : ''
  return message || code
}
