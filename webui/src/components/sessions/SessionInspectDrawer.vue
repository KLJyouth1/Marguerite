<template>
  <Transition name="inspect">
  <div v-if="open && item" class="inspect-overlay" @click.self="emit('close')">
    <aside
      ref="drawerRef"
      class="inspect-drawer"
      role="dialog"
      aria-modal="true"
      :aria-label="t('sessions.inspect.dialogLabel', { title: item.title })"
    >
      <header class="inspect-head">
        <span class="inspect-head__icon" aria-hidden="true">
          <Icon :name="sessionSurfaceIcon(item)" :size="16" />
        </span>
        <div class="inspect-head__titles">
          <h3 class="inspect-head__title" :title="item.title">{{ item.title }}</h3>
          <p v-if="parentItem" class="inspect-head__lineage">{{ t('sessions.inspect.subagentOf', { title: parentItem.title }) }}</p>
        </div>
        <button
          type="button"
          class="btn btn--icon btn--ghost"
          :aria-label="keyCopied ? t('sessions.inspect.keyCopied') : t('sessions.inspect.copyKey')"
          :title="keyCopied ? t('sessions.inspect.copied') : t('sessions.inspect.copyKey')"
          @click="copyKey"
        >
          <Icon :name="keyCopied ? 'check' : 'copy'" :size="16" />
        </button>
        <button
          ref="closeBtn"
          type="button"
          class="btn btn--icon btn--ghost"
          :aria-label="t('common.close')"
          :title="t('common.close')"
          @click="emit('close')"
        >
          <Icon name="x" :size="16" />
        </button>
      </header>

      <div class="inspect-meta">
        <span class="inspect-meta__agent" :title="agentName">{{ agentName }}</span>
        <span v-if="badge" class="inspect-meta__status" :class="badge.cls">{{ badge.label }}</span>
        <span class="inspect-meta__stats">
          {{ t('sessions.msgCount', { count: item.messageCount != null ? item.messageCount.toLocaleString() : '—' }) }}
          · {{ t('sessions.inspect.updated', { time: sessionRelTime(item.updatedAt) }) }}<template v-if="costText"> · {{ costText }}</template>
        </span>
      </div>

      <!-- 终止态：后端 terminalStatus / terminalMessage 的原样呈现。
           没有终态时显式写「不可用」，绝不用 idle 冒充「正常结束」。 -->
      <div
        v-if="showTerminal && terminalView"
        class="inspect-terminal"
        :class="`inspect-terminal--${terminalView.kind}`"
      >
        <span class="inspect-terminal__label">{{ t('sessions.terminalState.label') }}</span>
        <span class="inspect-terminal__value">{{ terminalView.label }}</span>
        <span v-if="terminalView.atMs" class="inspect-terminal__time">
          {{ t('sessions.terminalState.at', { time: sessionRelTime(terminalView.atMs) }) }}
        </span>
        <p v-if="terminalView.message" class="inspect-terminal__message">{{ terminalView.message }}</p>
        <p v-else-if="!terminalView.visible" class="inspect-terminal__message inspect-terminal__message--muted">
          {{ t('sessions.terminalState.unavailableHint') }}
        </p>
      </div>

      <!-- 会话级 thinking 强度 / 上下文长度：null/空 = 继承全局模型配置 -->
      <div class="inspect-reasoning">
        <label class="inspect-reasoning__field">
          <span class="inspect-reasoning__label">{{ t('sessions.reasoning.effortLabel') }}</span>
          <select
            v-model="reasoningEffortModel"
            class="control-input inspect-reasoning__input"
            :disabled="reasoningSaving"
            :title="t('sessions.reasoning.inheritHint')"
            @change="onReasoningEffortChange"
          >
            <option value="">{{ t('sessions.reasoning.effortInherit') }}</option>
            <option value="off">{{ t('sessions.reasoning.effortOff') }}</option>
            <option value="normal">{{ t('sessions.reasoning.effortNormal') }}</option>
            <option value="deep">{{ t('sessions.reasoning.effortDeep') }}</option>
            <option value="max">{{ t('sessions.reasoning.effortMax') }}</option>
          </select>
        </label>
        <label class="inspect-reasoning__field">
          <span class="inspect-reasoning__label">{{ t('sessions.reasoning.contextLabel') }}</span>
          <input
            v-model="contextWindowModel"
            class="control-input control-input--narrow inspect-reasoning__input"
            type="number"
            inputmode="numeric"
            min="0"
            step="1"
            :placeholder="t('sessions.reasoning.contextPlaceholder')"
            :disabled="reasoningSaving"
            :title="t('sessions.reasoning.inheritHint')"
            @change="onContextWindowChange"
          />
        </label>
        <span class="inspect-reasoning__hint">{{ t('sessions.reasoning.inheritHint') }}</span>
      </div>

      <div v-if="workspaceView" class="inspect-workspace">
        <span class="inspect-workspace__badge" :class="workspaceView.cls">
          <Icon :name="workspaceView.icon" :size="12" />
          {{ workspaceView.label }}
        </span>
        <code
          v-if="workspace?.root"
          class="inspect-workspace__root"
          :title="workspace?.guidance"
        >{{ workspace.root }}</code>
      </div>

      <p v-if="snippetText" class="inspect-snippet" :title="snippetText">{{ snippetText }}</p>

      <!-- 上下文交接包（context.handoff）：从本会话抽取「必须带走」的上下文
           （goal / next_step / failed_attempts / must_carry…）产包落盘。
           按需构建；ok:false（如空会话）如实呈现，不静默吞掉。 -->
      <details class="inspect-handoff" data-testid="session-handoff">
        <summary class="inspect-handoff__summary">Context handoff pack <code>context.handoff</code></summary>
        <div class="inspect-handoff__controls">
          <button
            type="button"
            class="btn btn--ghost btn--sm"
            :disabled="handoffBusy"
            data-testid="session-handoff-build"
            @click="void buildHandoff()"
          >
            {{ handoffBusy ? t('shared.loading') : 'Build handoff pack' }}
          </button>
        </div>
        <p v-if="handoffError" class="inspect-handoff__error" role="alert" data-testid="session-handoff-error">{{ handoffError }}</p>
        <template v-if="handoffResult && handoffResult.ok">
          <dl class="inspect-handoff__fields">
            <div><dt>goal</dt><dd data-testid="session-handoff-goal">{{ handoffResult.goal }}</dd></div>
            <div><dt>next_step</dt><dd data-testid="session-handoff-next">{{ handoffResult.next_step }}</dd></div>
            <div><dt>failed_attempts</dt><dd data-testid="session-handoff-failed-count">{{ handoffResult.failed_attempts }}</dd></div>
            <div><dt>path</dt><dd><code data-testid="session-handoff-path">{{ handoffResult.path }}</code></dd></div>
          </dl>
          <template v-if="handoffResult.pack">
            <p class="inspect-handoff__stats" data-testid="session-handoff-stats">
              scanned={{ handoffResult.pack.source_stats.entries_scanned }} ·
              chars {{ handoffResult.pack.source_stats.chars_in }}→{{ handoffResult.pack.source_stats.chars_out }} ·
              dropped={{ handoffResult.pack.source_stats.dropped_entries }}
            </p>
            <ul v-if="handoffResult.pack.failed_attempts.length" class="inspect-handoff__list" data-testid="session-handoff-failures">
              <li v-for="(attempt, index) in handoffResult.pack.failed_attempts" :key="index">
                <b>{{ attempt.attempt }}</b> — {{ attempt.why }} <code>{{ attempt.evidence }}</code>
              </li>
            </ul>
            <p v-if="handoffResult.pack.must_carry.length" class="inspect-handoff__carry" data-testid="session-handoff-carry">
              must_carry: {{ handoffResult.pack.must_carry.join(', ') }}
            </p>
            <p v-if="handoffResult.pack.source_gaps.length" class="inspect-handoff__gaps" data-testid="session-handoff-gaps">
              source_gaps: {{ handoffResult.pack.source_gaps.join('; ') }}
            </p>
          </template>
        </template>
      </details>

      <div
        ref="bodyRef"
        class="inspect-body"
        role="region"
        tabindex="0"
        :aria-label="t('sessions.inspect.transcriptPreview')"
      >
        <RunTrace v-if="!transcriptError" class="inspect-summary" :summary="summary" />
        <ErrorState
          v-if="transcriptError"
          :message="t('sessions.inspect.transcriptError')"
          :on-retry="reload"
        />
        <div v-else-if="loading" class="inspect-state">
          <LoadingSpinner />
          <p class="inspect-state__text">{{ t('sessions.inspect.loadingTranscript') }}</p>
        </div>
        <template v-else>
          <HistoryLoadSentinel
            :scroll-container="bodyRef"
            :has-more="hasEarlier"
            :loading="loadingEarlier"
            :error="loadEarlierError"
            :canonical-available="canonicalAvailable"
            :canonical-complete="canonicalComplete"
            :cursor="oldestCursor"
            :session-key="item.key"
            @load-earlier="onLoadEarlier"
            @retry="onHistoryRetry"
          />
          <p v-if="transcriptRows.length === 0" class="inspect-empty">{{ t('sessions.inspect.noMessages') }}</p>
          <article
            v-for="row in transcriptRows"
            :key="row.id"
            class="inspect-msg"
            :class="'inspect-msg--' + row.tone"
            :data-message-id="row.id"
          >
            <div class="inspect-msg__role">{{ row.roleLabel }}</div>
            <!-- eslint-disable-next-line vue/no-v-html — renderMarkdown output is DOMPurify-sanitized -->
            <div v-if="row.html" class="inspect-msg__text" v-html="row.html" />
            <RunTrace
              v-if="row.steps.length"
              :steps="row.steps"
              :state-scope="transcriptToolStateScope(row.id)"
              :is-tool-group-open="rt.isToolGroupOpen"
              :is-tool-item-open="rt.isToolItemOpen"
              @toggle-group="rt.toggleGroup"
              @toggle-item="rt.toggleItem"
              @show-result="(content, title) => onShowResult(row.id, content, title)"
            />
            <div v-if="resultView && resultView.rowId === row.id" class="inspect-msg__result">
              <div class="inspect-msg__result-head">
                <span class="inspect-msg__result-title" :title="resultView.title">{{ resultView.title }}</span>
                <button
                  type="button"
                  class="btn btn--icon btn--ghost"
                  :aria-label="t('sessions.inspect.closeResult')"
                  :title="t('sessions.inspect.closeResult')"
                  @click="resultView = null"
                >
                  <Icon name="x" :size="14" />
                </button>
              </div>
              <pre class="inspect-msg__result-pre">{{ resultView.content }}</pre>
            </div>
          </article>
        </template>
      </div>

      <footer class="inspect-actions">
        <button type="button" class="btn btn--primary" @click="emit('open-chat', item)">
          {{ t('sessions.inspect.openInChat') }}
        </button>
        <button
          v-if="canAbort"
          type="button"
          class="btn btn--ghost inspect-abort"
          :disabled="aborting"
          @click="onAbort"
        >
          {{ aborting ? t('sessions.inspect.aborting') : t('sessions.inspect.abortRun') }}
        </button>
        <button
          type="button"
          class="btn btn--ghost"
          :disabled="Boolean(lifecycleBusy)"
          @click="resumeSession"
        >{{ t('cronSkills.list.resume') }}</button>
        <button
          type="button"
          class="btn btn--ghost"
          :disabled="Boolean(lifecycleBusy)"
          @click="replaySession"
        >{{ t('harness.detail.replay') }}</button>
      </footer>
    </aside>
  </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ErrorState from '@/components/ErrorState.vue'
