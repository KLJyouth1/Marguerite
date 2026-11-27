<template>
  <!-- 验收诚实性条（session.acceptance.stats）：台账顶部如实给出「已验收但未验证」
       的条目数，并钉住后端 countsAsCompletion=false 的口径 —— 这些条目绝不计入
       完成率。读取失败必须可见并可重试，不静默吞掉。 -->
  <div
    v-if="acceptanceError"
    class="hub-acceptance hub-acceptance--error"
    role="alert"
    data-testid="sessions-acceptance-error"
  >
    <span>{{ acceptanceError }}</span>
    <button type="button" class="btn btn--ghost btn--sm" @click="void loadAcceptance()">{{ t('shared.errorState.retry') }}</button>
  </div>
  <div v-else class="hub-acceptance" data-testid="sessions-acceptance-stats">
    <template v-if="acceptanceLoading">{{ t('shared.loading') }}</template>
    <template v-else-if="acceptanceStats">
      <span class="hub-acceptance__count" data-testid="sessions-acceptance-count">{{ acceptanceStats.acceptedUnverified }}</span>
      <span>accepted without verification</span>
      <span class="hub-acceptance__note" data-testid="sessions-acceptance-note">
        {{ acceptanceStats.countsAsCompletion ? 'counted as completion' : 'not counted as completion' }}
      </span>
    </template>
  </div>
  <ul class="hub-ledger" :aria-label="t('sessions.title')">
    <template v-for="(entry, index) in entries" :key="entry.item.key">
      <li
        v-if="groupStartsHere(index)"
        class="hub-ledger__group"
        :class="{ 'hub-ledger__group--loose': entry.group!.unregistered || entry.group!.id === 'unassigned' }"
      >
        <span class="hub-ledger__group-title">
          {{ entry.group!.title || (entry.group!.id === 'unassigned' ? t('sessions.group.unassigned') : t('sessions.group.unregistered')) }}
        </span>
        <span
          v-if="entry.group!.path"
          class="hub-ledger__group-path"
          :title="entry.group!.path"
        >{{ entry.group!.path }}</span>
        <span v-else class="hub-ledger__group-path hub-ledger__group-path--unknown">{{ t('sessions.group.noDirectory') }}</span>
        <span class="hub-ledger__group-count">{{ t('sessions.group.count', { count: entry.group!.count }) }}</span>
      </li>
      <li
        class="hub-row"
        :class="{ 'hub-row--child': entry.depth > 0 }"
        :style="entry.depth > 0 ? { '--hub-row-depth': entry.depth } : undefined"
        :data-kind="entry.item.sessionKind"
      >
        <button
          type="button"
          class="hub-row__main"
          :class="{ 'hub-row__main--running': channel(entry.item).running }"
          :style="{ '--readout-ch': channel(entry.item).token }"
          :aria-label="rowAccessibleName('inspect', entry)"
          @click="emit('open', entry.item)"
        >
          <span
            class="control-readout__dot hub-row__channel"
            :class="{ 'control-readout__dot--pulse': channel(entry.item).running }"
            aria-hidden="true"
          ></span>
          <span class="hub-row__icon" aria-hidden="true">
            <Icon :name="surfaceIcon(entry.item)" :size="15" />
          </span>
          <span class="hub-row__body">
            <span class="hub-row__title" :title="rowTitle(entry)">{{ rowTitle(entry) }}</span>
            <span
              class="hub-row__subtitle"
              :title="subtitleLine(entry.item)"
              :class="{ 'hub-row__subtitle--danger': entry.item.runStatus === 'failed' || entry.item.runStatus === 'timeout' || entry.item.runStatus === 'partial' }"
            >{{ subtitleLine(entry.item) }}</span>
          </span>
          <span
            v-if="entry.item.forkedFromParent"
            class="hub-row__fork-badge"
            :title="forkTooltip(entry.item)"
          >{{ t('sessions.ledger.fork') }}</span>
          <span class="hub-row__agent" :title="agentName(entry.item)">{{ agentName(entry.item) }}</span>
          <span
            v-if="statusBadge(entry.item)"
            class="control-readout__trace hub-row__trace"
            aria-hidden="true"
          >
            <span
              class="control-readout__trace-fill"
              :style="{ width: channel(entry.item).trace }"
            ></span>
          </span>
          <span
            v-if="statusBadge(entry.item)"
            class="hub-row__status"
            :class="statusBadge(entry.item)!.cls"
            :title="failureTitle(entry.item)"
          >
            {{ statusBadge(entry.item)!.label }}
          </span>
          <span class="hub-row__meta">
            <span class="hub-row__count">{{ entry.item.messageCount ? t('sessions.msgCount', { count: entry.item.messageCount.toLocaleString() }) : '—' }}</span>
            <span class="hub-row__time" :title="timeRangeTitle(entry.item)">{{ timeRangeText(entry.item) }}</span>
          </span>
        </button>
        <button
          type="button"
          class="hub-row__delete"
          :aria-label="t('sessions.io.exportOne')"
          :title="t('sessions.io.exportOne')"
          @click="emit('export', entry.item)"
        >
          <Icon name="download" :size="14" />
        </button>
        <button
          type="button"
          class="hub-row__delete"
          :aria-label="rowAccessibleName('delete', entry)"
          @click="emit('remove', entry.item)"
        >
          <Icon name="trash" :size="14" />
        </button>
      </li>
    </template>
  </ul>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'
