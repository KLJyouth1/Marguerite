<template>
  <div
    class="msg-ai"
    :class="{
      'msg-ai--share-mode': shareMode && !message.stopNotice,
      'msg-ai--share-selected': shareSelected && !message.stopNotice,
      'msg-ai--stop-notice': message.stopNotice,
    }"
    :data-message-id="message.messageId"
    :data-share-message-id="message.stopNotice ? undefined : shareMessageId"
    :data-share-selected="shareSelected && !message.stopNotice ? 'true' : undefined"
    @click="onMessageClick"
  >
    <button
      v-if="shareMode && !message.stopNotice"
      type="button"
      class="chat-share-picker"
      :class="{ 'is-selected': shareSelected }"
      :aria-pressed="shareSelected"
      :title="shareSelected ? 'Remove from share image' : 'Add to share image'"
      :aria-label="shareSelected ? 'Remove from share image' : 'Add to share image'"
      @click.stop="emit('toggleShare', shareMessageId)"
    >
      <Icon v-if="shareSelected" name="check" :size="13" />
    </button>
    <div class="msg-ai-main">
      <TurnHead :model="headModel" />
      <TurnAnswer :model="answerModel" @citation="onCitation" />
      <TurnSpine
        :model="spineModel"
        @toggle-tool-group="$emit('toggleToolGroup', $event)"
        @toggle-tool-item="$emit('toggleToolItem', $event)"
        @show-tool-result="(content, title, context) => $emit('showToolResult', content, title, context)"
        @resolve-interrupt="(id, decision) => $emit('resolveInterrupt', id, decision)"
        @extend-interrupt="id => $emit('extendInterrupt', id)"
        @clarify-submit="(fields, request) => $emit('clarifySubmit', fields, request)"
        @clarify-dismiss="$emit('clarifyDismiss')"
        @plan-implement-current="$emit('planImplementCurrent', $event)"
        @plan-implement-new="$emit('planImplementNew', $event)"
        @plan-replan="$emit('planReplan', $event)"
        @plan-reuse-last="$emit('planReuseLast', $event)"
      />

      <TurnTray
        ref="trayRef"
        :model="trayModel"
        @download-artifact="$emit('downloadArtifact', $event)"
        @open-artifact="$emit('openArtifact', $event)"
        @open-task-panel="$emit('openTaskPanel')"
        @stats="onTurnChangeStats"
        @turn-changes-reverted="$emit('turnChangesReverted', $event)"
      >
        <template #receipt>
          <TurnReceipt :model="receiptModel" />
        </template>
      </TurnTray>

      <div v-if="showFooter" class="msg-ai-footer">
        <span
          v-if="isCronMessage"
          class="msg-provenance-chip"
          :title="cronBadgeTitle"
        >
          <Icon name="cron" :size="11" />
          {{ t('chat.provenance.scheduled') }}
        </span>
        <div v-if="message.meta" class="msg-ai-meta">
          <span
            v-if="hasMetaDetails"
            ref="metaMoreRef"
            class="msg-meta__more"
            @mouseenter="metaHovered = true"
            @mouseleave="metaHovered = false"
            @keydown.escape.stop="closeMetaDetails"
            @focusout="onMetaFocusOut"
          >
            <button
              ref="metaTriggerRef"
              type="button"
              class="msg-meta__more-btn"
              :aria-expanded="metaDetailsOpen"
              :aria-controls="metaDetailsId"
              :aria-label="t('chat.usageDetails')"
              @click="metaPinned = !metaPinned"
            >
              <Icon name="info" :size="12" />
            </button>
            <div
              v-if="metaDetailsOpen"
              :id="metaDetailsId"
              class="msg-meta-popover"
              role="group"
              :aria-label="t('chat.usageDetails')"
            >
              <div v-if="message.meta.model && !message.meta.ensemble" class="msg-meta-popover__row">
                <span class="msg-meta-popover__label">{{ t('chat.msgMeta.model') }}</span>
                <span class="msg-meta-popover__value">{{ message.meta.modelShort }}</span>
              </div>
              <div v-if="message.meta.costUsd && !message.meta.ensemble" class="msg-meta-popover__row">
                <span class="msg-meta-popover__label">{{ t('chat.msgMeta.cost') }}</span>
                <span class="msg-meta-popover__value">{{ fmtUsd(message.meta.costUsd) }}</span>
              </div>
              <div v-if="message.meta.hasTokens" class="msg-meta-popover__row">
                <span class="msg-meta-popover__label">{{ t('chat.msgMeta.tokens') }}</span>
                <span class="msg-meta-popover__value">&#8593;{{ fmtTok(message.meta.input) }} &#8595;{{ fmtTok(message.meta.output) }}</span>
              </div>
              <div v-if="message.meta.cachedTokens" class="msg-meta-popover__row">
                <span class="msg-meta-popover__label">{{ t('chat.msgMeta.cache') }}</span>
                <span class="msg-meta-popover__value">{{ fmtTok(message.meta.cachedTokens) }}</span>
              </div>
              <div v-if="message.meta.reasoningTokens" class="msg-meta-popover__row">
                <span class="msg-meta-popover__label">{{ t('chat.msgMeta.think') }}</span>
                <span class="msg-meta-popover__value">{{ fmtTok(message.meta.reasoningTokens) }}</span>
              </div>
              <template v-if="message.meta.ensemble">
                <div class="msg-meta-popover__divider"></div>
                <div class="msg-meta-popover__row">
                  <span class="msg-meta-popover__label">{{ t('chat.msgMeta.ensemble') }}</span>
                  <span class="msg-meta-popover__value">{{ ensembleSummary }}</span>
                </div>
                <div class="msg-meta-popover__row">
                  <span class="msg-meta-popover__label">{{ t('chat.msgMeta.cost') }}</span>
                  <span class="msg-meta-popover__value">{{ fmtUsd(message.meta.ensemble.costUsd || message.meta.costUsd) }}</span>
                </div>
                <div v-if="message.meta.ensemble.fallbackUsed" class="msg-meta-popover__row">
                  <span class="msg-meta-popover__label">{{ t('chat.msgMeta.fallback') }}</span>
                  <span class="msg-meta-popover__value">{{ t('chat.msgMeta.fallbackUsed') }}</span>
                </div>
                <div class="msg-meta-popover__models" :aria-label="t('chat.msgMeta.ensembleModelsAria')">
                  <div
                    v-for="member in message.meta.ensemble.models"
                    :key="`${member.role}:${member.provider}:${member.model}`"
                    class="msg-meta-popover__model"
                  >
                    <span class="msg-meta-popover__model-role" :title="ensembleRole(member.role, member.label)">{{ ensembleRole(member.role, member.label) }}</span>
                    <span class="msg-meta-popover__model-name" :title="member.model">{{ member.modelShort }}</span>
                    <span class="msg-meta-popover__model-cost">{{ fmtUsd(member.costUsd) }}</span>
                  </div>
                </div>
              </template>
            </div>
          </span>
        </div>
        <div v-if="!shareMode && !message.stopNotice" class="msg-ai-actions">
          <button
            type="button"
            class="msg-action"
            :class="{ 'msg-action--ok': copyState === 'ok', 'msg-action--err': copyState === 'err' }"
            :title="copyTitle"
            :aria-label="copyTitle"
            @click="onCopyClick"
          >
            <Icon :name="copyIconName" :size="12" />
          </button>
          <span class="msg-copy-live" aria-live="polite">{{ copyLiveText }}</span>
          <button
            type="button"
            class="msg-action"
            data-testid="quote-message-action"
            :title="t('chat.quote')"
            :aria-label="t('chat.quote')"
            @click="$emit('quote', message)"
          >
            <Icon name="quote" :size="12" />
          </button>
          <button
            v-if="showFullMessageAction"
            type="button"
            class="msg-action"
            data-testid="full-message-action"
            :title="t('chat.fullMessage.open')"
            :aria-label="t('chat.fullMessage.open')"
            @click="$emit('showFullMessage', message)"
          >
            <Icon name="expand" :size="12" />
          </button>
          <button type="button" class="msg-action" :title="t('chat.regenerate')" :aria-label="t('chat.regenerate')" @click="$emit('regenerate', message)">
            <Icon name="refresh" :size="12" />
          </button>
          <template v-if="feedbackDecisionId">
            <button
              type="button"
              class="msg-action msg-action--vote"
              :class="{ 'msg-action--ok': feedbackRating === 'up' }"
              :disabled="feedbackBusy"
              :aria-pressed="feedbackRating === 'up'"
              :title="feedbackUpTitle"
              :aria-label="feedbackUpTitle"
              @click="onFeedbackClick('up')"
            >
              <Icon name="thumbs-up" :size="12" />
            </button>
            <button
              type="button"
              class="msg-action msg-action--vote"
              :class="{ 'msg-action--err': feedbackRating === 'down' }"
              :disabled="feedbackBusy"
              :aria-pressed="feedbackRating === 'down'"
              :title="feedbackDownTitle"
              :aria-label="feedbackDownTitle"
              @click="onFeedbackClick('down')"
            >
              <Icon name="thumbs-down" :size="12" />
            </button>
          </template>
          <button
            v-if="isTip"
            type="button"
            class="msg-action msg-action--fork"
            data-testid="fork-conversation"
            :disabled="forkBusy"
            :title="t('chat.forkConversation')"
            :aria-label="t('chat.forkConversation')"
            @click="$emit('fork')"
          >
            <Icon name="fork" :size="12" />
          </button>
          <time v-if="timeIso" class="msg-time" :datetime="timeIso" :title="timeFull">
            <span class="msg-time__abs">{{ timeAbs }}</span>
            <span v-if="timeRel" class="msg-time__dot" aria-hidden="true">·</span>
            <span v-if="timeRel" class="msg-time__rel">{{ timeRel }}</span>
          </time>
        </div>
      </div>

      <TurnInterrupt
        :model="interruptModel"
        @resolve-interrupt="(id, decision) => $emit('resolveInterrupt', id, decision)"
        @extend-interrupt="id => $emit('extendInterrupt', id)"
        @clarify-submit="(fields, request) => $emit('clarifySubmit', fields, request)"
        @clarify-dismiss="$emit('clarifyDismiss')"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import TurnHead from '@/components/chat/turn/TurnHead.vue'
