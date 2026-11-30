<template>
  <!-- 虚拟窗口：传入 scrollContainer 后只挂载可视区 ± overscan 行，上下用占位块撑出总高度；
       不传（分享态/导出/测试）则整列渲染。 -->
  <div
    v-if="virtual"
    class="chat-virtual-pad"
    :style="{ height: `${topPad}px` }"
    aria-hidden="true"
  />
  <template v-for="row in renderedRows" :key="row.key">
    <!-- 单一阅读列：历史水合与实时气泡共用同一行容器。行内容器（.msg-ai /
         .msg-user / .chat-compaction-event）在自己的 scoped 规则里就是左对齐的
         「上限宽度 + 左起点」，本组件不再叠加任何 `>` 覆盖（覆盖只在某一种 DOM
         形状下命中，失配时回落到居中）。 -->
    <div
      :ref="el => setRowRef(row.key, el)"
      class="chat-turn-row"
      :class="{
        'chat-turn-row--message-target': row.key === highlightedMessageId,
        'chat-turn-row--group-start': row.item.showHeader,
        'chat-turn-row--group-cont': !row.item.showHeader
          && (row.item.displayRole === 'user' || row.item.displayRole === 'assistant'),
      }"
      :data-chat-turn-row="row.key"
    >
      <div
        v-if="row.item.daySeparator"
        class="chat-day-separator"
        role="separator"
        :aria-label="row.item.dayLabel"
        :data-chat-day="row.item.dayLabel"
      >
        <span class="chat-day-separator__label">{{ row.item.dayLabel }}</span>
      </div>
      <slot
        v-if="row.item.isRouterStrip"
        name="router-strip"
        :message="row.item"
        :index="row.index"
      />
      <UserMessage
        v-else-if="row.item.displayRole === 'user'"
        :id="`chat-turn-${row.index}`"
        :data-chat-turn-key="row.key"
        tabindex="-1"
        :message="row.item"
        :share-mode="shareMode"
        :share-selected="selectedMessageIds.has(row.key)"
        :share-message-id="row.key"
        :strip-time-prefix="stripTimePrefix"
        :copy-message="copyMessage"
        :download-attachment="downloadAttachment"
        :show-turn-outcome="isTurnTip(row.index)"
        :is-streaming="isStreaming"
        @edit="$emit('editMessage', $event)"
        @toggle-share="$emit('toggleShareMessage', $event)"
        @quote="$emit('quoteMessage', $event)"
        @show-full-message="$emit('showFullMessage', $event)"
      />
      <CompactionEvent
        v-else-if="row.item.displayRole === 'maintenance' && row.item.maintenance?.kind === 'context_compaction'"
        :message="row.item"
      />
      <AssistantMessage
        v-else-if="row.item.displayRole === 'assistant'"
        :message="row.item"
        :index="row.index"
        :share-mode="shareMode"
        :share-selected="selectedMessageIds.has(row.key)"
        :share-message-id="row.key"
        :render-markdown="renderMarkdown"
        :fmt-tok="fmtTok"
        :tool-call-groups="toolCallGroups"
        :is-tool-group-open="isToolGroupOpen"
        :is-tool-item-open="isToolItemOpen"
        :tool-group-status-text="toolGroupStatusText"
        :tool-status-text="toolStatusText"
        :tool-secondary-text="toolSecondaryText"
        :session-key="sessionKey"
        :auth-token="authToken"
        :workbench-enabled="workbenchEnabled"
        :artifact-navigation-items="artifactNavigationItems"
        :copy-message="copyMessage"
        :is-tip="isForkableAssistant(row.index)"
        :fork-busy="forkBusy"
        :plan-action-pending="planActionPending"
        :plan-actions-disabled="planActionsDisabled"
        :show-turn-outcome="isTurnTip(row.index)"
        :show-turn-summary="row.index === lastAssistantIndex"
        :turn-started-at="turnStartTs(row.index)"
        @fork="$emit('forkConversation', forkThroughTurnId(row.index))"
        @regenerate="$emit('regenerateMessage', $event)"
        @toggle-share="$emit('toggleShareMessage', $event)"
        @download-artifact="$emit('downloadArtifact', $event)"
        @open-artifact="$emit('openArtifact', $event)"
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
        @quote="$emit('quoteMessage', $event)"
        @show-full-message="$emit('showFullMessage', $event)"
        @turn-change-stats="$emit('turnChangeStats', $event)"
        @turn-changes-reverted="$emit('turnChangesReverted', $event)"
      />
      <SystemMessage
        v-else
        :message="row.item"
        :can-replan="canReplan"
        @resume="$emit('resumeSandbox')"
        @open-settings="$emit('openAuthSettings')"
        @retry="$emit('retryAuthFailure')"
        @resend-message="$emit('resendMessage')"
        @replan="$emit('replanFailedTurn')"
        @view-logs="$emit('viewTurnLogs')"
        @focus-subagent="$emit('focusSubagent', $event)"
      />
    </div>
  </template>
  <div
    v-if="virtual"
    class="chat-virtual-pad"
    :style="{ height: `${bottomPad}px` }"
    aria-hidden="true"
  />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import AssistantMessage from '@/components/chat/AssistantMessage.vue'