import type { SessionItem, SessionLedgerEntry } from '@/composables/useSessions'
import {
  forkSourceTitle,
  formatRelativeTime,
  sessionAgentIdentity,
  sessionStatusBadge,
  sessionTerminalView,
  subagentRowTitle,
} from './sessionDisplay'
import { fetchSessionAcceptanceStats, type SessionAcceptanceStats } from '@/api/sessionAcceptance'

const { t } = useI18n()

const props = defineProps<{
  entries: SessionLedgerEntry[]
  agentNames: Map<string, string>
  agentsLoaded: boolean
  needsInputKeys: Set<string>
}>()

const emit = defineEmits<{
  open: [item: SessionItem]
  remove: [item: SessionItem]
  export: [item: SessionItem]
}>()

const HUB_ROW_STATUS_CLASSES = {
  needsInput: 'hub-row__status--needs-input',
  running: 'hub-row__status--running',
  queued: 'hub-row__status--queued',
  failed: 'hub-row__status--failed',
  timeout: 'hub-row__status--failed',
  interrupted: 'hub-row__status--queued',
  cancelled: 'hub-row__status--off',
}

function surfaceIcon(item: SessionItem): IconName {
  if (item.sessionKind === 'cron') return 'cron'
  if (item.sessionKind === 'channel') return 'channels'
  if (item.sessionKind === 'task' || item.surface === 'subagent') return 'agents'
  if (item.sessionKind === 'chat') return 'chat'
  return 'sessions'
}

function agentName(item: SessionItem): string {
  const identity = sessionAgentIdentity(item.effectiveAgentId, props.agentNames, props.agentsLoaded)
  if (identity.kind === 'unknown') return t('sessions.unknownAgent')
  if (identity.kind === 'deleted') return t('sessions.deletedAgent', { id: identity.value })
  return identity.value
}

function statusBadge(item: SessionItem): { label: string; cls: string } | null {
  return sessionStatusBadge(item, props.needsInputKeys.has(item.key), HUB_ROW_STATUS_CLASSES)
}

// The Stomatopod channel readout, applied to existing row data (no new wiring):
// map each row's run-state onto one calibrated spectrum channel — the leading
// dot + the trace bar both read --readout-ch. running reuses the strike pulse.
function channel(item: SessionItem): { token: string; trace: string; running: boolean } {
  if (props.needsInputKeys.has(item.key)) {
    return { token: 'var(--warn)', trace: '60%', running: false }
  }
  const map: Record<string, { token: string; trace: string; running: boolean }> = {
    running: { token: 'var(--accent)', trace: '72%', running: true },
    queued: { token: 'var(--queued)', trace: '18%', running: false },
    interrupted: { token: 'var(--queued)', trace: '40%', running: false },
    failed: { token: 'var(--danger)', trace: '100%', running: false },
    timeout: { token: 'var(--danger)', trace: '100%', running: false },
    cancelled: { token: 'var(--text-dim)', trace: '100%', running: false },
  }
  return map[item.runStatus] || { token: 'var(--ok)', trace: '100%', running: false }
}