import TurnAnswer from '@/components/chat/turn/TurnAnswer.vue'
import TurnSpine from '@/components/chat/turn/TurnSpine.vue'
import TurnTray from '@/components/chat/turn/TurnTray.vue'
import TurnReceipt from '@/components/chat/turn/TurnReceipt.vue'
import TurnInterrupt from '@/components/chat/turn/TurnInterrupt.vue'
import type {
  TurnAnswerModel,
  TurnHeadModel,
  TurnInterruptModel,
  TurnReceiptModel,
  TurnSpineModel,
  TurnTrayModel,
} from '@/components/chat/turn/types'
import type { TurnSummaryFallback } from '@/features/turn-summary/turnMetrics'
import { useChatRouteFeedback } from '@/composables/chat/useChatRouteFeedback'
import { useCopyFeedback } from '@/composables/chat/useCopyFeedback'
import { useRelativeNow } from '@/composables/useRelativeNow'
import { extractStampPath, stampWorkspacePath } from '@/utils/chat/verifyStamp'
import { provenanceBadge } from '@/utils/chat/provenance'
import type {
  ChatRenderedMessage,
  ChatStreamTimelineItem,
  ChatToolCall,
  ChatToolCallGroup,
  ChatToolCallRenderItem,
  ToolResultContext,
} from '@/types/chat'
import type { ChatPart } from '@/types/parts'
import type { ArtifactPayload } from '@/types/rpc'
import type {
  PlanCardAction,
  PlanCardActionTarget,
} from '@/types/plans'
import {
  projectAssistantActivity,
  type AssistantActivityLifecycle,
} from '@/utils/chat/assistantActivity'
import { computerUseEventsFromToolCalls } from '@/utils/chat/toolPayload'
import {
  readAssistantActivityDuration,
  writeAssistantActivityDuration,
} from '@/utils/chat/activityDisclosureState'
import { absoluteTime, fullTime, isoTime, sessionListTime } from '@/utils/messageTime'
import {
  turnOutcomeDurationSeconds,
  turnOutcomePresentation,
} from '@/utils/chat/turnOutcome'

const props = defineProps<{
  message: ChatRenderedMessage
  index: number
  shareMode: boolean
  shareSelected: boolean
  shareMessageId: string
  renderMarkdown: (text: string) => string
  fmtTok: (value: number) => string
  toolCallGroups: (calls: ChatToolCall[], baseKey: string) => ChatToolCallGroup[]
  isToolGroupOpen: (groupId: string) => boolean
  isToolItemOpen: (renderKey: string) => boolean
  toolGroupStatusText: (group: ChatToolCallGroup) => string
  toolStatusText: (call: ChatToolCallRenderItem) => string
  toolSecondaryText: (call: ChatToolCallRenderItem) => string
  copyMessage: (message: ChatRenderedMessage) => Promise<boolean>
  artifactNavigationItems?: ArtifactPayload[]
  sessionKey?: string
  authToken?: string
  workbenchEnabled?: boolean
  /** True for a durable completed turn tip, or the legacy current-tip fallback. */
  isTip?: boolean
  forkBusy?: boolean
  planActionPending?: PlanCardAction | null
  planActionsDisabled?: boolean
  showTurnOutcome?: boolean
  /** 仅本会话最后一条 assistant 渲染「本轮小结」，避免历史轮次刷屏。 */
  showTurnSummary?: boolean
  /** 本回合起始时间（一般为配对的用户消息时间戳），交付回执据此裁剪证据窗口 */
  turnStartedAt?: string | number | null
  /**
   * 宿主是否真的接了「在任务面板查看全部产物」的目的地（REQ-CHAT-04）。
   * 不传 = 没有目的地：产物摘要条不折叠、也不出现入口（REQ-NAV-06）。
   */
  taskPanelAvailable?: boolean
}>()

const emit = defineEmits<{
  regenerate: [message: ChatRenderedMessage]
  toggleShare: [messageId: string]
  downloadArtifact: [artifact: ArtifactPayload]
  openArtifact: [artifact: ArtifactPayload]
  toggleToolGroup: [groupId: string]
  toggleToolItem: [renderKey: string]
  showToolResult: [content: string, title: string, context?: ToolResultContext]
  showFullMessage: [message: ChatRenderedMessage]
  quote: [message: ChatRenderedMessage]
  fork: []
  resolveInterrupt: [id: string, decision: 'allow-once' | 'allow-always' | 'deny']
  extendInterrupt: [id: string]
  clarifySubmit: [fields: Record<string, string>, request?: NonNullable<Extract<import('@/types/parts').ChatPart, { type: 'interrupt' }>['clarify']>]
  clarifyDismiss: []
  planImplementCurrent: [target: PlanCardActionTarget]
  planImplementNew: [target: PlanCardActionTarget]
  planReplan: [target: PlanCardActionTarget]
  /** D-05/T08：复用上次计划（target.revisionId = 复用候选 revision）。 */
  planReuseLast: [target: PlanCardActionTarget]
  turnChangeStats: [payload: { files: number, canRevert: boolean }]
  turnChangesReverted: [count: number]
  /** 产物摘要条上的「全部 N 项 · 在任务面板查看」：由宿主打开统一任务面板。 */
  openTaskPanel: []
}>()

// Absolute label is static; only the relative label subscribes to the shared
// clock, so a tick re-evaluates one cheap computed per visible bubble.
const { t } = useI18n()