import LoadingSpinner from '@/components/LoadingSpinner.vue'
import HistoryLoadSentinel from '@/components/HistoryLoadSentinel.vue'
import RunTrace from '@/components/run/RunTrace.vue'
import { useSessionInspect } from '@/composables/sessions/useSessionInspect'
import { useWorkspaceStatus } from '@/composables/sessions/useWorkspaceStatus'
import { useChatTextRendering } from '@/composables/chat/useChatTextRendering'
import { useRunTrace } from '@/composables/run/useRunTrace'
import { useToasts } from '@/composables/useToasts'
import { errorSummary } from '@/lib/describeError'
import { useConfirm } from '@/composables/useConfirm'
import { useRpcStore } from '@/stores/rpc'
import { copyTextWithFallback } from '@/utils/browser'
import {
  captureVisibleMessageAnchor,
  restoreMessageAnchor,
  stabilizeMessageAnchor,
} from '@/utils/chat/scrollAnchor'
import { nodeStepsFromHistoryMessage } from '@/components/run/runTrace'
import type { NodeStep, RunTraceStatus, RunTraceSummary } from '@/types/runTrace'
import type { SessionItem } from '@/composables/useSessions'
import { patchReasoningSettings } from '@/composables/useSessions'
import type { SessionsGetResponse } from '@/types/rpc'
import {
  sessionRelTime,
  sessionStatusBadge,
  sessionSurfaceIcon,
  sessionTerminalView,
  workspaceBadge,
} from './sessionDisplay'
import { buildContextHandoff, type ContextHandoffResult } from '@/api/contextHandoff'