import CompactionEvent from '@/components/chat/CompactionEvent.vue'
import SystemMessage from '@/components/chat/SystemMessage.vue'
import UserMessage from '@/components/chat/UserMessage.vue'
import type {
  ChatRenderedMessage,
  ChatToolCall,
  ChatToolCallGroup,
  ChatToolCallRenderItem,
  ToolResultContext,
} from '@/types/chat'
import type { ArtifactPayload } from '@/types/rpc'
import type { PlanCardAction, PlanCardActionTarget } from '@/types/plans'
import { useDynamicWindow } from '@/composables/useDynamicWindow'
import { chatMessageKey } from '@/utils/chat/messageIdentity'

const props = defineProps<{
  messages: ChatRenderedMessage[]
  /** 本轮小结只挂在最后一条 assistant 上，历史轮次保持简短。 */
  lastAssistantIndex?: number
  shareMode: boolean
  selectedMessageIds: Set<string>
  stripTimePrefix: (text: string) => string
  renderMarkdown: (text: string) => string
  fmtTok: (value: number) => string
  toolCallGroups: (calls: ChatToolCall[], baseKey: string) => ChatToolCallGroup[]
  isToolGroupOpen: (groupId: string) => boolean
  isToolItemOpen: (renderKey: string) => boolean
  toolGroupStatusText: (group: ChatToolCallGroup) => string
  toolStatusText: (call: ChatToolCallRenderItem) => string
  toolSecondaryText: (call: ChatToolCallRenderItem) => string
  copyMessage: (message: ChatRenderedMessage) => Promise<boolean>
  downloadAttachment: (attachment: import('@/types/chat').DisplayAttachment) => Promise<boolean>
  artifactNavigationItems?: ArtifactPayload[]
  sessionKey?: string
  authToken?: string
  workbenchEnabled?: boolean
  forkBusy?: boolean
  planActionPending?: PlanCardAction | null
  planActionsDisabled?: boolean
  /** B2：会话里存在可修订方案卡时，失败轮次的卡片提供「改计划」出口。 */
  canReplan?: boolean
  isStreaming?: boolean
  /** 会话滚动容器；传入后启用虚拟窗口（ChatView 传 threadRef）。 */
  scrollContainer?: HTMLElement | null
  /** 跳转目标：对应行加 chat-turn-row--message-target 高亮。 */
  highlightedMessageId?: string
  virtualOverscan?: number
  virtualEstimateHeight?: number
}>()

defineEmits<{
  editMessage: [message: ChatRenderedMessage]
  regenerateMessage: [message: ChatRenderedMessage]
  toggleShareMessage: [messageId: string]
  downloadArtifact: [artifact: ArtifactPayload]
  openArtifact: [artifact: ArtifactPayload]
  toggleToolGroup: [groupId: string]
  toggleToolItem: [renderKey: string]
  showToolResult: [content: string, title: string, context?: ToolResultContext]
  showFullMessage: [message: ChatRenderedMessage]
  quoteMessage: [message: ChatRenderedMessage]
  forkConversation: [throughTurnId?: string]
  resolveInterrupt: [id: string, decision: 'allow-once' | 'allow-always' | 'deny']
  extendInterrupt: [id: string]
  clarifySubmit: [fields: Record<string, string>, request?: NonNullable<Extract<import('@/types/parts').ChatPart, { type: 'interrupt' }>['clarify']>]
  clarifyDismiss: []
  resumeSandbox: []
  openAuthSettings: []
  retryAuthFailure: []
  /** T3：重发消息 —— 只把原文回填输入框，由用户确认后再发。 */
  resendMessage: []
  /** B2：失败轮次的次级出口 —— 改计划 / 看日志。 */
  replanFailedTurn: []
  viewTurnLogs: []
  focusSubagent: [payload: { key: string }]
  planImplementCurrent: [target: PlanCardActionTarget]
  planImplementNew: [target: PlanCardActionTarget]
  planReplan: [target: PlanCardActionTarget]
  /** D-05/T08：复用上次计划。 */
  planReuseLast: [target: PlanCardActionTarget]
  /** 本回合变更清单的统计（驱动「下一步建议」的可回退信号）。 */
  turnChangeStats: [payload: { files: number, canRevert: boolean }]
  turnChangesReverted: [count: number]
}>()

const virtual = computed(() => props.scrollContainer != null)
const highlightedMessageId = computed(() => props.highlightedMessageId ?? '')
const messageWindow = useDynamicWindow<ChatRenderedMessage, string>({
  items: computed(() => props.messages),
  scrollContainer: computed(() => props.scrollContainer ?? null),
  getKey: (message, index) => chatMessageKey(message, index),
  estimateHeight: computed(() => props.virtualEstimateHeight ?? 120),
  overscan: computed(() => props.virtualOverscan ?? 6),
})