// Routing feedback: buttons only exist when the turn carries a V017 decision
// id (router actually decided this turn). The copy differs by execution kind —
// a single-model rating judges the tier choice, an ensemble rating judges the
// aggregated answer (backend excludes it from tier training accordingly).
const routeFeedback = useChatRouteFeedback()
const feedbackDecisionId = computed(() => props.message.meta?.decisionId)
const feedbackRating = computed(() => routeFeedback.ratingFor(feedbackDecisionId.value))
const feedbackBusy = computed(() => routeFeedback.busy(feedbackDecisionId.value))
const feedbackUpTitle = computed(() =>
  props.message.meta?.ensemble ? t('chat.routeFeedback.upEnsemble') : t('chat.routeFeedback.up'),
)
const feedbackDownTitle = computed(() =>
  props.message.meta?.ensemble ? t('chat.routeFeedback.downEnsemble') : t('chat.routeFeedback.down'),
)
function onFeedbackClick(rating: 'up' | 'down') {
  const id = feedbackDecisionId.value
  if (id) void routeFeedback.submit(id, rating)
}

const now = useRelativeNow()
const timeIso = computed(() => isoTime(props.message.ts))
const timeAbs = computed(() => absoluteTime(props.message.ts))
const timeRel = computed(() => sessionListTime(props.message.ts, now.value))
const timeFull = computed(() => fullTime(props.message.ts))

// Reasoning still comes from the normalized parts surface. The visible answer
// is projected separately from authoritative message.text below; timeline text
// is never treated as a terminal-answer heuristic.
const reasoningPart = computed(
  () =>
    props.message.parts?.find(
      (part): part is Extract<ChatPart, { type: 'reasoning' }> => part.type === 'reasoning',
    ) ?? null,
)
// Inline interrupt parts (approval / clarify) fold into the body order after
// text/tools and before the ending; render them through the shared adapter.
const interruptParts = computed(
  () =>
    props.message.parts?.filter(
      (part): part is Extract<ChatPart, { type: 'interrupt' }> => part.type === 'interrupt',
    ) ?? [],
)
const timelineResolvedInterruptKeys = computed(() => new Set(
  props.message.timelineItems
    ?.filter(
      (item): item is Extract<import('@/types/chat').ChatStreamTimelineItem, { type: 'interrupt' }> =>
        item.type === 'interrupt' && !!item.part.resolution,
    )
    .map(item => item.part.key) ?? [],
))
const standaloneInterruptParts = computed(() =>
  interruptParts.value.filter(part => !timelineResolvedInterruptKeys.value.has(part.key)),
)
const planParts = computed(
  () =>
    props.message.parts?.filter(
      (part): part is Extract<ChatPart, { type: 'plan' }> => part.type === 'plan',
    ) ?? [],
)
const hasPlan = computed(() => planParts.value.length > 0)
// The persisted activity timeline for this finished turn. Empty (fold hidden)
// for OFF-mode turns and reloaded threads, which carry no snapshot.
const statusHistory = computed(() => props.message.statusHistory ?? [])
const outcomePresentation = computed(() => turnOutcomePresentation(props.message.turnOutcome))

// 历史轮次拿不到计时（事件流已结束），只保留能从 usage / 工具列表确证的事实；
// 其余字段由 TurnSummaryCard 显示 `—`，不补默认值。
const turnSummaryFallback = computed<TurnSummaryFallback>(() => {
  const meta = props.message.meta
  return {
    toolCalls: props.message.toolCalls ? props.message.toolCalls.length : null,
    inputTokens: meta?.hasTokens ? meta.input : null,
    outputTokens: meta?.hasTokens ? meta.output : null,
    // messageMeta 把缺失的 cost_usd 归零；0 无法与「免费」区分，历史行一律按
    // 未回传处理，避免把未知金额渲染成 $0。
    costUsd: meta && meta.costUsd > 0 ? meta.costUsd : null,
    model: meta?.modelShort || meta?.model || '',
  }
})
const showTurnSummaryCard = computed(() =>
  props.showTurnSummary === true && !props.message.stopNotice,
)

/**
 * 本回合的变更文件数（由 TurnSummaryCard 的 `stats` 事件回填，同时原样上抛给
 * ChatView 的「下一步建议」，emits 契约不变）。
 *
 * 只用于层级：`0` 时把「变更」那一块整段收掉（工单 A-4「有文件时一个 chip、
 * 无则不渲染」）。注意 `stats` 对「清单为空」与「加载失败 / 无法归属」都给 0，
 * 所以这里只压掉 chip 表头与「本轮未修改任何文件」这一行，
 * 其余状态注记（unscoped / degraded / error）照旧如实可见。
 */
const turnChangeFiles = ref(0)
function onTurnChangeStats(payload: { files: number, canRevert: boolean }) {
  turnChangeFiles.value = Number.isFinite(payload?.files) ? Math.max(0, payload.files) : 0
  emit('turnChangeStats', payload)
}

function epochMilliseconds(value: string | number | null | undefined): number {
  if (value == null) return 0
  const parsed = typeof value === 'number'
    ? value
    : /^\d+(?:\.\d+)?$/.test(value.trim())
      ? Number(value)
      : Date.parse(value)
  if (!Number.isFinite(parsed) || parsed <= 0) return 0
  return parsed < 100_000_000_000 ? parsed * 1000 : parsed
}

const measuredActivityDurationSeconds = computed(() => {
  const startedAt = statusHistory.value
    .map(entry => epochMilliseconds(entry.at))
    .filter(value => Number.isFinite(value) && value > 0)
    .sort((left, right) => left - right)[0]
  const endedAt = epochMilliseconds(props.message.ts)
  if (!startedAt || !Number.isFinite(endedAt) || endedAt <= startedAt) return 0
  const duration = Math.floor((endedAt - startedAt) / 1000)
  return duration > 0 && duration < 24 * 60 * 60 ? duration : 0
})
const isCronMessage = computed(() => props.message.provenanceKind === 'cron')
const safeCronSourceTool = computed(() => {
  const value = String(props.message.provenanceSourceTool || '').trim()
  return /^[a-zA-Z0-9_.:-]{1,80}$/.test(value) ? value : ''
})
const cronBadgeTitle = computed(() => safeCronSourceTool.value
  ? t('chat.provenance.cronSource', { tool: safeCronSourceTool.value })
  : t('chat.provenance.cron'))
const showFooter = computed(() =>
  planParts.value.length === 0
  && (!!props.message.meta || (!props.shareMode && !props.message.stopNotice)),
)

// 「完整消息」只在长回答上出现：短消息直接复制即可，弹窗反而多一步。
const FULL_MESSAGE_MIN_CHARS = 600
const showFullMessageAction = computed(() =>
  (props.message.text || '').trim().length >= FULL_MESSAGE_MIN_CHARS,
)

// A citation pill in the body asks the paired SourcesRow to reveal + highlight
// the source it points at. No-op when no SourcesRow is mounted (which only
// happens when there are no sources, so the body has no pills either).
const trayRef = ref<InstanceType<typeof TurnTray> | null>(null)
function onCitation(sourceId: number) {
  trayRef.value?.focusSource(sourceId)
}

const { copyState, copyIconName, copyTitle, copyLiveText, onCopyClick } = useCopyFeedback(
  () => props.copyMessage(props.message),
)

const metaMoreRef = ref<HTMLElement | null>(null)
const metaTriggerRef = ref<HTMLButtonElement | null>(null)
const metaPinned = ref(false)
const metaHovered = ref(false)
const metaDetailsOpen = computed(() => metaPinned.value || metaHovered.value)

// A completed turn that produced artifacts keeps the deliverable and its sources
// together. The message receipt remains a sibling so it never reads as artifact
// metadata or inherits the artifact surface.
const showDoneBlock = computed(() =>
  !!props.message.artifacts?.length && !props.message.isStreaming && !props.message.interrupted,
)

/** 回执在「本回合已收尾 + 非分享/流式态」时出现；没有 turnOutcome 但有真实工具
 *  记录的已完成回合同样渲染（契约 AssistantMessage.receipt.test.ts），避免老回合
 *  「改了东西却拿不出证据」。 */
const showReceipt = computed(() =>
  !!props.sessionKey
  && !props.shareMode
  && !props.message.isStreaming
  && !props.message.interrupted
  && (!!props.showTurnOutcome || turnToolCalls.value.length > 0),
)

/** 本回合所有工具调用（时间线里的调用 + 消息级 toolCalls，后者可能为空）。 */
const turnToolCalls = computed(() => {
  const timelineCalls = (props.message.timelineItems ?? []).flatMap(item =>
    item.type === 'tool-group' ? item.group.calls : [],
  )
  return [...timelineCalls, ...(props.message.toolCalls ?? [])]
})

