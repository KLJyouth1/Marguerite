// Per-message timestamp formatting for the chat view.
//
// Chat message timestamps arrive either as UTC epoch-MILLISECONDS (history,
// from the backend's _now_ms) or as ISO-8601 strings carrying a 'Z' designator
// (live turns, via new Date().toISOString()). Both are absolute UTC instants,
// so `new Date(...)` renders them in the user's own browser timezone with no
// extra handling — there is no naive-local ambiguity to guard against.

import i18n from '@/i18n'

function normalize(ts: string | number | null | undefined): number | string | null {
  if (ts == null || ts === '') return null
  // Defensive: a numeric value below 1e12 is epoch-SECONDS (some test fixtures
  // and seconds-based sources), not milliseconds. Promote it so we don't render
  // January 1970. Real ms-epoch values for any modern date are already > 1e12.
  if (typeof ts === 'number' && ts < 1e12) return ts * 1000
  return ts
}

export function messageDate(ts: string | number | null | undefined): Date | null {
  const value = normalize(ts)
  if (value == null) return null
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? null : date
}

// Coarse relative label for messages less than one day old. Older messages keep
// their absolute timestamp without a redundant age suffix.
// Pass a ticking `now` (epoch ms) to keep the label live without per-component
// timers; it defaults to the current time for one-shot callers (e.g. export).
export function relativeTime(
  ts: string | number | null | undefined,
  now: number = Date.now(),
): string {
  const date = messageDate(ts)
  if (!date) return ''
  // Clamp future timestamps (client/server clock skew) to "just now" rather than
  // letting a negative diff fall through the buckets incidentally.
  const diff = Math.max(0, (now - date.getTime()) / 1000)
  if (diff < 60) return 'just now'
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`
  return ''
}

// Locale-aware coarse relative label for status readouts ("5 minutes ago",
// "5 分钟前"). Chat rendering keeps the compact English `relativeTime` above.
export function localizedRelativeTime(
  ts: string | number | null | undefined,
  locale: string,
  now: number = Date.now(),
): string {
  const date = messageDate(ts)
  if (!date) return ''
  const diff = Math.max(0, (now - date.getTime()) / 1000)
  let formatter: Intl.RelativeTimeFormat
  try {
    formatter = new Intl.RelativeTimeFormat(locale, { numeric: 'always' })
  } catch {
    formatter = new Intl.RelativeTimeFormat('en', { numeric: 'always' })
  }
  if (diff < 60) return formatter.format(-Math.max(1, Math.floor(diff)), 'second')
  if (diff < 3600) return formatter.format(-Math.floor(diff / 60), 'minute')
  if (diff < 86400) return formatter.format(-Math.floor(diff / 3600), 'hour')
  return formatter.format(-Math.floor(diff / 86400), 'day')
}

// Full local date and minute-level time. Keeping the year visible makes every
// message timestamp self-contained, regardless of how old the task is.
export function absoluteTime(ts: string | number | null | undefined): string {
  const date = messageDate(ts)
  if (!date) return ''
  const time = date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  const day = date.toLocaleDateString([], {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  })
  return `${day}, ${time}`
}

// Machine-readable ISO instant for the <time datetime> attribute.
export function isoTime(ts: string | number | null | undefined): string {
  const date = messageDate(ts)
  return date ? date.toISOString() : ''
}

// Full, unabbreviated local date-time for the hover/title tooltip.
export function fullTime(ts: string | number | null | undefined): string {
  const date = messageDate(ts)
  return date ? date.toLocaleString() : ''
}

/**
 * Single source of truth for a session row's relative/absolute "when" label —
 * the sidebar recents list, the sessions ledger and the session inspect drawer
 * all render this for the common case. Rule: **relative within the last 24h,
 * absolute short date beyond it.**
 *
 * Why this lives here: R65 真机实测发现同一屏里混用了三套实现
 * (`SidebarConversations.vue::formatIdleTime` 自己拼 `${min}分钟前`、
 * `sessions/sessionDisplay.ts::formatRelativeTime` 用 `toLocaleDateString()`、
 * 本文件另有 `relativeTime/absoluteTime`)，于是同一瞬时出现 `8/27`、`01:28`、
 * `47分钟前` 三种写法。收敛到这一处后，「会话行的相对/绝对标签」不再分叉。
 *
 * SCOPE（2026-09-27 真机复核修正）: this function does NOT cover every time a
 * screen can show. Two deliberate exceptions remain, so one view can still
 * legitimately render more than one format — this is by design, not drift:
 *   * `SidebarConversations.vue::formatClockTime` renders a bare `HH:MM`
 *     (e.g. `01:28`) for short/duplicate-titled rows — A8 的「真实区分信息」，
 *     用真实时刻区分两条同名/极短标题的会话。
 *   * chat message bubbles (`UserMessage`/`AssistantMessage`) render the
 *     compact English `relativeTime` / `absoluteTime` (e.g. `15m ago`,
 *     `Aug 27, 2026, 01:28`), a separate chat surface by design.
 * 所以「任何表面都不可能再分叉」是**过度声明**；准确的说法是「所有『会话行』的
 * 相对/绝对标签都走这一处」。
 *
 * Relative labels come from the `sessions.relTime.*` locale keys, so a Chinese
 * UI shows `47 分钟前` and never a hard-coded English/Latin string. `now`
 * defaults to the wall clock; callers with a ticking clock may pass it in.
 */
export function sessionRelativeTime(
  ts: string | number | null | undefined,
  now: number = Date.now(),
): string {
  const date = messageDate(ts)
  if (!date) return ''
  // Clamp future timestamps (client/server skew) to "just now" so a skewed
  // clock can never render a negative age or blank the cell.
  const diffSec = Math.max(0, Math.floor((now - date.getTime()) / 1000))
  const t = i18n.global.t
  if (diffSec < 10) return t('sessions.relTime.justNow')
  if (diffSec < 60) return t('sessions.relTime.seconds', { n: diffSec })
  const diffMin = Math.floor(diffSec / 60)
  if (diffMin < 60) return t('sessions.relTime.minutes', { n: diffMin })
  const diffHour = Math.floor(diffMin / 60)
  if (diffHour < 24) return t('sessions.relTime.hours', { n: diffHour })
  // Older than 24h → absolute short date in the active UI locale (never a
  // bucketed "Nd ago", which drifts the older it gets).
  return date.toLocaleDateString(String(i18n.global.locale.value))
}

/**
 * 会话列表的「什么时候」标签 —— 单一规则，不再按标题长短切换三套格式：
 *   · 今天（本地自然日）→ `HH:MM`，同一屏里所有今天的行读同一个刻度；
 *   · 7 天内（含昨天）→ 相对时长（`sessions.relTime.*`，随界面语言）；
 *   · 更早 → 本地短日期（年月日，随界面语言）。
 *
 * 之前同一屏混着 `20:13` / `20 分钟前` / `2026/10/27` 三种写法（短标题走
 * distinct meta、长标题走闲置时长、跨天走日期），用户无法横向比较新旧；
 * 规则收敛到这一处后，任何会话行（含极短/重名）都走同一刻度。
 */
export function sessionListTime(
  ts: string | number | null | undefined,
  now: number = Date.now(),
): string {
  const date = messageDate(ts)
  if (!date) return ''
  const nowDate = new Date(now)
  const diffMs = Math.max(0, now - date.getTime())
  const t = i18n.global.t
  // 今天：真实时刻。未来时间（时钟偏差）也落 HH:MM，不显示负数。
  if (
    date.getFullYear() === nowDate.getFullYear()
    && date.getMonth() === nowDate.getMonth()
    && date.getDate() === nowDate.getDate()
  ) {
    const hh = String(date.getHours()).padStart(2, '0')
    const mm = String(date.getMinutes()).padStart(2, '0')
    return `${hh}:${mm}`
  }
  const diffSec = Math.floor(diffMs / 1000)
  // 7 天内：相对时长，按天粒度封顶（不出现「0 天前」）。
  if (diffSec < 7 * 86400) {
    if (diffSec < 60) return t('sessions.relTime.seconds', { n: Math.max(1, diffSec) })
    const diffMin = Math.floor(diffSec / 60)
    if (diffMin < 60) return t('sessions.relTime.minutes', { n: diffMin })
    const diffHour = Math.floor(diffMin / 60)
    if (diffHour < 24) return t('sessions.relTime.hours', { n: diffHour })
    return t('sessions.relTime.days', { n: Math.max(1, Math.floor(diffHour / 24)) })
  }
  return date.toLocaleDateString(String(i18n.global.locale.value))
}

/** 本地自然日键（YYYY-MM-DD）。与 dayKey 的 UTC 日界不同：这是给人看的分隔线，
 *  必须按用户所在时区切天，否则 UTC+8 下 00:00–08:00 的消息会归到前一天。 */
export function chatDayKey(ts: string | number | null | undefined): string {
  const d = messageDate(ts)
  if (!d) return ''
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`
}

/** 今天 / 昨天 / 本地格式的「11月29日周日」。 */
export function chatDayLabel(ts: string | number | null | undefined, now: number = Date.now()): string {
  const key = chatDayKey(ts)
  if (!key) return ''
  const n = new Date(now)
  const p = (v: number) => String(v).padStart(2, '0')
  const y = new Date(n.getFullYear(), n.getMonth(), n.getDate() - 1)
  if (key === `${n.getFullYear()}-${p(n.getMonth() + 1)}-${p(n.getDate())}`) return i18n.global.t('chat.daySep.today')
  if (key === `${y.getFullYear()}-${p(y.getMonth() + 1)}-${y.getDate()}`) return i18n.global.t('chat.daySep.yesterday')
  return new Intl.DateTimeFormat(undefined, { month: 'numeric', day: 'numeric', weekday: 'short' }).format(messageDate(ts) as Date)
}