function rowTitle(entry: SessionLedgerEntry): string {
  // Subagent rows read as lineage ("↳ Subagent · {parent}") instead of a flat
  // title; forked conversations keep their own (copied) title behind the
  // lineage arrow; root rows keep their human title.
  if (entry.depth <= 0) return entry.item.title
  if (entry.item.forkedFromParent) return `↳ ${entry.item.title}`
  return subagentRowTitle(entry.parentTitle)
}

/**
 * 运行中行的「秒级时钟」：只在存在运行中任务时走表，避免空闲页白白重渲染。
 * 它只影响「已运行多久」这类派生文案，不改变任何状态判定。
 */
const nowMs = ref(Date.now())
const NOW_TICK_MS = 1000
const TERMINAL_MESSAGE_PREVIEW_CHARS = 48
let ticker: ReturnType<typeof setInterval> | null = null
const hasRunning = computed(() => props.entries.some(entry => entry.item.runStatus === 'running'))

// 验收统计（session.acceptance.stats）：全局口径，挂载时读一次；
// 失败降级到本条并重试，不影响台账行渲染。
const acceptanceStats = ref<SessionAcceptanceStats | null>(null)
const acceptanceLoading = ref(false)
const acceptanceError = ref('')

async function loadAcceptance(): Promise<void> {
  acceptanceLoading.value = true
  acceptanceError.value = ''
  try {
    const stats = await fetchSessionAcceptanceStats()
    if (!stats || stats.ok === false) {
      acceptanceStats.value = null
      acceptanceError.value = `session.acceptance.stats: ${stats?.error || 'no data'}`
      return
    }
    acceptanceStats.value = stats
  } catch (e) {
    acceptanceStats.value = null
    acceptanceError.value = `session.acceptance.stats: ${e instanceof Error ? e.message : String(e)}`
  } finally {
    acceptanceLoading.value = false
  }
}

onMounted(() => {
  ticker = setInterval(() => {
    if (hasRunning.value) nowMs.value = Date.now()
  }, NOW_TICK_MS)
  void loadAcceptance()
})

onUnmounted(() => {
  if (ticker) { clearInterval(ticker); ticker = null }
})

function groupStartsHere(index: number): boolean {
  const meta = props.entries[index]?.group
  if (!meta) return false
  return props.entries[index - 1]?.group?.id !== meta.id
}

function pad2(value: number): string {
  return String(value).padStart(2, '0')
}