/** 本回合的 `verify.sh` 戳记路径；没有就返回空串，回执显示「无戳记」。 */
const verifyStampPath = computed(() => {
  for (let i = turnToolCalls.value.length - 1; i >= 0; i -= 1) {
    const raw = extractStampPath(turnToolCalls.value[i]?.result)
    if (!raw) continue
    const path = stampWorkspacePath(raw)
    if (path) return path
  }
  return ''
})

/** 一回合内聚合的 computer_use 监管事件；空数组时卡片不渲染。 */
const computerUseEvents = computed(() =>
  computerUseEventsFromToolCalls(turnToolCalls.value),
)

const FILE_CHANGE_TOOL_NAMES = new Set([
  'write_file',
  'write_scratch',
  'create_file',
  'create_source',
  'edit_file',
  'edit_source',
  'apply_patch',
  'delete_file',
  'copy_file',
  'move_file',
  'append_file',
])

function toolBaseName(name: string): string {
  const normalized = String(name || '')
    .trim()
    .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
    .toLowerCase()
    .replace(/-/g, '_')
  const parts = normalized.split(/__|[.:/]/).filter(Boolean)
  return parts[parts.length - 1] || ''
}

/** 本回合是否真的产生过文件改动线索（写入类工具或已登记产物）。 */
const hasFileChangeTools = computed(() =>
  !!props.message.artifacts?.length
  || turnToolCalls.value.some(call => FILE_CHANGE_TOOL_NAMES.has(toolBaseName(call.name))),
)

/** 文件改动只在回合收尾、非分享/流式态显示（与回执同一时机）。 */
const showFileChanges = computed(() =>
  !!props.showTurnOutcome
  && !!props.sessionKey
  && !props.shareMode
  && !props.message.isStreaming
  && !props.message.interrupted
  && hasFileChangeTools.value,
)

const hasMetaDetails = computed(() => {
  const meta = props.message.meta
  if (!meta) return false
  return !!(
    meta.model
    || meta.costUsd
    || meta.hasTokens
    || meta.cachedTokens > 0
    || meta.reasoningTokens > 0
    || meta.ensemble
  )
})

/** 角色行上的紧凑元信息：模型 + 上下行 token。完整费用/缓存/推理明细仍在信息弹层。 */
const compactMeta = computed(() => {
  const meta = props.message.meta
  if (!meta) return ''
  const parts: string[] = []
  if (meta.modelShort) parts.push(meta.modelShort)
  if (meta.hasTokens) {
    parts.push(`↑${props.fmtTok(meta.input)} ↓${props.fmtTok(meta.output)}`)
  }
  return parts.join(' · ')
})

/** 转述来源徽标：只认后端声明的 provenanceKind（缺失即不显示）。 */
const provenance = computed(() => provenanceBadge(props.message.provenanceKind))
const provenanceLabel = computed(() => (provenance.value ? t(provenance.value.labelKey) : ''))
const provenanceTitle = computed(() => {
  const source = props.message.provenanceSourceTool || props.message.provenanceSourceSessionKey
  return source ? `${provenanceLabel.value} · ${source}` : provenanceLabel.value
})

const ensembleSummary = computed(() => {
  const ensemble = props.message.meta?.ensemble
  if (!ensemble) return ''
  const requests = ensemble.requestCount > 0 ? `${ensemble.requestCount} requests` : ''
  const profile = ensemble.profile && ensemble.profile !== 'llm_ensemble' ? ensemble.profile : ''
  return [profile, requests].filter(Boolean).join(' · ') || `${ensemble.modelCount} models`
})

const metaDetailsId = computed(
  () => `msg-meta-details-${props.message.messageId || props.message.id || props.index}`,
)

function closeMetaDetails() {
  if (!metaDetailsOpen.value) return
  metaPinned.value = false
  metaHovered.value = false
  metaTriggerRef.value?.focus()
}

function onMetaFocusOut(event: FocusEvent) {
  const next = event.relatedTarget
  if (next instanceof Node && metaMoreRef.value?.contains(next)) return
  if (next === null) return
  metaPinned.value = false
}

function onDocumentPointerDown(event: PointerEvent) {
  const root = metaMoreRef.value
  if (!root) return
  if (event.target instanceof Node && root.contains(event.target)) return
  metaPinned.value = false
  metaHovered.value = false
}

watch(metaDetailsOpen, open => {
  if (open) document.addEventListener('pointerdown', onDocumentPointerDown, true)
  else document.removeEventListener('pointerdown', onDocumentPointerDown, true)
})

onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocumentPointerDown, true)
})

const toolMessageIdentity = computed(() => (
  props.message.messageId
  || props.message.id
  || `${props.message.role}-${props.message.sourceIndex ?? props.index}`
))

const toolStateScope = computed(() => JSON.stringify([
  props.sessionKey || '',
  toolMessageIdentity.value,
]))

const legacyTimelineItems = computed<ChatStreamTimelineItem[]>(() => {
  const calls = props.message.toolCalls || []
  // message.id is always set ("${role}-${sourceIndex}") and equals the
  // composable's ownerKey when messageId is absent, so tool renderKeys match the
  // keys toParts folds. The final term only types the fallback and reconstructs
  // the same owner the composable used; it is unreachable while id is set.
  return props.toolCallGroups(calls, toolMessageIdentity.value).map(group => ({
    type: 'tool-group',
    key: group.groupId,
    group,
  }))
})

const activityLifecycle = computed<AssistantActivityLifecycle>(() => {
  if (outcomePresentation.value === 'stopped') return 'interrupted'
  if (outcomePresentation.value === 'interrupted') return 'interrupted'
  // 无新输出但进程仍在：不是失败，活动面板继续按"进行中"呈现，避免折叠成红点。
  if (outcomePresentation.value === 'stalled') return 'working'
  if (outcomePresentation.value === 'timeout') return 'failed'
  if (outcomePresentation.value === 'failed') return 'failed'
  if (props.message.interrupted) return 'interrupted'
  if (props.message.terminalFailure) return 'failed'
  const hasTerminalFailure = !props.message.text.trim()
    && (
      (props.message.toolCalls || []).some(call => call.isError || call.status === 'error')
      || (props.message.timelineItems || []).some(item =>
        item.type === 'tool-group'
        && item.group.calls.some(call => call.isError || call.status === 'error'),
      )
  )
  if (hasTerminalFailure) return 'failed'
  return props.message.isStreaming ? 'working' : 'settled'
})

const activityProjection = computed(() =>
  projectAssistantActivity(
    props.message,
    props.renderMarkdown,
    legacyTimelineItems.value,
    {
      lifecycle: activityLifecycle.value,
      statusHistory: statusHistory.value,
    },
  ),
)

function withoutFailedActivity(
  items: ChatStreamTimelineItem[],
): ChatStreamTimelineItem[] {
  return items.flatMap((item): ChatStreamTimelineItem[] => {
    if (item.type !== 'tool-group') return [item]
    const failedCalls = item.group.calls.filter(
      call => call.isError || call.status === 'error',
    )
    // Some restored histories only carry the failure marker on the group.
    // Treat that group-level state as authoritative when no call-level marker
    // survived serialization.
    if (
      (item.group.isError || item.group.status === 'error')
      && failedCalls.length === 0
    ) {
      return []
    }
    const calls = item.group.calls.filter(
      call => !call.isError && call.status !== 'error',
    )
    if (calls.length === 0) return []
    const isRunning = calls.some(call => call.isRunning)
    return [{
      ...item,
      group: {
        ...item.group,
        calls,
        isRunning,
        isError: false,
        status: isRunning
          ? ''
          : calls.every(call => call.status === 'success')
            ? 'success'
            : '',
      },
    }]
  })
}