interface TranscriptRow {
  id: string
  tone: string
  roleLabel: string
  html: string
  steps: NodeStep[]
}

const props = defineProps<{
  open: boolean
  item: SessionItem | null
  agentName: string
  parentItem?: SessionItem | null
  needsInput?: boolean
}>()

const emit = defineEmits<{
  close: []
  'open-chat': [item: SessionItem]
  aborted: [item: SessionItem]
}>()

const {
  preview,
  messages,
  hasEarlier,
  loading,
  loadingEarlier,
  loadEarlierError,
  transcriptError,
  canonicalAvailable,
  canonicalComplete,
  oldestCursor,
  load,
  loadEarlier,
  retryHistory,
  abortSession,
  reset,
} = useSessionInspect()

const { t } = useI18n()
const {
  status: workspace,
  load: loadWorkspace,
  reset: resetWorkspace,
} = useWorkspaceStatus()
const { renderMarkdown, stripDirectiveTags, stripTimePrefix } = useChatTextRendering()
const { pushToast } = useToasts()
const { confirm } = useConfirm()
const rpc = useRpcStore()
const lifecycleBusy = ref('')

/**
 * 会话可继续性动作：`sessions.resume`（恢复消息帧 + 压缩交接）与
 * `sessions.replay`（只读回放）。这两条 RPC 此前只有后端与测试，抽屉里没有入口。
 */
async function resumeSession() {
  const item = props.item
  if (!item || lifecycleBusy.value) return
  lifecycleBusy.value = 'sessions.resume'
  try {
    const data = await rpc.call<{ success?: boolean; frameCount?: number; resumable?: boolean; notes?: string[]; message?: string; code?: string }>(
      'sessions.resume', { key: item.key },
    )
    if (data?.success === false) {
      pushToast(`sessions.resume 失败：${data.message || data.code || 'unknown'}`, { tone: 'danger' })
      return
    }
    pushToast(`sessions.resume: ${data?.frameCount ?? 0} 帧 · resumable=${String(data?.resumable ?? false)}`, { tone: 'ok' })
  } catch (e) {
    console.warn('[sessions.resume]', e)
    pushToast(`sessions.resume 失败：${errorSummary(e)}`, { tone: 'danger' })
  } finally { lifecycleBusy.value = '' }
}

