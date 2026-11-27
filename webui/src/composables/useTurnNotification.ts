/**
 * 回合桌面通知（turn-ended / turn-blocked）。
 *
 * # 为什么需要
 * 长任务（深度推理、批量执行、多轮工具链）动辄几分钟。用户会切去干别的，
 * 回来才发现早跑完了；或者一直盯着等。ChatGPT / Codex 桌面端都有这条。
 * 另一半是同一条理由的镜像：回合**暂停在等人**（审批到期转交互暂停、澄清提问）
 * 也不会自己推进，用户不在屏幕前就会一直空等 —— 这一半走 `notify_blocked`。
 *
 * # 三条设计判据（都不是随手定的）
 *
 * 1. **只在窗口不聚焦时发**。用户正看着屏幕还弹通知，等于噪音；这也是
 *    ChatGPT / Codex 的通行做法。判据用 `document.hasFocus()` +
 *    `visibilityState`，两者任一表明"用户在看"就跳过。
 * 2. **中止（aborted）不发**。用户主动点了停止，说明他就在旁边，
 *    再弹一条"任务结束"是多余的。
 * 3. **可关，且记住**。偏好存 localStorage —— 不引 store 是因为这是纯
 *    终端行为偏好，与业务状态无关，放在 store 里会污染持久化契约。
 *
 * # 为什么走 Tauri command 而不是 Web Notification API
 * webui 是纯浏览器包，没有 `@tauri-apps/api`（静态 import 会让 vite build 失败）。
 * Web Notification API 在 WebView2 / WKWebView 上行为不一致，窗口最小化时
 * 可能静默失败，也进不了系统通知中心。所以通知由壳内 Rust 侧发，
 * 这里只负责"该不该发"的判断。
 *
 * # 契约
 * `getTauriInvoke()` 返回 `undefined`（浏览器形态）时本 composable 完全静默，
 * 不发起任何必然失败的调用，也不在 UI 上留下痕迹。
 */

import { onBeforeUnmount, ref, watch } from 'vue'
import { getTauriInvoke } from '@/utils/tauriBridge'
import { frameSessionKey } from '@/utils/chat/streamEvents'

const STORAGE_KEY = 'marguerite.notify.turnEnded'

/** 偏好：默认开启（桌面端用户普遍希望长任务结束时被告知）。 */
export function loadTurnNotifyEnabled(): boolean {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    // 缺省（从未设置）视为开启；只有显式存了 '0' 才算关闭。
    return raw === null ? true : raw !== '0'
  } catch {
    // localStorage 被禁用时按默认开启处理：宁可多一条通知，也不要静默失效。
    return true
  }
}

export function saveTurnNotifyEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, enabled ? '1' : '0')
  } catch {
    /* 存不进去只影响下次启动的默认值，不影响本次会话 */
  }
}

/** 通知正文：截断过长回复，避免系统通知被撑成一屏。 */
export function buildTurnNotificationBody(
  text: string,
  reason?: string,
): string {
  const flat = String(text || '')
    .replace(/\s+/g, ' ')
    .trim()
  if (!flat) {
    // 空回复也要说清状态，不能只发一个空通知让用户猜
    return reason === 'aborted' ? '回合已中止' : '回合已结束（无文本输出）'
  }
  const LIMIT = 120
  return flat.length > LIMIT ? `${flat.slice(0, LIMIT)}…` : flat
}

/**
 * 判断此刻是否该发通知。
 *
 * 抽成纯函数是为了可测：`hasFocus` / `visibility` 在 happy-dom 里可控，
 * 不必去 mock 整个 document。
 */
export function shouldNotifyTurnEnded(input: {
  enabled: boolean
  isDesktop: boolean
  hasFocus: boolean
  visibility: string
  reason?: string
}): { ok: boolean; why: string } {
  if (!input.isDesktop) return { ok: false, why: 'not-desktop' }
  if (!input.enabled) return { ok: false, why: 'disabled' }
  if (input.reason === 'aborted') return { ok: false, why: 'aborted' }
  // 「用户在看」= 有焦点 **且** 页面可见。两个条件必须同时成立才算。
  //
  // 为什么是 AND 不是 OR（这是修过的一个真 bug）：最初写成
  // `hasFocus || visibility === 'visible'`，于是「窗口失焦但没最小化」
  // （切去回微信 / 看文档 —— 最常见的情形）因为 visibility 仍是 'visible'
  // 而**永远不通知**，功能等于只在最小化时才生效。
  //
  // 现在的语义：
  //   · 聚焦 + 可见        → 不发（他就在看）
  //   · 失焦 + 可见        → 发（人走了，窗口还开着）
  //   · 任意 + 隐藏/最小化 → 发
  if (input.hasFocus && input.visibility === 'visible') {
    return { ok: false, why: 'user-present' }
  }
  return { ok: true, why: 'notify' }
}