const visibleActivityItems = computed(() =>
  withoutFailedActivity(activityProjection.value.activityItems),
)
const visibleLegacyTimelineItems = computed(() =>
  withoutFailedActivity(props.message.timelineItems ?? []),
)
const visibleActivityCallKeys = computed(() => new Set(
  visibleActivityItems.value.flatMap(item =>
    item.type === 'tool-group'
      ? item.group.calls.map(call => call.renderKey)
      : [],
  ),
))
const visibleActivityClusters = computed(() =>
  activityProjection.value.activityClusters.filter(cluster =>
    !cluster.isFailure
    && cluster.calls.some(call => visibleActivityCallKeys.value.has(call.renderKey)),
  ),
)
const visibleActivityProjection = computed(() => ({
  ...activityProjection.value,
  activityClusters: visibleActivityClusters.value,
}))
const hasVisibleActivityItem = computed(() => visibleActivityItems.value.length > 0)
const hasActivity = computed(() =>
  !!reasoningPart.value
  || hasVisibleActivityItem.value
  || statusHistory.value.length > 0,
)

const activityStepCount = computed(() => Math.max(
  1,
  visibleActivityClusters.value.length
    + activityProjection.value.statusSteps.filter(step => step.category !== 'maintenance').length
    + (reasoningPart.value ? 1 : 0),
))
// Keep live work visible without making its expansion sticky. The disclosure
// follows this lifecycle default in both directions, so terminal states fold
// automatically while a later user click can still inspect the finished work.
//
// 思考可见性（真机反馈「模型的思考我总是看不见」）：这一轮**只有思考**时
// （没有工具调用、没有状态步骤），settled 后折叠外层活动区只会剩下
// 「思考了 7 秒 · 65 字」一行摘要，正文必须再点一次才出现。
// 只有思考时默认展开；长文仍由 ReasoningPart 按 600 字阈值自行折叠，
// 不会把整段思考一次铺满屏幕。
const activityHasOnlyReasoning = computed(() =>
  !!reasoningPart.value
  && !hasVisibleActivityItem.value
  && statusHistory.value.length === 0,
)
const activityDefaultOpen = computed(() =>
  activityLifecycle.value === 'working'
  || activityLifecycle.value === 'answering'
  || activityHasOnlyReasoning.value,
)
const activityCompletionConfirmed = computed(() =>
  activityLifecycle.value === 'settled'
  && !props.message.isStreaming
  && interruptParts.value.every(part =>
    !part.busy
    && (part.resolution === 'approved' || part.resolution === 'replied'),
  ),
)
const activityTurnIdentity = computed(() =>
  props.message.turnKey || toolMessageIdentity.value,
)

/**
 * 本回合的**结束**时间（epoch ms）。
 *
 * 不能用 `message.ts`：它是助手消息创建（回合开始）时间，拿它当 `until`
 * 会把本轮随后发生的工具调用与产物全部裁掉，回执于是显示「回执不可用 / 未验证」，
 * 文件更改卡也只统计到第一项。`turnMetrics.startedAt + totalMs` 才是真实收尾点；
 * 历史轮次没有指标时退回 `message.ts`（宁可少算，不伪造）。
 */
const turnEndedAt = computed<string | number | null>(() => {
  const metrics = props.message.turnMetrics
  if (
    metrics
    && typeof metrics.startedAt === 'number'
    && typeof metrics.totalMs === 'number'
    && metrics.totalMs > 0
  ) {
    return metrics.startedAt + metrics.totalMs
  }
  return props.message.ts ?? null
})
const activityStateKey = computed(() => JSON.stringify([
  props.sessionKey || '',
  'assistant-activity',
  activityTurnIdentity.value,
  toolMessageIdentity.value,
]))
const activityContinuityKey = computed(() =>
  props.message.turnKey
    ? JSON.stringify([
        props.sessionKey || '',
        'assistant-activity-turn',
        props.message.turnKey,
      ])
    : '',
)
const activityDurationSeconds = computed(() => {
  const outcomeDuration = turnOutcomeDurationSeconds(props.message.turnOutcome)
  if (outcomeDuration > 0) return outcomeDuration
  const measured = measuredActivityDurationSeconds.value
  if (measured > 0) return measured
  const persisted = readAssistantActivityDuration(
    activityStateKey.value,
    activityContinuityKey.value,
  )
  if (persisted > 0) return persisted
  const reasoningSeconds = Math.floor(Number(reasoningPart.value?.seconds || 0))
  return reasoningSeconds > 0 ? reasoningSeconds : 0
})

// Persisting a measured duration is a side effect, so it lives in a watcher
// rather than the computed read path above: renders stay pure, and the value
// is recorded even on rows that never render a disclosure to read it.
watch(
  () => [
    measuredActivityDurationSeconds.value,
    activityStateKey.value,
    activityContinuityKey.value,
  ] as const,
  ([measured, stateKey, continuityKey]) => {
    if (measured > 0) writeAssistantActivityDuration(stateKey, measured, continuityKey)
  },
  { immediate: true },
)

const activityElapsedLabel = computed(() => {
  const seconds = Math.max(0, Math.floor(activityDurationSeconds.value || 0))
  if (seconds <= 0) return ''
  if (seconds < 60) return t('chat.workedForSeconds', { seconds })
  return t('chat.workedForMinutes', {
    minutes: Math.floor(seconds / 60),
    seconds: seconds % 60,
  })
})

const activityCompactElapsedLabel = computed(() => {
  const seconds = Math.max(0, Math.floor(activityDurationSeconds.value || 0))
  if (seconds <= 0) return ''
  if (seconds < 60) return String(t('chat.activityDurationSeconds', { seconds }))
  return String(t('chat.activityDurationMinutes', {
    minutes: Math.floor(seconds / 60),
    seconds: seconds % 60,
  }))
})

// Expanded metadata keeps the activity footprint (capped at two kinds plus a
// "{count} more" descriptor) and the verbose elapsed copy. The collapsed,
// completed row uses the compact elapsed label above instead of an arbitrary
// item count.
const activityDetailLabel = computed(() => {
  const counts = new Map<string, number>()
  for (const cluster of visibleActivityClusters.value) {
    const code = cluster.footprint.code
    const count = Number(cluster.footprint.params.count ?? cluster.callCount)
    counts.set(code, (counts.get(code) ?? 0) + count)
  }
  const descriptors = [...counts].map(([code, count]) => ({ code, count }))
  const parts = descriptors.slice(0, 2).map(part =>
    String(t(part.code, { count: part.count })),
  )
  if (descriptors.length > 2) {
    const remainingCount = descriptors
      .slice(2)
      .reduce((total, part) => total + part.count, 0)
    parts.push(String(t('chat.activity.more', { count: remainingCount })))
  }
  if (activityElapsedLabel.value) parts.push(activityElapsedLabel.value)
  return parts.join(' · ')
})

const completedMaintenanceCount = computed(() =>
  activityProjection.value.statusSteps.filter(step =>
    step.category === 'maintenance' && step.state === 'completed',
  ).length,
)

function withMaintenanceSummary(label: string): string {
  const count = completedMaintenanceCount.value
  if (!count) return label
  const maintenance = count > 1
    ? `${String(t('chat.compact.compacted'))} ×${count}`
    : String(t('chat.compact.compacted'))
  return [label, maintenance].filter(Boolean).join(' · ')
}

/**
 * 过程行的一行索引文案（工单 A-4「过程收成一行『过程 · N 步 · Ns』」）。
 *
 * 复用既有 key `chat.activitySteps`（en「Activity · {count} steps」/
 * zh「活动 · {count} 步」），不新增文案：正文已经在它上面，这一行只是过程的索引，
 * 不再用「本轮结束」这类状态词占主视觉位。异常终态仍如实显示状态 + 计时。
 */
const activityStepCountLabel = computed(() =>
  String(t('chat.activitySteps', { count: activityStepCount.value })),
)