function clockOf(ms: number | null | undefined): string {
  if (typeof ms !== 'number' || !Number.isFinite(ms) || ms <= 0) return ''
  const d = new Date(ms)
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`
}

/** 时长：<1m 显示秒，<1h 显示 m ss，≥1h 显示 h mm。 */
function durationText(seconds: number): string {
  const total = Math.max(0, Math.round(seconds))
  if (total < 60) return `${total}s`
  const minutes = Math.floor(total / 60)
  if (minutes < 60) return `${minutes}m${pad2(total % 60)}s`
  return `${Math.floor(minutes / 60)}h${pad2(minutes % 60)}m`
}

function elapsedSeconds(item: SessionItem): number | null {
  if (item.runStatus !== 'running') return null
  if (typeof item.startedAtMs !== 'number' || item.startedAtMs <= 0) return null
  return Math.max(0, Math.floor((nowMs.value - item.startedAtMs) / 1000))
}

/** 起止：运行中显示「开始 → 进行中」，收口后显示「开始 → 结束」。 */
function timeRangeText(item: SessionItem): string {
  const start = clockOf(item.startedAtMs)
  if (!start) return formatRelativeTime(item.updatedAt)
  const end = clockOf(item.finishedAtMs)
  if (end) return `${start}–${end}`
  if (item.runStatus === 'running') return `${start}–`
  return start
}

function timeRangeTitle(item: SessionItem): string {
  const start = item.startedAtMs ? new Date(item.startedAtMs).toLocaleString() : ''
  const end = item.finishedAtMs ? new Date(item.finishedAtMs).toLocaleString() : ''
  if (!start) return ''
  return end ? `${start} → ${end}` : t('sessions.runtime.startedAt', { time: start })
}

function shortDir(path: string): string {
  const normalized = path.replace(/[\\/]+$/, '')
  const parts = normalized.split(/[\\/]/).filter(Boolean)
  return parts.slice(-2).join('/') || normalized
}

function truncate(text: string, max: number): string {
  return text.length > max ? `${text.slice(0, max)}…` : text
}

/**
 * 行内运行摘要：目录 + 运行时长/当前工具，或失败原因。
 *
 * 未知一律显式表达（「已用时未知」「失败（无原因）」），
 * 不用 0s / 运行中 冒充。
 */
function runtimeText(item: SessionItem): string {
  const parts: string[] = []
  if (item.workspace) parts.push(shortDir(item.workspace))
  const live = item.live || null
  const terminal = sessionTerminalView(item)
  if (item.runStatus === 'running') {
    const elapsed = elapsedSeconds(item)
    parts.push(elapsed == null
      ? t('sessions.runtime.runningUnknown')
      : t('sessions.runtime.runningFor', { duration: durationText(elapsed) }))
    if (live?.currentTool) parts.push(t('sessions.runtime.tool', { tool: live.currentTool }))
    else if (live?.step && live?.stepsTotal) parts.push(`${live.step}/${live.stepsTotal}`)
    else if (live?.phase) parts.push(live.phase)
  } else if (item.runStatus === 'failed' || item.runStatus === 'timeout' || item.runStatus === 'partial') {
    // 失败原因优先用落库归因；没有时退回后端下发的 terminalMessage，
    // 不能把「有原因但没渲染」显示成「无原因」。
    const reason = item.failure?.message || item.failure?.code || terminal.message || ''
    parts.push(reason
      ? t('sessions.runtime.failedWith', { reason: truncate(reason, 48) })
      : t('sessions.runtime.failedNoReason'))
  } else if (item.runStatus === 'cancelled') {
    const seconds = item.startedAtMs && item.finishedAtMs
      ? Math.max(0, Math.round((item.finishedAtMs - item.startedAtMs) / 1000))
      : null
    parts.push(seconds == null
      ? t('sessions.runtime.cancelled')
      : t('sessions.runtime.cancelledAfter', { duration: durationText(seconds) }))
    if (terminal.message) parts.push(truncate(terminal.message, TERMINAL_MESSAGE_PREVIEW_CHARS))
  } else if (item.runStatus === 'interrupted') {
    parts.push(t('sessions.runtime.interrupted'))
    if (terminal.message) parts.push(truncate(terminal.message, TERMINAL_MESSAGE_PREVIEW_CHARS))
  } else if (terminal.visible) {
    // 正常结束 / 其他终态：把后端终态直接读出来，而不是让 idle 行看起来
    // 像「从未运行」。有 terminalMessage 时附带原因。
    parts.push(terminal.message
      ? t('sessions.terminalState.withReason', {
        label: terminal.label,
        reason: truncate(terminal.message, 48),
      })
      : terminal.label)
  }
  return parts.filter(Boolean).join(' · ')
}

function subtitleLine(item: SessionItem): string {
  return [item.subtitle, runtimeText(item)].filter(Boolean).join(' · ') || ' '
}

function failureTitle(item: SessionItem): string {
  const failure = item.failure
  if (!failure) return ''
  const code = failure.code || ''
  const message = failure.message || ''
  const at = failure.atMs ? new Date(failure.atMs).toLocaleString() : ''
  return [code, message, at].filter(Boolean).join(' · ')
}

const itemsByKey = computed(() => new Map(props.entries.map(entry => [entry.item.key, entry.item])))

// 徽标本身只写「分叉」；来源会话名放在 tooltip 里。父会话不在当前页时退回
// 不带名字的说明 —— 直接展示会话键对用户没有意义。
function forkTooltip(item: SessionItem): string {
  const title = forkSourceTitle(item, key => itemsByKey.value.get(key))
  return title
    ? t('sessions.ledger.forkedFrom', { title })
    : t('sessions.ledger.forkTooltip')
}

// Screen readers announce "↳" as "right-pointing arrow" noise; the accessible
// name carries the lineage in words instead.
function rowAccessibleName(verb: 'inspect' | 'delete', entry: SessionLedgerEntry): string {
  const plain = rowTitle(entry).replace(/^↳\s*/, '')
  const kind = entry.depth > 0
    ? (entry.item.forkedFromParent ? t('sessions.ledger.forkedSession') : t('sessions.ledger.subagentSession'))
    : t('sessions.ledger.session')
  return t(`sessions.ledger.a11y.${verb}`, { kind, title: plain })
}
</script>

<style scoped>
/* 去卡片化：整张表不再是一张卡，行也不再是卡 —— 只有 1px 细线与留白。
   行高 44px（原 68px），一屏可见任务数约翻倍；移动端在 media query 里回 56px。 */
.hub-ledger {
  background: transparent;
  border: 0;
  border-radius: 0;
  list-style: none;
  margin: 0;
  overflow: visible;
  padding: 0;
}

/* 验收诚实性条：贴着台账顶部，细线分隔，不抢行的视觉焦点。 */
.hub-acceptance {
  align-items: center;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  color: var(--text-muted);
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  padding: 6px var(--sp-4);
}

.hub-acceptance__count {
  color: var(--warn);
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-weight: 700;
}

.hub-acceptance__note {
  color: var(--text-dim);
}

.hub-acceptance--error {
  color: var(--danger);
  justify-content: space-between;
}

.hub-row {
  align-items: center;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent);
  display: flex;
  gap: var(--sp-1);
  position: relative;
}

/* 项目 / 目录分组标题：贴着所属行，作为「这一段属于哪个目录」的视觉锚点。
   吸顶：滚动列表时始终知道当前在哪个项目里；背景必须不透明，否则文字会和行叠在一起。 */
.hub-ledger__group {
  align-items: baseline;
  background: var(--bg-surface);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 6px var(--sp-4);
  position: sticky;
  top: var(--shell-topbar-h, 0px);
  z-index: 2;
}

.hub-ledger__group--loose {
  background: var(--bg-surface);
}

.hub-ledger__group-title {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 700;
  letter-spacing: 0.02em;
}

.hub-ledger__group-path {
  color: var(--text-dim);
  flex: 1;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hub-ledger__group-path--unknown {
  font-family: inherit;
  font-style: italic;
}

.hub-ledger__group-count {
  color: var(--text-muted);
  flex-shrink: 0;
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.hub-row__subtitle--danger {
  color: var(--danger);
}

.hub-row:last-child {
  border-bottom: none;
}

.hub-row--child .hub-row__main {
  padding-left: calc(var(--sp-4) + var(--hub-row-depth, 1) * var(--sp-4));
}

/* Thin guide line marking subagent lineage under its parent. */
.hub-row--child::before {
  background: var(--border);
  bottom: 0;
  content: '';
  left: calc(var(--sp-4) + (var(--hub-row-depth, 1) - 0.5) * var(--sp-4));
  position: absolute;
  top: 0;
  width: 1px;
}

.hub-row__main {
  align-items: center;
  background: transparent;
  border: none;
  color: var(--text);
  cursor: pointer;
  display: flex;
  flex: 1;
  font: inherit;
  gap: var(--sp-2);
  min-height: 44px;
  min-width: 0;
  padding: 4px var(--sp-2) 4px var(--sp-4);
  text-align: left;
  transition: background var(--transition);
}

.hub-row__main:hover {
  background: color-mix(in srgb, var(--bg-elevated) 60%, transparent);
}

.hub-row__main:focus-visible {
  box-shadow: var(--focus-ring-inset);
  outline: none;
}

/* Leading spectral channel dot — the Stomatopod readout applied to the row.
   Its color comes from --readout-ch, set inline per row from the run-state. */
.hub-row__main {
  --readout-ch: var(--text-muted);
}

.hub-row__channel {
  flex-shrink: 0;
}

/* Thin token-colored trace bar before the status label — the readout's
   oscilloscope trace, encoding progress/severity in the row's channel color. */
.hub-row__trace {
  flex: 0 0 auto;
  width: 48px;
  min-width: 48px;
}

.hub-row__icon {
  align-items: center;
  color: var(--text-dim);
  display: inline-flex;
  flex-shrink: 0;
}

.hub-row--child .hub-row__icon {
  color: var(--text-muted);
}

.hub-row__body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.hub-row__title {
  font-size: var(--fs-sm);
  font-weight: 650;
  line-height: 18px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hub-row__subtitle {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 15px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Accent-tinted lineage badge: this row is a forked conversation, not a subagent. */
.hub-row__fork-badge {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  border-radius: var(--radius-sm);
  color: var(--accent);
  flex-shrink: 0;
  font-size: var(--fs-xs);
  font-weight: 700;
  letter-spacing: 0.04em;
  padding: 1px var(--sp-2);
  text-transform: uppercase;
  white-space: nowrap;
}

.hub-row__agent {
  color: var(--text-dim);
  flex-shrink: 0;
  font-size: var(--fs-xs);
  max-width: 140px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hub-row__status {
  border: 0;
  border-radius: var(--radius-full);
  flex-shrink: 0;
  font-size: var(--fs-xs);
  font-weight: 650;
  padding: 1px var(--sp-2);
  white-space: nowrap;
}

/* running reuses the strike channel (orange) per the spectrum. */
.hub-row__status--running {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
  color: var(--accent);
  animation: pulse var(--dur-ambient-1500) ease-in-out infinite;
}

.hub-row__status--needs-input {
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  border-color: color-mix(in srgb, var(--warn) 50%, var(--border));
  color: var(--warn);
  animation: hub-row-glow var(--dur-ambient-2000) ease-in-out infinite;
}

@keyframes hub-row-glow {
  0%, 100% { box-shadow: 0 0 0 0 color-mix(in srgb, var(--warn) 0%, transparent); }
  50% { box-shadow: 0 0 0 3px color-mix(in srgb, var(--warn) 30%, transparent); }
}

.hub-row__status--queued {
  background: color-mix(in srgb, var(--queued) 12%, transparent);
  border-color: color-mix(in srgb, var(--queued) 38%, var(--border));
  color: var(--queued);
}

.hub-row__status--failed {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
  color: var(--danger);
}

@media (prefers-reduced-motion: reduce) {
  .hub-row__status--running,
  .hub-row__status--needs-input {
    animation: none;
  }
}

.hub-row__status--off {
  color: var(--text-dim);
}

.hub-row__meta {
  align-items: flex-end;
  color: var(--text-dim);
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  gap: 2px;
  min-width: 64px;
  text-align: right;
}

.hub-row__delete {
  align-items: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  flex-shrink: 0;
  height: 32px;
  justify-content: center;
  margin-right: var(--sp-2);
  transition: background var(--transition), color var(--transition);
  width: 32px;
}

.hub-row__delete:hover {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  color: var(--danger);
}

.hub-row__delete:focus-visible {
  box-shadow: var(--focus-ring);
  outline: none;
}

@media (max-width: 767.98px) {
  .hub-row__main {
    min-height: 56px;
  }

  .hub-row__agent {
    display: none;
  }

  .hub-row__meta {
    min-width: 52px;
  }
}

/* Phone widths: the badge + meta + delete columns crush the title to a couple
   of characters; drop the secondary time line and slim the badge so the row's
   identity stays readable. */
@media (max-width: 767.98px) {
  .hub-row__trace {
    display: none;
  }
}

@media (max-width: 767.98px) {
  .hub-row__time {
    display: none;
  }

  .hub-row__meta {
    min-width: 0;
  }

  .hub-row__fork-badge {
    padding: 1px var(--sp-1);
    letter-spacing: 0;
  }
}
</style>