export interface TurnNotificationOptions {
  /** 回合结束时的正文（已生成的助手文本） */
  text: string
  /** `chat.done` 载荷里的 reason；'aborted' 表示用户主动中止 */
  reason?: string
}

/**
 * 发送一条"回合结束"桌面通知。
 *
 * 失败**不抛**：通知是锦上添花，发不出去不该影响主流程，也不该让用户
 * 看到一个和"任务已完成"矛盾的报错。仅返回 false 供调用方记日志。
 */
export async function notifyTurnEnded(
  opts: TurnNotificationOptions,
): Promise<boolean> {
  const invoke = getTauriInvoke()
  const decision = shouldNotifyTurnEnded({
    enabled: loadTurnNotifyEnabled(),
    isDesktop: Boolean(invoke),
    hasFocus: typeof document !== 'undefined' ? document.hasFocus() : false,
    visibility: typeof document !== 'undefined' ? document.visibilityState : 'visible',
    reason: opts.reason,
  })
  if (!decision.ok || !invoke) return false

  try {
    await invoke('notify_turn_ended', {
      title: 'Marguerite · 回合完成',
      body: buildTurnNotificationBody(opts.text, opts.reason),
    })
    return true
  } catch {
    // 系统级通知被禁用 / 权限被拒 / 插件缺失 —— 都不该冒泡成用户可见错误
    return false
  }
}

// ───────────── 回合阻塞通知（turn-blocked）─────────────
//
// 引擎在「回合暂停等人」时会发 `EventType::Status`（`payload.kind = "blocked"`，
// `payload.blockedOn.code = "await_approval" | "await_user_input"`），例如：
//   · 审批到期但当前是交互会话 → 回合暂停而不是失败（guard/gateway.rs）；
//   · 卡死看门狗发现「在等用户裁决/回答」→ 不算卡死（gateway/chat.rs）。
// 人不在屏幕前时这两类暂停会一直停在那里，所以与「回合完成」同样需要一条系统通知。

export const BLOCKED_NOTIFY_CODES = ['await_approval', 'await_user_input'] as const
export type BlockedNotifyCode = (typeof BLOCKED_NOTIFY_CODES)[number]

export function isBlockedNotifyCode(value: string): value is BlockedNotifyCode {
  return (BLOCKED_NOTIFY_CODES as readonly string[]).includes(value)
}

export interface BlockedTurnNotice {
  /** 会话归属（帧信封 meta.session 优先）；没有它就无法去重，直接不发。 */
  session: string
  code: BlockedNotifyCode
  /** 引擎给的说明文案（有就优先用，避免前端另编一套措辞）。 */
  message?: string
  /** `await_approval` 时被卡住的工具名。 */
  tool?: string
}

/**
 * 从 `session.event.status` 的载荷里提取阻塞信息。
 *
 * 判据三条，缺一即返回 `null`（静默跳过，不编造会话/原因）：
 *   1. `kind === 'blocked'`；
 *   2. `blockedOn.code` 在白名单内；
 *   3. 帧上带得出会话归属（信封 meta 或载荷自身的 key 字段）。
 */
export function extractBlockedTurnNotice(
  payload: unknown,
  meta?: unknown,
): BlockedTurnNotice | null {
  if (!payload || typeof payload !== 'object') return null
  const p = payload as Record<string, unknown>
  if (p.kind !== 'blocked') return null
  const blockedOn =
    p.blockedOn && typeof p.blockedOn === 'object'
      ? (p.blockedOn as Record<string, unknown>)
      : null
  const code = typeof blockedOn?.code === 'string' ? blockedOn.code : ''
  if (!isBlockedNotifyCode(code)) return null
  // meta.session 是网关给每帧盖的信封身份；载荷自身没有会话字段时靠它。
  const session = frameSessionKey(payload, meta)
  if (!session) return null
  const notice: BlockedTurnNotice = { session, code }
  if (typeof p.message === 'string' && p.message.trim()) notice.message = p.message.trim()
  if (typeof p.tool === 'string' && p.tool.trim()) notice.tool = p.tool.trim()
  return notice
}

/** 已通知过的 (session, blocked code)；`\u0000` 分隔避免会话名里带 `|` 之类的歧义。 */
const blockedNotified = new Set<string>()

function blockedKey(session: string, code: BlockedNotifyCode): string {
  return `${session}\u0000${code}`
}

export function isBlockedNotificationSent(
  session: string,
  code: BlockedNotifyCode,
): boolean {
  return blockedNotified.has(blockedKey(session, code))
}

/**
 * 清除去重状态：传 session 只清该会话，不传清全部。
 * 回合收口（done）或用户已回答/裁决后调用，下一次阻塞才能再通知。
 */
export function clearBlockedNotifications(session?: string): void {
  if (!session) {
    blockedNotified.clear()
    return
  }
  const prefix = `${session}\u0000`
  for (const key of [...blockedNotified]) {
    if (key.startsWith(prefix)) blockedNotified.delete(key)
  }
}