const activitySummaryLabel = computed(() => {
  if (outcomePresentation.value !== 'completed') {
    const label = String(t({
      stopped: 'sessions.status.cancelled',
      interrupted: 'sessions.status.interrupted',
      stalled: 'sessions.status.stalled',
      started_unverified: 'sessions.status.startedUnverified',
      timeout: 'sessions.status.timeout',
      failed: 'sessions.status.failed',
      completed: 'chat.activity.lifecycle.settled',
    }[outcomePresentation.value]))
    return withMaintenanceSummary(
      [label, activityCompactElapsedLabel.value].filter(Boolean).join(' · '),
    )
  }
  if (activityCompletionConfirmed.value) {
    return withMaintenanceSummary([
        activityStepCountLabel.value,
        activityCompactElapsedLabel.value,
      ].filter(Boolean).join(' · '))
  }
  return withMaintenanceSummary(activityDetailLabel.value)
})
const planActivitySummaryLabel = computed(() => [
  String(t('chat.plan.process')),
  activityCompactElapsedLabel.value,
].filter(Boolean).join(' · '))
const displayActivitySummaryLabel = computed(() =>
  hasPlan.value ? planActivitySummaryLabel.value : activitySummaryLabel.value,
)
const displayActivityDetailLabel = computed(() =>
  hasPlan.value ? '' : activityDetailLabel.value,
)

function onMessageClick(event: MouseEvent) {
  if (!props.shareMode) return
  if (props.message.stopNotice) return
  if ((event.target as HTMLElement | null)?.closest('button,a,input,textarea,select')) return
  emit('toggleShare', props.shareMessageId)
}

function fmtUsd(value: number): string {
  const n = Number.isFinite(value) ? Math.max(0, value) : 0
  if (n === 0) return '$0'
  if (n < 0.0001) return '<$0.0001'
  return `$${n.toFixed(6).replace(/\.?0+$/, '')}`
}

function ensembleRole(role: string, label: string): string {
  const normalized = String(role || '').replace(/_/g, ' ')
  if (normalized === 'proposer') return 'proposer'
  if (normalized === 'aggregator') return 'aggregator'
  if (normalized === 'fallback single') return 'fallback'
  return label || normalized || 'member'
}

// ── 六构件呈现模型（设计稿 §十五）──────────────────────────────────────
// 回合级判断仍只有这一份实现：构件只负责把这一块渲染出来，事件原样上抛。
const headModel = computed<TurnHeadModel>(() => ({
  showHeader: props.message.showHeader,
  stopNotice: props.message.stopNotice,
  effortNotice: props.message.effortNotice,
  timeIso: timeIso.value,
  timeAbs: timeAbs.value,
  timeRel: timeRel.value,
  timeFull: timeFull.value,
  compactMeta: compactMeta.value,
  provenance: provenance.value,
  provenanceLabel: provenanceLabel.value,
  provenanceTitle: provenanceTitle.value,
  showOutcome: !!props.showTurnOutcome
    && !!props.message.turnOutcome
    && !hasActivity.value
    && !hasPlan.value,
  outcome: props.message.turnOutcome,
}))

const answerModel = computed<TurnAnswerModel>(() => {
  const projection = activityProjection.value
  return {
    showPlanIntro: hasPlan.value && projection.canSeparateActivity && !!projection.answerPart,
    showAnswer: projection.canSeparateActivity && !!projection.answerPart && !hasPlan.value,
    answerPart: projection.answerPart ?? null,
    sources: props.message.sources ?? [],
    live: activityLifecycle.value === 'working' || activityLifecycle.value === 'answering',
    hasActivity: hasActivity.value,
  }
})

const spineModel = computed<TurnSpineModel>(() => ({
  canSeparate: activityProjection.value.canSeparateActivity,
  hasActivity: hasActivity.value,
  disclosure: {
    lifecycle: activityLifecycle.value,
    stepCount: activityStepCount.value,
    failureCount: 0,
    durationSeconds: activityDurationSeconds.value,
    summaryLabel: displayActivitySummaryLabel.value,
    detailLabel: displayActivityDetailLabel.value,
    phaseLabel: hasPlan.value ? t('chat.plan.process') : '',
    completionConfirmed: activityCompletionConfirmed.value,
    defaultOpen: activityDefaultOpen.value,
    stateKey: activityStateKey.value,
    continuityKey: activityContinuityKey.value,
  },
  reasoning: {
    part: reasoningPart.value,
    live: activityLifecycle.value === 'working' || activityLifecycle.value === 'answering',
    embedded: hasPlan.value,
    hideSummary: hasPlan.value,
    nested: !hasPlan.value,
  },
  timelineVisible: visibleActivityItems.value.length > 0
    || activityProjection.value.statusSteps.length > 0,
  timeline: {
    projection: visibleActivityProjection.value,
    timelineItems: visibleActivityItems.value,
    stateScope: toolStateScope.value,
    isToolGroupOpen: props.isToolGroupOpen,
    isToolItemOpen: props.isToolItemOpen,
    toolGroupStatusText: props.toolGroupStatusText,
    toolStatusText: props.toolStatusText,
    toolSecondaryText: props.toolSecondaryText,
  },
  legacy: {
    items: visibleLegacyTimelineItems.value,
    stateScope: toolStateScope.value,
    isToolGroupOpen: props.isToolGroupOpen,
    isToolItemOpen: props.isToolItemOpen,
    toolGroupStatusText: props.toolGroupStatusText,
    toolStatusText: props.toolStatusText,
    toolSecondaryText: props.toolSecondaryText,
  },
  statusHistory: statusHistory.value,
  plans: planParts.value.map(part => ({ key: part.key, plan: part.plan })),
  planActionsDisabled: props.planActionsDisabled,
  planActionPending: props.planActionPending,
  computerUse: {
    events: computerUseEvents.value,
    sessionKey: props.sessionKey || '',
    authToken: props.authToken,
  },
}))

const trayModel = computed<TurnTrayModel>(() => ({
  showSummary: showTurnSummaryCard.value,
  summary: {
    metrics: props.message.turnMetrics,
    fallback: turnSummaryFallback.value,
    sessionKey: props.sessionKey || '',
    since: props.turnStartedAt ?? null,
    until: turnEndedAt.value,
  },
  turnChangeFiles: turnChangeFiles.value,
  showDoneBlock: showDoneBlock.value,
  truncated: props.message.truncated,
  artifacts: props.message.artifacts ?? [],
  navigationArtifacts: props.artifactNavigationItems,
  sessionKey: props.sessionKey,
  authToken: props.authToken,
  preferWorkbench: props.workbenchEnabled,
  taskPanelAvailable: props.taskPanelAvailable && !props.shareMode,
  toolCalls: props.message.toolCalls ?? [],
  sources: props.message.sources ?? [],
  showFileChanges: showFileChanges.value,
  diffSessionKey: props.sessionKey || '',
}))

const receiptModel = computed<TurnReceiptModel>(() => ({
  showReceipt: showReceipt.value,
  sessionKey: props.sessionKey || '',
  since: props.turnStartedAt ?? null,
  until: turnEndedAt.value,
  stampPath: verifyStampPath.value,
}))

const interruptModel = computed<TurnInterruptModel>(() => ({
  parts: standaloneInterruptParts.value.map(part => ({ key: part.key, part })),
}))
</script>

<style scoped>
.msg-ai-main > :deep(.approval-card),
.msg-ai-main > :deep(.clarify-card) {
  width: 100%;
  max-width: 100%;
  margin-inline: 0;
  box-sizing: border-box;
}

.msg-ai {
  position: relative;
  display: flex;
  gap: 0.625rem;
  /* 会话阅读列：与 ChatView scoped 的 `.msg-ai`（实时流式 / thinking 气泡）**同一口径**，
     两条规则谁在后谁生效都不该改变版式，所以两边必须写成一样的声明。
     `--chat-col` 只当宽度上限（max-width = --chat-col-start），起排在阅读起点
     （--chat-gutter：桌面 64px 让位左侧 minimap 轨道，手机 24px；口径只在 chat-view.css 定义一次），
     宽屏多出来的空间留在右侧。绝不用 `width: var(--chat-col); margin: 0 auto`：
     那会把整段历史推到屏幕几何中心（任务结束后用户点名的「排版错乱」）。 */
  box-sizing: border-box;
  min-width: 0;
  width: 100%;
  max-width: var(--chat-col-start, var(--chat-col, min(calc(100% - 48px), 980px)));
  margin-inline: var(--chat-gutter, 24px) auto;
  padding: var(--chat-row-pad-top, 0.5rem) 0 0.5rem;
  align-items: flex-start;
  text-align: start;
}