async function replaySession() {
  const item = props.item
  if (!item || lifecycleBusy.value) return
  lifecycleBusy.value = 'sessions.replay'
  try {
    const data = await rpc.call<{ success?: boolean; frameCount?: number; readOnly?: boolean; message?: string; code?: string }>('sessions.replay', { key: item.key })
    if (data?.success === false) {
      pushToast(`sessions.replay 失败：${data.message || data.code || 'unknown'}`, { tone: 'danger' })
      return
    }
    pushToast(`sessions.replay: ${data?.frameCount ?? 0} 帧（只读=${String(data?.readOnly ?? true)}）`, { tone: 'ok' })
  } catch (e) {
    console.warn('[sessions.replay]', e)
    pushToast(`sessions.replay 失败：${errorSummary(e)}`, { tone: 'danger' })
  } finally { lifecycleBusy.value = '' }
}

// ── 上下文交接包（context.handoff）：写型动作，按需构建 ──
const handoffBusy = ref(false)
const handoffError = ref('')
const handoffResult = ref<ContextHandoffResult | null>(null)

async function buildHandoff(): Promise<void> {
  const item = props.item
  if (!item || handoffBusy.value) return
  handoffBusy.value = true
  handoffError.value = ''
  handoffResult.value = null
  try {
    const data = await buildContextHandoff(item.key)
    // 业务失败是 resolve 形态（EmptySession / MissingGoal…）：显式判别 ok。
    if (!data || data.ok === false) {
      handoffError.value = `context.handoff: ${data?.error || 'unknown'}`
      return
    }
    handoffResult.value = data
    pushToast(`context.handoff: 交接包已产出 · 携带 ${data.failed_attempts ?? 0} 条失败尝试`, { tone: 'ok' })
  } catch (e) {
    console.warn('[context.handoff]', e)
    handoffError.value = `context.handoff 失败：${errorSummary(e)}`
  } finally { handoffBusy.value = false }
}

const rt = useRunTrace()

function transcriptToolStateScope(rowId: string): string {
  return JSON.stringify([props.item?.key || '', rowId])
}

const drawerRef = ref<HTMLElement | null>(null)
const bodyRef = ref<HTMLElement | null>(null)
const closeBtn = ref<HTMLButtonElement | null>(null)
const keyCopied = ref(false)
const aborting = ref(false)
const resultView = ref<{ rowId: string; title: string; content: string } | null>(null)

// 会话级 thinking 强度 / 上下文长度编辑态：'' 表示「继承全局模型配置」（= null）
const reasoningEffortModel = ref('')
const contextWindowModel = ref('')
const reasoningSaving = ref(false)

let keyCopiedTimer: ReturnType<typeof setTimeout> | null = null
let invokerEl: HTMLElement | null = null
let inspectAnchorGeneration = 0
let stopInspectAnchorStabilization: () => void = () => {}

function cancelInspectAnchorStabilization() {
  const stop = stopInspectAnchorStabilization
  stopInspectAnchorStabilization = () => {}
  stop()
}

const badge = computed(() => (props.item ? sessionStatusBadge(props.item, props.needsInput === true) : null))
// 终止态只认后端下发的 terminalStatus / terminalMessage；运行中与排队中尚未收口，
// 不展示终态，避免把上一轮的事件终态冒充成本轮结果。
const terminalView = computed(() => (props.item ? sessionTerminalView(props.item) : null))
const showTerminal = computed(() =>
  !!props.item && props.item.runStatus !== 'running' && props.item.runStatus !== 'queued')
// Workspace chip: only "bound" means the agent reads/writes the user's real
// project. Anything else is the app-data fallback — the condition that used to
// surface as an unexplained tool failure.
const workspaceView = computed(() => (workspace.value ? workspaceBadge(workspace.value) : null))
const canAbort = computed(() =>
  !!props.item && (props.item.runStatus === 'running' || props.item.runStatus === 'queued'))

