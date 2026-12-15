<template>
  <!-- 长会话虚拟滚动：窗口外的行不挂载；窗口上下各一段纯高度 spacer
       （.chat-virtual-pad）撑起滚动几何，行高由 useDynamicWindow 实测校准。
       短会话（≤ VIRTUAL_MIN_ROWS 行）保持全量渲染：小列表不值得付测量与
       窗口重算的成本，DOM 形状也与既有契约测试保持一致。 -->
  <div
    v-if="virtualEnabled"
    class="chat-virtual-pad"
    :style="{ height: `${topPad}px` }"
    aria-hidden="true"
  />
  <template v-for="{ item: message, index, key: rowKey, group, memberKeys } in renderedRows" :key="rowKey">
    <!-- 单一阅读列：历史水合与实时气泡共用同一行容器。行内容器（.msg-ai /
         .msg-user / .chat-compaction-event）在自己的 scoped 规则里就是左对齐的
         「上限宽度 + 左起点」，本组件不再叠加任何 `>` 覆盖（覆盖只在某一种 DOM
         形状下命中，失配时回落到居中）。 -->
    <div
      class="chat-turn-row"
      :class="{
        'chat-turn-row--group-start': message.showHeader,
        'chat-turn-row--group-cont': !message.showHeader
          && (message.displayRole === 'user' || message.displayRole === 'assistant'),
        'chat-turn-row--message-target': isMessageTarget(rowKey, memberKeys),
      }"
      :data-chat-turn-row="rowKey"
      :ref="bindRowRef(rowKey)"
    >
      <slot
        v-if="message.isRouterStrip"
        name="router-strip"
        :message="message"
        :index="index"
      />
      <UserMessage
        v-else-if="message.displayRole === 'user'"
        :id="`chat-turn-${index}`"
        :data-chat-turn-key="chatMessageKey(message, index)"
        tabindex="-1"
        :message="message"
        :share-mode="shareMode"
        :share-selected="selectedMessageIds.has(chatMessageKey(message, index))"
        :share-message-id="chatMessageKey(message, index)"
        :strip-time-prefix="stripTimePrefix"
        :copy-message="copyMessage"
        :download-attachment="downloadAttachment"
        :show-turn-outcome="isTurnTip(index)"
        :is-streaming="isStreaming"
        @edit="$emit('editMessage', $event)"
        @toggle-share="$emit('toggleShareMessage', $event)"
        @quote="$emit('quoteMessage', $event)"
        @show-full-message="$emit('showFullMessage', $event)"
      />
      <CompactionEvent
        v-else-if="message.displayRole === 'maintenance' && message.maintenance?.kind === 'context_compaction'"
        :message="message"
      />
      <AssistantMessage
        v-else-if="message.displayRole === 'assistant'"
        :message="message"
        :index="index"
        :share-mode="shareMode"
        :share-selected="selectedMessageIds.has(chatMessageKey(message, index))"
        :share-message-id="chatMessageKey(message, index)"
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
        :is-tip="isForkableAssistant(index)"
        :fork-busy="forkBusy"
        :plan-action-pending="planActionPending"
        :plan-actions-disabled="planActionsDisabled"
        :show-turn-outcome="isTurnTip(index)"
        :show-turn-summary="index === lastAssistantIndex"
        :turn-started-at="turnStartTs(index)"
        :task-panel-available="taskPanelAvailable"
        @fork="$emit('forkConversation', forkThroughTurnId(index))"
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
        @open-task-panel="$emit('openTaskPanel')"
      />
      <SystemMessage
        v-else
        :message="message"
        :can-replan="canReplan"
        :subagent-group="group"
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
    v-if="virtualEnabled"
    class="chat-virtual-pad"
    :style="{ height: `${bottomPad}px` }"
    aria-hidden="true"
  />
</template>