.msg-ai--share-mode {
  cursor: pointer;
  /* 勾选态沿用同一条阅读列的左起点，所以横向留边也必须按 --chat-gutter 收，
     否则「24px 左边距 + width: calc(100% - 16px)」会把整行推出容器右侧。 */
  width: min(calc(100% - var(--chat-gutter, 24px) * 2), 1012px);
  max-width: calc(100% - var(--chat-gutter, 24px) * 2);
  box-sizing: border-box;
  padding: 0.5rem 1rem 0.5rem 2.5rem;
  border-radius: var(--radius-lg);
  transition: background var(--dur-base) var(--ease-standard), box-shadow var(--dur-base) var(--ease-standard);
}

.msg-ai--share-mode:hover {
  background: color-mix(in srgb, var(--accent) 5%, transparent);
}

.msg-ai--share-selected {
  background: color-mix(in srgb, var(--accent) 8%, transparent);
  box-shadow: inset 0 0 0 2px var(--accent);
}

/* Checkbox-style selection indicator: empty outlined circle when unselected,
   accent-filled with a check when selected. Always visible in share mode. */
.chat-share-picker {
  position: absolute;
  left: 0.45rem;
  top: 0.65rem;
  z-index: 2;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.5rem;
  height: 1.5rem;
  border: 2px solid var(--border-strong);
  border-radius: var(--radius-full);
  background: var(--bg-surface);
  color: var(--text-muted);
  box-shadow: var(--shadow-md);
  cursor: pointer;
  transition: transform var(--dur-fast) var(--ease-standard), border-color var(--dur-fast) var(--ease-standard), background var(--dur-fast) var(--ease-standard), color var(--dur-fast) var(--ease-standard);
}

.chat-share-picker:hover {
  transform: translateY(-1px);
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border-strong));
}

.chat-share-picker:focus-visible {
  outline: none;
  border-color: var(--accent);
  box-shadow: var(--focus-ring);
}

.chat-share-picker.is-selected {
  border-color: var(--accent);
  background: var(--accent);
  color: var(--accent-foreground);
}

@media (prefers-reduced-motion: reduce) {
  .chat-share-picker {
    transition: none;
  }
}

.msg-ai-main {
  flex: 1;
  min-width: 0;
  max-width: none;
  padding-top: 0.0625rem;
}

/* 角色标签：分组首条才出现（头像 + 名字 + 时间）。 */
:deep(.msg-role-head) {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  min-width: 0;
  margin-bottom: 0.25rem;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.4;
}

:deep(.msg-effort-note) {
  margin: 0 0 0.375rem;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

/* 第 7 条：流被截断时的条内提示。低饱和左侧色条，不抢正文但不会被折叠隐藏。 */
:deep(.msg-truncated-note) {
  margin: 0 0 0.5rem;
  padding: 0.375rem 0.5rem;
  border-left: 2px solid var(--warn);
  border-radius: var(--radius-none) var(--radius-xs) var(--radius-xs) var(--radius-none);
  background: color-mix(in srgb, var(--warn) 10%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

:deep(.msg-role-name) {
  font-weight: 600;
  color: var(--text-muted);
}

:deep(.msg-role-time) {
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

:deep(.msg-role-avatar) {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.25rem;
  height: 1.25rem;
  flex: 0 0 auto;
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--accent) 14%, var(--bg-surface));
  color: var(--accent);
}

:deep(.assistant-answer--separated) {
  margin-top: 0;
  padding-top: 0.75rem;
  border-top: 1px solid var(--hairline);
}

/* ══ 一轮助手回复的层级（工单 A-4 · 2026-12-03）═══════════════════════
   真机反馈：settled 轮读起来像四张等宽灰卡（本轮结束 / 本轮 / 变更 / 交付回执），
   真正的回答反而压在折叠里。下面只动**呈现层**——DOM 结构、data-testid、props、
   emits、RPC 与数据口径全部不变，因此：
     1. 答案正文是第一视觉块，它和下面的过程行之间不再画分隔线装成两张卡；
     2. 过程收成一行折叠控件（去掉 chat-surface-v2 给 `.assistant-activity` 加的卡面）；
     3. 本轮指标降为 mono 12px 的 muted 脚注一行；
     4. 「变更」有文件时是一枚 chip，空回合整块不出现（`unscoped / degraded / error`
        这些如实说明按 `data-state` 保留，不被层级压缩抹掉）；
     5. 交付回执收成一行，三态用色点表达，红框整块卡取消。
   特异性口径：chat-surface-v2.css 用 `.chat.chat-surface-v2 .x`（=3 个类级），
   这里一律 `.msg-ai .msg-ai-main …`（≥4）压过它。**不覆盖 border-radius**——
   圆角由主题契约持有（e2e/theme-message-cards.spec.ts）。 */

/* 1. 答案第一：`.assistant-answer--lead` 与 v2 的 `.assistant-answer--separated`
      挂在同一元素上，这里把分隔线收掉（v2 = 3 类，此处 = 4）。 */
.msg-ai .msg-ai-main :deep(.assistant-answer--lead) {
  margin-top: 0;
  padding-top: 0;
  border-top: 0;
}

/* 2. 过程 → 一行索引（「活动 · N 步 · Ns」，展开后仍是原来的时间线）。
      只压平**正常完成**的轮次：failed / interrupted 仍保留 v2 的卡面，异常终态
      该继续看起来像一个状态块，而不是被降级成正文旁的 quietly 小字。 */
.msg-ai .msg-ai-main :deep(.assistant-activity--settled:not(.assistant-activity--failed):not(.assistant-activity--interrupted)) {
  padding: 0;
  border: 0;
  background: none;
}

/* 展开的过程明细跟答案之间保留一次缩进，不再另起卡面。 */
.msg-ai .msg-ai-main :deep(.assistant-activity__body-inner) {
  padding-left: var(--sp-3, 12px);
}

/* 3. 本轮指标 → 答案下面的脚注一行。 */
.msg-ai .msg-ai-main :deep(.turn-summary-footnote) {
  gap: var(--sp-1, 4px) var(--sp-2, 8px);
  margin-top: 0;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  line-height: 1.6;
}

.msg-ai .msg-ai-main :deep(.turn-summary-footnote .turn-summary__title) {
  color: var(--text-dim);
  font-weight: 500;
}

.msg-ai .msg-ai-main :deep(.turn-summary-footnote .turn-summary__label) {
  color: var(--text-dim);
}

/* 脚注里的数值不再是「表格里的一列」，与标签同色，只保留等宽对齐。 */
.msg-ai .msg-ai-main :deep(.turn-summary-footnote .turn-summary__value) {
  color: var(--text-muted);
}

/* 用「·」把六项指标连成一行句子（装饰性伪元素，不进朗读文本结构）。 */
.msg-ai .msg-ai-main :deep(.turn-summary-footnote .turn-summary__title)::after,
.msg-ai .msg-ai-main :deep(.turn-summary-footnote .turn-summary__metric + .turn-summary__metric)::before {
  content: "·";
  margin: 0 var(--sp-1, 4px);
  color: var(--text-dim);
  opacity: 0.6;
}

/* 4. 「变更」→ 一枚 chip，与脚注同一行；空回合整块不出现。 */
.msg-ai .msg-ai-main :deep(.turn-summary-footnote .turn-summary__changes) {
  flex: 0 1 auto;
  width: auto;
  margin-top: 0;
}

.msg-ai .msg-ai-main :deep(.turn-summary-footnote .tcs) {
  border-top: 0;
}

/* 展开清单时回到整行，路径不至于被 chip 宽度挤掉。 */
.msg-ai .msg-ai-main :deep(.turn-summary-footnote .tcs:has(.tcs__list)) {
  flex: 1 1 100%;
  width: 100%;
}

.msg-ai .msg-ai-main :deep(.turn-summary-footnote .tcs__bar) {
  gap: var(--sp-1, 4px);
  padding-top: 0;
}

.msg-ai .msg-ai-main :deep(.turn-summary-footnote .tcs__toggle) {
  flex: 0 1 auto;
  gap: var(--sp-1, 4px);
  min-height: 1.75rem;
  padding: 0 var(--sp-2, 8px);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  color: var(--text-muted);
}

.msg-ai .msg-ai-main :deep(.turn-summary-footnote .tcs__toggle:hover) {
  background: var(--bg-hover);
  color: var(--text);
}

/* files === 0 且后端确实给了「本轮无改动」的状态时不渲染这一块；
   unscoped / degraded / error / loading 保留——那是诚实的信号，不是装饰。 */
.msg-ai .msg-ai-main :deep(.turn-summary-footnote--empty-changes .tcs[data-state='list']) {
  display: none;
}

/* 5. 交付回执 → 一行三态（绿点=已核验 / 灰字=不可用或未生成 / 红点=失败）。 */
.msg-ai .msg-ai-main :deep(.receipt) {
  margin-top: 0;
  border: 0;
  background: none;
  overflow: visible;
}

.msg-ai .msg-ai-main :deep(.receipt__head) {
  padding: 0;
  color: var(--text-muted);
}

.msg-ai .msg-ai-main :deep(.receipt__head:hover) {
  background: none;
  color: var(--text);
}

.msg-ai .msg-ai-main :deep(.receipt__title) {
  color: var(--text-muted);
  font-weight: 500;
}

/* 结论胶囊前加色点：`background: currentColor` 直接吃各 tone 的文字色，
   颜色与文字双编码，不再靠整块红框。 */
.msg-ai .msg-ai-main :deep(.receipt__verdict)::before {
  content: "";
  display: inline-block;
  width: 0.375rem;
  height: 0.375rem;
  margin-right: var(--sp-1, 4px);
  border-radius: var(--radius-full);
  background: currentColor;
  vertical-align: middle;
}

/* 折叠态只占一行：证据第二行随展开出现（数据与展开逻辑没改）。 */
.msg-ai .msg-ai-main :deep(.receipt__head[aria-expanded='false'] ~ .receipt__evidence) {
  display: none;
}

.msg-ai .msg-ai-main :deep(.receipt__evidence) {
  padding: 0;
}

.msg-ai .msg-ai-main :deep(.receipt__head[aria-expanded='false'] ~ .receipt__note) {
  margin: 0;
  padding: 0;
  color: var(--text-dim);
}

:deep(.plan-message-card) {
  width: 100%;
  max-width: none;
  margin: 0;
}

.msg-ai--stop-notice .msg-ai-main {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  flex: 0 1 auto;
  max-width: min(30rem, 100%);
  padding: 0.375rem 0.625rem;
  border: 1px solid color-mix(in srgb, var(--warn) 38%, var(--border));
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--warn) 10%, var(--bg-surface));
  color: var(--warn);
}