/** 要渲染的行：虚拟窗口内的行，或（未启用虚拟时）全部行。index 始终是会话里的真实下标。 */
const renderedRows = computed(() => virtual.value
  ? messageWindow.visible.value
  : props.messages.map((item, index) => ({ item, index, key: chatMessageKey(item, index), height: 0 })))
const topPad = messageWindow.topPad
const bottomPad = messageWindow.bottomPad

function setRowRef(key: string, element: unknown): void {
  messageWindow.setRowRef(key, element instanceof Element ? element : null)
}

defineExpose({
  scrollToIndex: messageWindow.scrollToIndex,
  isPinnedToBottom: messageWindow.isPinnedToBottom,
})

// Legacy transcripts can only use the whole-conversation fallback at the
// current tip. Historical branches require a durable terminal turn identity so
// the server, rather than a DOM/message index, owns the inclusive boundary.
const lastAssistantIndex = computed(() => {
  for (let i = props.messages.length - 1; i >= 0; i--) {
    if (props.messages[i].displayRole === 'assistant' && !props.messages[i].stopNotice) return i
  }
  return -1
})

function forkThroughTurnId(index: number): string | undefined {
  const turnId = props.messages[index]?.turnOutcome?.turnId?.trim()
  return turnId || undefined
}

function isForkableAssistant(index: number): boolean {
  const message = props.messages[index]
  if (
    props.isStreaming
    || message?.displayRole !== 'assistant'
    || message.stopNotice
  ) return false
  if (forkThroughTurnId(index)) return isTurnTip(index)
  if (index !== lastAssistantIndex.value) return false
  return !props.messages.slice(index + 1).some(next => (
    next.displayRole === 'user' || next.displayRole === 'assistant'
  ))
}

function isTurnTip(index: number): boolean {
  const message = props.messages[index]
  if (!message?.turnOutcome || !message.turnKey) return false
  for (let nextIndex = index + 1; nextIndex < props.messages.length; nextIndex++) {
    const next = props.messages[nextIndex]
    if (next.turnKey === message.turnKey) {
      if (next.displayRole === 'user' || next.displayRole === 'assistant') return false
      continue
    }
    if (next.displayRole === 'user') break
  }
  return true
}

/**
 * 本回合的起始时间：向前找最近一条用户消息的时间戳。
 * 交付回执用它作为证据窗口左界——没有它就退回整会话聚合（后端会标 degraded）。
 */
function turnStartTs(index: number): string | number | null {
  for (let i = index; i >= 0; i--) {
    const candidate = props.messages[i]
    if (candidate?.displayRole === 'user') return candidate.ts ?? null
  }
  return null
}
</script>

<style>
/* ── 会话阅读列：这里**不再**定义版式 ─────────────────────────────────────
   以前这一层用 `.chat .chat-thread > .msg-ai` / `.chat .chat-turn-row > .msg-ai`
   去覆盖居中，靠子组合器命中具体 DOM 形状：ChatView 的 scoped 样式跨不过组件边界
   （历史行的 `.msg-ai` 带的是本组件/子组件的 scopeId），而包裹层一旦变化（水合、
   回合行、分享态）覆盖就整条失配，回落到居中 —— 这正是「有时像修过、有时又居中」
   的机制。现在根规则本身即左对齐，两种 DOM 形状都由各自的 scoped 规则确定性命中：
   · 实时流式 / thinking 气泡 → styles/chat-view.css 的 `.msg-ai`
   · 历史行 `.msg-ai` / `.msg-user` / `.chat-compaction-event`
     → AssistantMessage.vue / UserMessage.vue / CompactionEvent.vue
   口径：max-width = --chat-col-start，左起点 = --chat-gutter，text-align: start。
   守卫：src/styles/chat-reading-column.contract.test.ts */
.chat-turn-row {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
}

/* 虚拟窗口占位块：只是撑高度，不能被行容器压缩（守卫：chat-surface-v2.virtual.contract.test.ts）。 */
.chat-virtual-pad {
  flex: 0 0 auto;
}

/* 跳转目标行的短暂高亮（ChatView 把 highlightedMessageId 传进来）。 */
.chat-turn-row--message-target {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

/* 连续同角色分组：组内后续消息收紧上间距，让「头像/标签只在首条出现」的分组
   读成一段连续发言，而不是一串互不相干的独立气泡。间距只作用于本行容器，
   不改变子组件自己的阅读列/对齐规则。 */
.chat-turn-row--group-cont {
  --chat-row-pad-top: 0.125rem;
}

.chat-turn-row--group-start {
  --chat-row-pad-top: 0.625rem;
}
.chat-day-separator {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 12px 0 4px;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1;
}

.chat-day-separator::before,
.chat-day-separator::after {
  content: '';
  flex: 1;
  height: 1px;
  background: var(--border);
}

.chat-day-separator__label {
  flex: none;
  white-space: nowrap;
}
</style>