<script setup lang="ts">
import { computed, type ComponentPublicInstance } from 'vue'
import AssistantMessage from '@/components/chat/AssistantMessage.vue'
import CompactionEvent from '@/components/chat/CompactionEvent.vue'
import SystemMessage from '@/components/chat/SystemMessage.vue'
import UserMessage from '@/components/chat/UserMessage.vue'
import { useDynamicWindow } from '@/composables/useDynamicWindow'
import type {
  ChatRenderedMessage,
  ChatToolCall,
  ChatToolCallGroup,
  ChatToolCallRenderItem,
  ToolResultContext,
} from '@/types/chat'
import type { ArtifactPayload } from '@/types/rpc'
import type { PlanCardAction, PlanCardActionTarget } from '@/types/plans'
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
  /** 虚拟滚动容器（.chat-thread 本体）：传入且消息超过阈值时启用窗口化渲染。 */
  scrollContainer?: HTMLElement | null
  /** 虚拟窗口上下各多渲染几行（默认 6）。 */
  virtualOverscan?: number
  /** 未实测行的预估行高（px，默认 72）。 */
  virtualEstimateHeight?: number
  /** 消息跳转目标（revealMessageTarget）：命中的行容器加 --message-target 修饰类。 */
  highlightedMessageId?: string
  /** 宿主是否接了统一任务面板（产物摘要条据此决定是否折叠 + 给入口）。 */
  taskPanelAvailable?: boolean
}>()

// ── 虚拟滚动（useDynamicWindow）────────────────────────────────────────────
// ChatView 传入 .chat-thread 作为滚动容器；行高先按预估、渲染后由 ResizeObserver
// 实测校准，窗口随之收紧。历史向前补页（prepend）时由组合式函数做像素补偿，
// 视口不被顶走。短会话不启用（见 VIRTUAL_MIN_ROWS 注释）。
const VIRTUAL_MIN_ROWS = 50

interface RenderedRow {
  item: ChatRenderedMessage
  /** 在 props.messages 里的下标（模板里的 index 语义不变）。 */
  index: number
  key: string
  /** 连续子智能体回报合成一组：首行渲染组卡，成员不再单独成行。 */
  group?: ChatRenderedMessage[]
  /** 组内成员的消息下标（跳转定位用）。 */
  memberIndices?: number[]
  /** 组内成员的行键（跳转高亮命中任一成员都点亮本行）。 */
  memberKeys?: string[]
}

/**
 * 渲染行模型：模板与虚拟窗口共用同一份。
 *
 * 连续多条子智能体回报（设计稿 §4.5）在**行模型里合并成一行** —— 组卡渲染在
 * 锚点行，成员消息不再各占一行。为什么不在模板里「把非首行藏起来」：虚拟窗口按
 * 行实测高度，藏起来的行高度为 0 永远不会被记录（useDynamicWindow 忽略 0），
 * 窗口几何会按预估行高高估，滚动时出现空白跳变。合并成一行后行高是真实值。
 */
const rows = computed<RenderedRow[]>(() => {
  const out: RenderedRow[] = []
  let run: number[] = []
  const flush = () => {
    if (!run.length) return
    const first = run[0]
    const anchor = props.messages[first]
    if (run.length > 1) {
      out.push({
        item: anchor,
        index: first,
        key: chatMessageKey(anchor, first),
        group: run.map(i => props.messages[i]),
        memberIndices: [...run],
        memberKeys: run.map(i => chatMessageKey(props.messages[i], i)),
      })
    } else {
      out.push({ item: anchor, index: first, key: chatMessageKey(anchor, first) })
    }
    run = []
  }
  props.messages.forEach((message, index) => {
    if (message?.displayRole === 'subagent') {
      run.push(index)
      return
    }
    flush()
    out.push({ item: message, index, key: chatMessageKey(message, index) })
  })
  flush()
  return out
})