.msg-ai--stop-notice .msg-ai-main::before {
  content: "";
  width: 0.4375rem;
  height: 0.4375rem;
  flex: 0 0 auto;
  border-radius: var(--radius-full);
  background: var(--warn);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--warn) 12%, transparent);
}

.msg-ai--stop-notice :deep(.msg-ai-text) {
  margin: 0;
  font-size: var(--fs-xs);
  line-height: 1.35;
  color: inherit;
}

.msg-ai-footer {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  margin-top: 0.25rem;
}

.msg-provenance-chip {
  align-items: center;
  background: color-mix(in srgb, var(--accent) 8%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--accent) 26%, var(--border));
  border-radius: var(--radius-full);
  color: var(--text-muted);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
  padding: 1px var(--sp-2);
}

:deep(.msg-ai-ending--done) {
  margin-top: 0.625rem;
}

:deep(.msg-ai-ending--done .msg-artifacts) {
  margin: 0;
}

:deep(.msg-ai-ending--done .sources-row) {
  margin: 0.5rem 0 0;
}

:deep(.msg-ai-ending--done) + .msg-ai-footer {
  margin-top: 0.5rem;
}

.msg-ai-actions {
  display: flex;
  gap: 0.125rem;
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.msg-ai:hover .msg-ai-actions,
.msg-ai-actions:focus-within {
  opacity: 1;
}

/* Touch screens have no hover to reveal the cluster — keep it always visible
   and give the buttons real tap targets. */
@media (hover: none) {
  .msg-ai-actions {
    opacity: 1;
  }

  .msg-action {
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}

.msg-time {
  display: inline-flex;
  align-items: baseline;
  gap: 0.25rem;
  margin-left: 0.25rem;
  align-self: center;
  font-size: var(--fs-xs);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.msg-time__rel {
  color: color-mix(in srgb, var(--text-dim) 80%, transparent);
}

.msg-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 0.25rem;
  background: none;
  border: none;
  cursor: pointer;
  color: var(--text-dim);
  border-radius: var(--radius-sm);
  font-size: var(--fs-2xs);
}

.msg-action:hover {
  color: var(--text-muted);
  background: var(--bg-hover);
}

.msg-action:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

/* Fork creates something new — its hover signal is the accent, not text-muted. */
.msg-action--fork:hover {
  color: var(--accent);
}

.msg-action--fork:disabled {
  cursor: progress;
  opacity: 0.55;
}

.msg-action.msg-action--ok,
.msg-action.msg-action--ok:hover {
  color: var(--ok);
}

.msg-action.msg-action--err,
.msg-action.msg-action--err:hover {
  color: var(--danger);
}

.msg-action--vote:disabled {
  cursor: progress;
  opacity: 0.55;
}

/* A cast vote stays visible without hover — the row otherwise fades out and
   the user would lose the only cue that their rating registered. */
.msg-ai-actions:has(.msg-action--vote[aria-pressed='true']) {
  opacity: 1;
}

.msg-copy-live {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}

.msg-ai-meta {
  display: flex;
  align-items: center;
  color: color-mix(in srgb, var(--text-muted) 56%, transparent);
}

.msg-meta__more {
  position: relative;
  display: inline-flex;
  align-items: center;
}

.msg-meta__more-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.25rem;
  height: 1.25rem;
  padding: 0;
  background: none;
  border: none;
  border-radius: var(--radius-full);
  color: var(--text-dim);
  cursor: pointer;
  transition: color var(--transition), background var(--transition);
}

.msg-meta__more-btn:hover,
.msg-meta__more-btn[aria-expanded='true'] {
  color: var(--text-muted);
  background: var(--bg-hover);
}

.msg-meta__more-btn:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

.msg-meta-popover {
  position: absolute;
  bottom: calc(100% + 0.375rem);
  left: 0;
  z-index: 20;
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  min-width: 10rem;
  max-width: min(24rem, calc(100vw - 2rem));
  padding: 0.5rem 0.625rem;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-md);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.4;
  white-space: nowrap;
}

.msg-meta-popover__row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.75rem;
}

.msg-meta-popover__label {
  color: var(--text-dim);
}

.msg-meta-popover__value {
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  color: var(--text);
}

.msg-meta-popover__divider {
  height: 1px;
  margin: 0.125rem 0;
  background: var(--hairline);
}

.msg-meta-popover__models {
  display: flex;
  flex-direction: column;
  gap: 0.125rem;
  min-width: 0;
}

.msg-meta-popover__model {
  display: grid;
  grid-template-columns: minmax(4.75rem, 0.8fr) minmax(7rem, 1fr) auto;
  align-items: baseline;
  gap: 0.5rem;
  min-width: 0;
}

.msg-meta-popover__model-role {
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
}

.msg-meta-popover__model-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text);
}

.msg-meta-popover__model-cost {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
}

@media (max-width: 767.98px) {
  .msg-ai-footer {
    min-width: 0;
  }

  .msg-ai-meta {
    flex: 0 0 auto;
  }

  .msg-meta__more {
    flex-shrink: 0;
  }
}

@media (max-width: 640px) {
  .msg-ai--share-mode {
    width: min(calc(100% - 12px), 1012px);
    max-width: calc(100% - 12px);
    padding: 0.5rem 0.75rem 0.5rem 2.25rem;
  }

  .chat-share-picker {
    left: 0.35rem;
  }
}
</style>