/**
 * 阻塞通知的环境判据：与回合结束完全同源（仅桌面壳、开关开启、用户不在看），
 * 唯一区别是没有 `aborted` 这条豁免 —— 阻塞通知本来就不存在「用户主动中止」。
 */
export function shouldNotifyTurnBlocked(input: {
  enabled: boolean
  isDesktop: boolean
  hasFocus: boolean
  visibility: string
}): { ok: boolean; why: string } {
  return shouldNotifyTurnEnded({ ...input, reason: undefined })
}

export function buildBlockedNotificationTitle(code: BlockedNotifyCode): string {
  return code === 'await_approval'
    ? 'Marguerite · 等待你的审批'
    : 'Marguerite · 等待你的回答'
}

/** 正文：优先用引擎给的 message；空则按 code 回退，并截断到与回合结束相同的 120 字。 */
export function buildBlockedNotificationBody(
  notice: Pick<BlockedTurnNotice, 'code' | 'message' | 'tool'>,
): string {
  const fallback =
    notice.code === 'await_approval'
      ? '回合已暂停，等待你批准一项操作。'
      : '回合正在等待你补充信息。'
  const message = String(notice.message || '')
    .replace(/\s+/g, ' ')
    .trim()
  const tool = String(notice.tool || '').trim()
  const body = message || (tool ? `${fallback}（${tool}）` : fallback)
  const LIMIT = 120
  return body.length > LIMIT ? `${body.slice(0, LIMIT)}…` : body
}

/**
 * 发送一条「回合被阻塞」桌面通知。
 *
 * 失败**不抛**（同回合结束：通知是锦上添花，不能影响主流程）。
 * 去重先于发送：同一个 (session, code) 只发一次，暂停期间反复来的状态帧不重复打扰；
 * 发送失败也不重试 —— 失败多半是系统级禁用，重试只会再失败一次。
 */
export async function notifyTurnBlocked(notice: BlockedTurnNotice): Promise<boolean> {
  const invoke = getTauriInvoke()
  const decision = shouldNotifyTurnBlocked({
    enabled: loadTurnNotifyEnabled(),
    isDesktop: Boolean(invoke),
    hasFocus: typeof document !== 'undefined' ? document.hasFocus() : false,
    visibility:
      typeof document !== 'undefined' ? document.visibilityState : 'visible',
  })
  if (!decision.ok || !invoke) return false
  if (isBlockedNotificationSent(notice.session, notice.code)) return false
  blockedNotified.add(blockedKey(notice.session, notice.code))
  try {
    await invoke('notify_blocked', {
      title: buildBlockedNotificationTitle(notice.code),
      body: buildBlockedNotificationBody(notice),
    })
    return true
  } catch (error) {
    console.warn('[notify] 阻塞通知发送失败（桌面通知不可用）', error)
    return false
  }
}

/** 只需 `on(event, handler)` 的最小接口：`RpcClient` 与 store 包装都满足。 */
export interface TurnNotificationSource {
  on(event: string, handler: (payload: unknown, meta?: unknown) => void): () => void
}

/**
 * 把网关帧接到桌面通知上，返回取消订阅函数（调用方在卸载时调用）。
 *
 * 订阅三类帧：
 *   · `session.event.status`（`kind=blocked`）→ 发一条阻塞通知；
 *   · `session.event.done` / `chat.done` → 该会话回合收口，清掉去重状态，
 *     下一回合再阻塞还能再通知一次。
 * 其它 status 帧**不**清去重：暂停中的回合仍可能穿插心跳类状态帧，
 * 拿它当「状态已解除」会让同一次暂停反复通知（宁可少一条，也不刷屏）。
 */
export function subscribeBlockedTurnNotifications(
  source: TurnNotificationSource,
): () => void {
  const offs = [
    source.on('session.event.status', (payload, meta) => {
      const notice = extractBlockedTurnNotice(payload, meta)
      if (notice) void notifyTurnBlocked(notice)
    }),
    source.on('session.event.done', (payload, meta) => {
      const session = frameSessionKey(payload, meta)
      if (session) clearBlockedNotifications(session)
    }),
    source.on('chat.done', (payload, meta) => {
      const session = frameSessionKey(payload, meta)
      if (session) clearBlockedNotifications(session)
    }),
  ]
  return () => {
    offs.splice(0).forEach(off => off())
  }
}

/**
 * 响应式开关（供设置页绑定）。
 *
 * 用 `watch` 而不是直接读写：设置页的 checkbox 与 localStorage 之间
 * 需要单向可信来源，避免"改了没生效"。
 */
export function useTurnNotifyPreference() {
  const enabled = ref(loadTurnNotifyEnabled())
  watch(enabled, (v) => saveTurnNotifyEnabled(v))
  return { enabled }
}

/** 组件卸载时可用于取消未完成的通知（当前实现即时发出，保留接口以备扩展）。 */
export function useTurnNotifyCleanup() {
  let disposed = false
  onBeforeUnmount(() => {
    disposed = true
  })
  return () => disposed
}