const dynamicWindow = useDynamicWindow({
  items: rows,
  scrollContainer: computed(() => props.scrollContainer ?? null),
  getKey: (row: RenderedRow) => row.key,
  estimateHeight: computed(() => props.virtualEstimateHeight ?? 72),
  overscan: computed(() => props.virtualOverscan ?? 6),
})

const virtualEnabled = computed(
  () => !!props.scrollContainer && rows.value.length > VIRTUAL_MIN_ROWS,
)

/** 窗口内行（虚拟模式）或全部行（普通模式）：模板只认这一份行数据。 */
const renderedRows = computed<RenderedRow[]>(() => {
  if (!virtualEnabled.value) return rows.value
  return dynamicWindow.visible.value.map(row => row.item)
})

/** 消息下标 → 行下标：组内成员映射到锚点行（它的内容在组卡里）。 */
const rowIndexByMessageIndex = computed(() => {
  const map = new Map<number, number>()
  rows.value.forEach((row, rowIndex) => {
    map.set(row.index, rowIndex)
    row.memberIndices?.forEach(memberIndex => {
      if (!map.has(memberIndex)) map.set(memberIndex, rowIndex)
    })
  })
  return map
})

const topPad = computed(() => dynamicWindow.topPad.value)
const bottomPad = computed(() => dynamicWindow.bottomPad.value)

// 模板 :ref 需要每键稳定的函数身份：若每渲染都换新闭包，Vue 会对每行先调
// 旧 ref(null) 再调新 ref(el)，把组合式函数里的测量订阅抖成 unobserve→observe。
const rowRefHandlers = new Map<string, (el: Element | ComponentPublicInstance | null) => void>()
function bindRowRef(key: string): (el: Element | ComponentPublicInstance | null) => void {
  let handler = rowRefHandlers.get(key)
  if (!handler) {
    handler = el => dynamicWindow.setRowRef(key, el instanceof Element ? el : null)
    rowRefHandlers.set(key, handler)
  }
  return handler
}

/** 跳转高亮：命中锚点行或组内任一成员都点亮这一行。 */
function isMessageTarget(rowKey: string, memberKeys?: string[]): boolean {
  const target = props.highlightedMessageId
  if (!target) return false
  return rowKey === target || (memberKeys?.includes(target) ?? false)
}

defineExpose({
  /** 滚动容器对准第 index 条消息（消息下标，不是行下标；组内成员定位到组卡）。 */
  scrollToIndex: (index: number) => {
    const rowIndex = rowIndexByMessageIndex.value.get(index)
    dynamicWindow.scrollToIndex(rowIndex ?? index)
  },
})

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
  /** 产物摘要条的「全部 N 项 · 在任务面板查看」：由宿主打开统一任务面板。 */
  openTaskPanel: []
}>()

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

/* 连续同角色分组：组内后续消息收紧上间距，让「头像/标签只在首条出现」的分组
   读成一段连续发言，而不是一串互不相干的独立气泡。间距只作用于本行容器，
   不改变子组件自己的阅读列/对齐规则。 */
.chat-turn-row--group-cont {
  --chat-row-pad-top: 0.125rem;
}

.chat-turn-row--group-start {
  --chat-row-pad-top: 0.625rem;
}

/* ── 虚拟滚动 spacer ────────────────────────────────────────────────────────
   参与阅读列的块流但绝不参与 flex 分配（flex: 0 0 auto + 行内高度）：任何
   布局算法都不能把它压缩或伸展，滚动几何只交给 useDynamicWindow。
   守卫：src/styles/chat-surface-v2.virtual.contract.test.ts */
.chat-virtual-pad {
  flex: 0 0 auto;
}

/* 消息跳转目标行：revealMessageTarget 命中后的短时视觉锚（1.6s）——左侧一道
   accent 内嵌条，与 chat-surface-v2 的选中/引用语汇同族，不引入新色。 */
.chat-turn-row--message-target {
  box-shadow: inset 2px 0 0 0 color-mix(in srgb, var(--accent) 52%, transparent);
}
</style>