const snippetText = computed(() => {
  const text = stripDirectiveTags(stripTimePrefix(preview.value?.lastMessage || '')).trim()
  // Structured payloads (raw JSON tool output) are noise, not a summary.
  if (/^[[{]/.test(text)) return ''
  return text
})

const costText = computed(() => {
  const raw = props.item?.raw as Record<string, unknown> | undefined
  if (!raw) return ''
  const value = Number(raw['costUsd'] ?? raw['cost_usd'] ?? raw['totalCostUsd'] ?? raw['total_cost_usd'] ?? NaN)
  if (!Number.isFinite(value)) return ''
  return `$${value >= 1 ? value.toFixed(2) : value.toFixed(4)}`
})

// —— 会话级 thinking 强度 / 上下文长度（持久化到 sessions 表）——

/** 从会话行读取思考强度（双 key 归一）；'' = 继承全局模型配置 */
function readRawReasoningEffort(raw: Record<string, unknown> | undefined): string {
  const value = String(raw?.['reasoningEffort'] ?? raw?.['reasoning_effort'] ?? '').trim()
  return value ? value.toLowerCase() : ''
}

/** 从会话行读取上下文长度（双 key 归一）；'' = 继承全局模型配置 */
function readRawContextWindow(raw: Record<string, unknown> | undefined): string {
  const value = Number(raw?.['contextWindow'] ?? raw?.['context_window'] ?? NaN)
  return Number.isFinite(value) && value > 0 ? String(value) : ''
}

/** 把会话行上的持久化值同步到编辑控件（打开抽屉 / 切换会话时） */
function syncReasoningModels() {
  const raw = props.item?.raw as Record<string, unknown> | undefined
  reasoningEffortModel.value = readRawReasoningEffort(raw)
  contextWindowModel.value = readRawContextWindow(raw)
}

/**
 * 用 sessions.patch 返回的持久化结果刷新编辑控件。
 * patch 返回值已是权威值；本地同步保证重开抽屉前 UI 与持久化一致，
 * 侧栏列表由宿主视图的轮询/事件刷新，无需在此触发。
 */
function applyReasoningPatchResult(
  result: { reasoningEffort: string | null; contextWindow: number | null },
) {
  reasoningEffortModel.value = result.reasoningEffort ? result.reasoningEffort.toLowerCase() : ''
  contextWindowModel.value = result.contextWindow != null && result.contextWindow > 0
    ? String(result.contextWindow)
    : ''
  const item = props.item
  if (item) {
    const raw = { ...(item.raw as Record<string, unknown>) }
    raw.reasoningEffort = result.reasoningEffort
    raw.contextWindow = result.contextWindow
    item.reasoningEffort = result.reasoningEffort
    item.contextWindow = result.contextWindow
    item.raw = raw as SessionItem['raw']
  }
}

/** 持久化一次会话级 thinking 设置改动；失败回滚编辑控件 */
async function persistReasoning(patch: { reasoningEffort?: string | null; contextWindow?: number | null }) {
  const item = props.item
  if (!item || reasoningSaving.value) return
  const previousEffort = reasoningEffortModel.value
  const previousContext = contextWindowModel.value
  reasoningSaving.value = true
  try {
    const result = await patchReasoningSettings(item.key, patch)
    applyReasoningPatchResult(result)
    pushToast(t('sessions.reasoning.saveDone'), { tone: 'ok' })
  } catch (err) {
    console.warn('[SessionInspectDrawer] sessions.patch reasoning error:', err instanceof Error ? err.message : err)
    reasoningEffortModel.value = previousEffort
    contextWindowModel.value = previousContext
    pushToast(t('sessions.reasoning.saveFailed'), { tone: 'danger' })
  } finally {
    reasoningSaving.value = false
  }
}

function onReasoningEffortChange() {
  // '' = 清除覆盖（null），否则设置档位
  void persistReasoning({ reasoningEffort: reasoningEffortModel.value || null })
}

function onContextWindowChange() {
  const raw = contextWindowModel.value.trim()
  const n = Number(raw)
  // 空 / 0 / 非法值统一按清除覆盖（null）处理
  void persistReasoning({ contextWindow: raw !== '' && Number.isFinite(n) && n > 0 ? Math.floor(n) : null })
}

/**
 * 轻量刷新会话级 thinking 设置：`sessions.get` 只取权威会话行，
 * 用其 reasoning/contextWindow 字段回填编辑控件并同步 item.raw。
 * 列表刷新交给宿主视图的轮询/事件，这里不拉整页 sessions.list。
 */
async function refreshReasoningModels(key: string) {
  const rpc = useRpcStore()
  try {
    const data = await rpc.call<SessionsGetResponse>('sessions.get', { key })
    const row = data?.session
    if (!row || !props.open || props.item?.key !== key) return
    reasoningEffortModel.value = readRawReasoningEffort(row as Record<string, unknown>)
    contextWindowModel.value = readRawContextWindow(row as Record<string, unknown>)
  } catch (err) {
    // 刷新失败不阻塞抽屉展示；下次打开会重新同步
    console.warn('[SessionInspectDrawer] sessions.get reasoning refresh error:', err instanceof Error ? err.message : err)
  }
}

function roleTone(role: string): string {
  if (role === 'user') return 'user'
  if (role === 'assistant') return 'agent'
  return 'system'
}

function roleLabel(role: string): string {
  if (role === 'user') return t('sessions.inspect.roleYou')
  if (role === 'assistant') return t('sessions.inspect.roleAgent')
  return role.charAt(0).toUpperCase() + role.slice(1)
}

const transcriptRows = computed((): TranscriptRow[] => {
  const rows: TranscriptRow[] = []
  messages.value.forEach((msg, index) => {
    const role = String(msg.role || 'assistant')
    const text = role === 'user' ? stripTimePrefix(msg.text || '') : msg.text || ''
    const html = text.trim() ? renderMarkdown(text) : ''
    const steps = nodeStepsFromHistoryMessage(msg)
    if (!html && steps.length === 0) return
    rows.push({
      id: String(msg.message_id || msg.id || `${index}:${msg.timestamp ?? msg.ts ?? ''}`),
      tone: roleTone(role),
      roleLabel: roleLabel(role),
      html,
      steps,
    })
  })
  return rows
})

// The drawer has no global result modal; "view full" expands a local read-only
// panel beneath the originating row instead.
function onShowResult(rowId: string, content: string, title: string) {
  resultView.value = { rowId, content, title }
}

// Whole-run rollup for the summary header. Token/elapsed totals are not carried
// on the raw history pages, so those cells render the em-dash placeholder.
function summaryStatus(item: SessionItem | null, needsInput: boolean): RunTraceStatus | undefined {
  if (needsInput) return 'queued'
  switch (item?.runStatus) {
    case 'running': return 'running'
    case 'queued': return 'queued'
    case 'failed':
    case 'timeout': return 'error'
    case 'cancelled':
    case 'interrupted': return 'cancelled'
    // 'idle' 只代表「当前没在跑」——`sessions.list` 对非运行会话一律发 idle，
    // 既包括从未运行的空会话，也包括上一轮失败的会话。映射成 success 会让
    // 检查器无条件宣称「已完成」（无证据的成功声明），按原值呈现。
    case 'idle': return 'idle'
    default: return undefined
  }
}

const summary = computed<RunTraceSummary>(() => ({
  status: summaryStatus(props.item, props.needsInput === true),
  executor: props.agentName,
  elapsedMs: null,
  tokens: null,
  steps: transcriptRows.value.reduce((count, row) => count + row.steps.length, 0),
  loading: loading.value,
}))

function scrollToBottom() {
  cancelInspectAnchorStabilization()
  nextTick(() => {
    if (bodyRef.value) bodyRef.value.scrollTop = bodyRef.value.scrollHeight
  })
}

function reload() {
  if (!props.item) return
  cancelInspectAnchorStabilization()
  const generation = ++inspectAnchorGeneration
  const key = props.item.key
  void load(key).then(() => {
    if (generation === inspectAnchorGeneration && props.open && props.item?.key === key) {
      scrollToBottom()
    }
  })
}

async function onLoadEarlier() {
  cancelInspectAnchorStabilization()
  const generation = ++inspectAnchorGeneration
  const key = props.item?.key
  let anchor: ReturnType<typeof captureVisibleMessageAnchor> = null
  await loadEarlier(() => { anchor = captureVisibleMessageAnchor(bodyRef.value) })
  await nextTick()
  if (generation !== inspectAnchorGeneration || !props.open || props.item?.key !== key) return
  restoreMessageAnchor(anchor)
  stopInspectAnchorStabilization = stabilizeMessageAnchor(anchor, {
    isCurrent: () => props.open
      && props.item?.key === key
      && generation === inspectAnchorGeneration,
  })
}

async function onHistoryRetry() {
  cancelInspectAnchorStabilization()
  const generation = ++inspectAnchorGeneration
  const key = props.item?.key
  let anchor: ReturnType<typeof captureVisibleMessageAnchor> = null
  await retryHistory(() => { anchor = captureVisibleMessageAnchor(bodyRef.value) })
  await nextTick()
  if (generation !== inspectAnchorGeneration || !props.open || props.item?.key !== key) return
  restoreMessageAnchor(anchor)
  stopInspectAnchorStabilization = stabilizeMessageAnchor(anchor, {
    isCurrent: () => props.open
      && props.item?.key === key
      && generation === inspectAnchorGeneration,
  })
}

async function copyKey() {
  if (!props.item) return
  try {
    await copyTextWithFallback(props.item.key)
    keyCopied.value = true
    if (keyCopiedTimer) clearTimeout(keyCopiedTimer)
    keyCopiedTimer = setTimeout(() => { keyCopied.value = false }, 1500)
  } catch {
    pushToast(t('sessions.inspect.copyKeyFailed'), { tone: 'danger' })
  }
}

async function onAbort() {
  const item = props.item
  if (!item || aborting.value) return
  const ok = await confirm({
    title: t('sessions.inspect.abortTitle'),
    body: t('sessions.inspect.abortBody', { title: item.title }),
    primaryLabel: t('sessions.inspect.abortConfirm'),
  })
  if (!ok) return
  aborting.value = true
  try {
    const aborted = await abortSession(item.key)
    pushToast(aborted ? t('sessions.inspect.abortDone') : t('sessions.inspect.abortNone'))
    emit('aborted', item)
  } catch {
    pushToast(t('sessions.inspect.abortFailed'), { tone: 'danger' })
  } finally {
    aborting.value = false
  }
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (!props.open) return
  if (event.key === 'Escape') {
    event.preventDefault()
    emit('close')
    return
  }
  if (event.key !== 'Tab') return
  const rootEl = drawerRef.value
  if (!rootEl) return
  const focusables = Array.from(rootEl.querySelectorAll<HTMLElement>(
    'button:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])'))
  if (focusables.length === 0) return
  const first = focusables[0]
  const last = focusables[focusables.length - 1]
  const active = document.activeElement as HTMLElement | null
  const inside = !!active && rootEl.contains(active)
  if (event.shiftKey && (!inside || active === first)) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (!inside || active === last)) {
    event.preventDefault()
    first.focus()
  }
}

watch(
  () => [props.open, props.item?.key] as const,
  ([open, key], previous) => {
    cancelInspectAnchorStabilization()
    inspectAnchorGeneration += 1
    const wasOpen = previous?.[0] === true
    if (open && key) {
      if (!wasOpen) {
        invokerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null
        document.addEventListener('keydown', onDocumentKeydown)
      }
      keyCopied.value = false
      // 换会话即清空上一会话的交接包读数，绝不把 A 的包冒充成 B 的。
      handoffResult.value = null
      handoffError.value = ''
      void loadWorkspace(props.item?.workspace)
      syncReasoningModels()
      void refreshReasoningModels(key)
      const generation = inspectAnchorGeneration
      void load(key).then(() => {
        if (generation === inspectAnchorGeneration && props.open && props.item?.key === key) {
          scrollToBottom()
        }
      })
      nextTick(() => closeBtn.value?.focus())
    } else if (wasOpen && !open) {
      document.removeEventListener('keydown', onDocumentKeydown)
      resultView.value = null
      reset()
      resetWorkspace()
      if (invokerEl && document.contains(invokerEl)) invokerEl.focus()
      invokerEl = null
    }
  },
)

onUnmounted(() => {
  cancelInspectAnchorStabilization()
  inspectAnchorGeneration += 1
  document.removeEventListener('keydown', onDocumentKeydown)
  if (keyCopiedTimer) clearTimeout(keyCopiedTimer)
})
</script>

<style scoped>
.inspect-overlay {
  background: var(--scrim);
  display: flex;
  inset: 0;
  justify-content: flex-end;
  position: fixed;
  z-index: var(--layer-drawer);
}

.inspect-drawer {
  background: var(--bg-surface);
  border-left: 1px solid var(--border);
  box-shadow: var(--shadow-lg);
  display: flex;
  flex-direction: column;
  height: 100%;
  width: min(560px, 100%);
}

/* Symmetric open/close: scrim fades, panel slides from the right both ways. */
.inspect-enter-active { transition: opacity var(--dur-base) var(--ease-out); }
.inspect-leave-active { transition: opacity var(--dur-fast) var(--ease-in); }
.inspect-enter-from,
.inspect-leave-to { opacity: 0; }
.inspect-enter-active .inspect-drawer { transition: transform var(--dur-base) var(--ease-out); }
.inspect-leave-active .inspect-drawer { transition: transform var(--dur-fast) var(--ease-in); }
.inspect-enter-from .inspect-drawer { transform: translateX(24px); }
.inspect-leave-to .inspect-drawer { transform: translateX(24px); }

@media (prefers-reduced-motion: reduce) {
  .inspect-enter-active,
  .inspect-leave-active,
  .inspect-enter-active .inspect-drawer,
  .inspect-leave-active .inspect-drawer {
    transition: none;
  }
}

.inspect-head {
  align-items: center;
  border-bottom: 1px solid var(--border);
  display: flex;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
}

.inspect-head__icon {
  align-items: center;
  color: var(--text-dim);
  display: inline-flex;
  flex-shrink: 0;
}

.inspect-head__titles {
  flex: 1;
  min-width: 0;
}

.inspect-head__title {
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 600;
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspect-head__lineage {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 2px 0 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspect-meta {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4) 0;
}

.inspect-meta__agent {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 650;
  max-width: 160px;
  overflow: hidden;
  padding: 2px var(--sp-2);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspect-meta__status {
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  font-size: var(--fs-xs);
  font-weight: 650;
  padding: 2px var(--sp-2);
  white-space: nowrap;
}

.inspect-meta__status.is-running {
  background: color-mix(in srgb, var(--ok) 12%, transparent);
  border-color: color-mix(in srgb, var(--ok) 40%, var(--border));
  color: var(--ok);
}

.inspect-meta__status.is-needs-input {
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  border-color: color-mix(in srgb, var(--warn) 50%, var(--border));
  color: var(--warn);
}

.inspect-meta__status.is-queued {
  background: color-mix(in srgb, var(--warn) 10%, transparent);
  border-color: color-mix(in srgb, var(--warn) 35%, var(--border));
  color: var(--warn);
}

.inspect-meta__status.is-failed {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
  color: var(--danger);
}

.inspect-meta__status.is-off {
  color: var(--text-dim);
}

.inspect-meta__stats {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

/* 终止态行：复用 meta 的细字号与既有语义色，不新增卡片。 */
.inspect-terminal {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-2);
  padding: var(--sp-2) var(--sp-4) 0;
}

.inspect-terminal__label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.inspect-terminal__value {
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  font-size: var(--fs-xs);
  font-weight: 650;
  padding: 1px var(--sp-2);
  white-space: nowrap;
}

.inspect-terminal__time {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.inspect-terminal__message {
  color: var(--text-muted);
  flex-basis: 100%;
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
  overflow-wrap: anywhere;
}

.inspect-terminal__message--muted {
  color: var(--text-dim);
}

.inspect-terminal--completed .inspect-terminal__value {
  background: color-mix(in srgb, var(--ok) 12%, transparent);
  border-color: color-mix(in srgb, var(--ok) 40%, var(--border));
  color: var(--ok);
}

.inspect-terminal--failed .inspect-terminal__value,
.inspect-terminal--timeout .inspect-terminal__value,
.inspect-terminal--partial .inspect-terminal__value {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
  color: var(--danger);
}

.inspect-terminal--cancelled .inspect-terminal__value,
.inspect-terminal--interrupted .inspect-terminal__value {
  background: color-mix(in srgb, var(--queued) 12%, transparent);
  border-color: color-mix(in srgb, var(--queued) 38%, var(--border));
  color: var(--queued);
}

.inspect-terminal--unavailable .inspect-terminal__value,
.inspect-terminal--unknown .inspect-terminal__value {
  color: var(--text-dim);
}

/* 会话级 thinking 强度 / 上下文长度编辑行（inspect-meta 下方） */
.inspect-reasoning {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2) var(--sp-3);
  padding: var(--sp-2) var(--sp-4) 0;
}

.inspect-reasoning__field {
  align-items: center;
  display: inline-flex;
  gap: var(--sp-1);
}

.inspect-reasoning__label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  white-space: nowrap;
}

.inspect-reasoning__input {
  font-size: var(--fs-xs);
  padding: 2px var(--sp-2);
}

.inspect-reasoning__hint {
  color: var(--text-dim);
  flex-basis: 100%;
  font-size: var(--fs-xs);
}

.inspect-snippet {
  border-bottom: 1px solid var(--hairline);
  color: var(--text-muted);
  display: -webkit-box;
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
  overflow: hidden;
  overflow-wrap: anywhere;
  padding: var(--sp-2) var(--sp-4) var(--sp-3);
  white-space: pre-wrap;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

/* 上下文交接包：折叠区，展开后是键值读数 + 失败尝试清单。 */
.inspect-handoff {
  border-bottom: 1px solid var(--hairline);
  font-size: var(--fs-xs);
  padding: var(--sp-2) var(--sp-4);
}

.inspect-handoff__summary {
  color: var(--text-muted);
  cursor: pointer;
  font-weight: 600;
}

.inspect-handoff__summary code {
  color: var(--text-dim);
  font-weight: 400;
}

.inspect-handoff__controls {
  margin-top: var(--sp-2);
}

.inspect-handoff__error {
  color: var(--danger);
  margin: var(--sp-2) 0 0;
  overflow-wrap: anywhere;
}

.inspect-handoff__fields {
  display: grid;
  gap: var(--sp-1);
  margin: var(--sp-2) 0 0;
}

.inspect-handoff__fields div {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: 110px minmax(0, 1fr);
}

.inspect-handoff__fields dt {
  color: var(--text-dim);
  font-family: var(--font-mono);
}

.inspect-handoff__fields dd {
  color: var(--text);
  margin: 0;
  overflow-wrap: anywhere;
}

.inspect-handoff__stats,
.inspect-handoff__carry,
.inspect-handoff__gaps {
  color: var(--text-muted);
  margin: var(--sp-2) 0 0;
  overflow-wrap: anywhere;
}

.inspect-handoff__list {
  color: var(--text-muted);
  margin: var(--sp-2) 0 0;
  padding-left: var(--sp-4);
}

.inspect-handoff__list code {
  color: var(--text-dim);
}

.inspect-workspace {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-2) var(--sp-4) 0;
}

.inspect-workspace__badge {
  align-items: center;
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  display: inline-flex;
  flex-shrink: 0;
  font-size: var(--fs-xs);
  font-weight: 650;
  gap: 4px;
  padding: 2px var(--sp-2);
  white-space: nowrap;
}

.inspect-workspace__badge.is-bound {
  color: var(--text-muted);
}

/* Unbound / missing roots are the states that used to fail invisibly. */
.inspect-workspace__badge.is-unbound,
.inspect-workspace__badge.is-missing {
  background: color-mix(in srgb, var(--warn) 12%, transparent);
  border-color: color-mix(in srgb, var(--warn) 45%, var(--border));
  color: var(--warn);
}

.inspect-workspace__root {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspect-body {
  background: var(--bg);
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--sp-3);
  overflow-y: auto;
  padding: var(--sp-4);
}

.inspect-body:focus-visible {
  box-shadow: inset 0 0 0 2px var(--border-focus);
  outline: none;
}

.inspect-state {
  align-items: center;
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-8) var(--sp-4);
}

.inspect-state__text {
  font-size: var(--fs-sm);
  margin: 0;
}

.inspect-empty {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: 0;
  padding: var(--sp-6) 0;
  text-align: center;
}

.inspect-msg {
  border-left: 2px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding-left: var(--sp-3);
}

.inspect-msg--user {
  border-left-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}

.inspect-msg--agent {
  border-left-color: var(--border-strong);
}

.inspect-msg__role {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 650;
  letter-spacing: var(--track-tabular);
  text-transform: uppercase;
}

.inspect-msg--user .inspect-msg__role {
  color: var(--accent);
}

.inspect-msg__text {
  color: var(--text);
  font-size: var(--fs-sm);
  line-height: 1.6;
  min-width: 0;
  overflow-wrap: break-word;
}

.inspect-msg__text :deep(p) {
  margin: 0 0 var(--sp-2);
}

.inspect-msg__text :deep(p:last-child) {
  margin-bottom: 0;
}

.inspect-msg__text :deep(ul),
.inspect-msg__text :deep(ol) {
  margin: 0 0 var(--sp-2);
  padding-left: var(--sp-5);
}

.inspect-msg__text :deep(pre) {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  margin: 0 0 var(--sp-2);
  overflow-x: auto;
  padding: var(--sp-2) var(--sp-3);
}

.inspect-msg__text :deep(code) {
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.inspect-msg__text :deep(.code-lang) {
  color: var(--text-dim);
  display: block;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.inspect-msg__text :deep(blockquote) {
  border-left: 2px solid var(--border-strong);
  color: var(--text-muted);
  margin: 0 0 var(--sp-2);
  padding-left: var(--sp-3);
}

.inspect-msg__text :deep(a) {
  color: var(--accent);
}

.inspect-msg__result {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
}

.inspect-msg__result-head {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
}

.inspect-msg__result-title {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 650;
  letter-spacing: var(--track-tabular);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  text-transform: uppercase;
  white-space: nowrap;
}

.inspect-msg__result-pre {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  margin: 0;
  max-height: 240px;
  overflow: auto;
  white-space: pre-wrap;
  word-break: break-word;
}

.inspect-actions {
  align-items: center;
  border-top: 1px solid var(--border);
  display: flex;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
}

.inspect-abort {
  border-color: color-mix(in srgb, var(--danger) 35%, var(--border));
  color: var(--danger);
}

.inspect-abort:hover:not(:disabled) {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  border-color: color-mix(in srgb, var(--danger) 50%, var(--border));
  color: var(--danger);
}
</style>