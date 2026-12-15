/**
 * 六构件（§一 的一轮固定语法）的呈现模型。
 *
 * 每个构件只接收一个 `model` 对象：数据由 `AssistantMessage`（已收口轮）或
 * `ChatView`（实时轮）现有的 computed 组装，构件本身不做回合级判断
 * （活动投影 / 标签 / 计时 / 回执戳记都只有一份实现）。
 * 字段类型直接取自被渲染组件的 props —— 少写一个 prop 或类型不对，`vue-tsc` 立刻红。
 *
 * 一轮回复有两种形态，模型用 `kind` 区分：
 *   · `kind?: 'settled'`（缺省）= 已收口的历史轮，DOM 契约由 AssistantMessage 的七条契约测试钉住；
 *   · `kind: 'live'`            = 正在流式的实时轮，DOM 契约由 ChatView 的实时气泡钉住。
 * 两者共用同一套构件与同一批被吸收部件，区别只在「实时轮还没有收口块 / 小结 / 回执」。
 */
import type { ChatRenderedMessage } from '@/types/chat'
import type { provenanceBadge } from '@/utils/chat/provenance'

import type TextPart from './answer/TextPart.vue'
import type ActivityDisclosure from './spine/ActivityDisclosure.vue'
import type AssistantActivityTimeline from './spine/AssistantActivityTimeline.vue'
import type ToolCallTimeline from './spine/ToolCallTimeline.vue'
import type ReasoningPart from './spine/ReasoningPart.vue'
import type StatusHistoryPart from './spine/StatusHistoryPart.vue'
import type PlanCard from './spine/PlanCard.vue'
import type ComputerUseActivityCard from './spine/ComputerUseActivityCard.vue'
import type InterruptPart from './interrupt/InterruptPart.vue'
import type ApprovalCard from './interrupt/ApprovalCard.vue'
import type ClarifyCard from './interrupt/ClarifyCard.vue'
import type ChatArtifactList from './tray/ChatArtifactList.vue'
import type SourcesRow from './tray/SourcesRow.vue'
import type FileChangeDiffViewer from './tray/FileChangeDiffViewer.vue'
import type DeliveryReceiptCard from './receipt/DeliveryReceiptCard.vue'
import type HeartbeatWaitIndicator from '@/components/chat/HeartbeatWaitIndicator.vue'
import type TurnSummaryCard from '@/features/turn-summary/TurnSummaryCard.vue'

type PropsOf<T> = T extends new (...args: never[]) => { $props: infer P } ? P : never

export type TextPartProps = PropsOf<typeof TextPart>
export type ActivityDisclosureProps = PropsOf<typeof ActivityDisclosure>
export type AssistantActivityTimelineProps = PropsOf<typeof AssistantActivityTimeline>
export type ToolCallTimelineProps = PropsOf<typeof ToolCallTimeline>
export type ReasoningPartProps = PropsOf<typeof ReasoningPart>
export type StatusHistoryPartProps = PropsOf<typeof StatusHistoryPart>
export type PlanCardProps = PropsOf<typeof PlanCard>
export type ComputerUseActivityCardProps = PropsOf<typeof ComputerUseActivityCard>
export type InterruptPartProps = PropsOf<typeof InterruptPart>
export type ApprovalCardProps = PropsOf<typeof ApprovalCard>
export type ClarifyCardProps = PropsOf<typeof ClarifyCard>
export type ChatArtifactListProps = PropsOf<typeof ChatArtifactList>
export type SourcesRowProps = PropsOf<typeof SourcesRow>
export type FileChangeDiffViewerProps = PropsOf<typeof FileChangeDiffViewer>
export type DeliveryReceiptCardProps = PropsOf<typeof DeliveryReceiptCard>
export type HeartbeatWaitIndicatorProps = PropsOf<typeof HeartbeatWaitIndicator>
export type TurnSummaryCardProps = PropsOf<typeof TurnSummaryCard>

/** 块 2 · 角色行 / 顶行（已收口轮）。 */
export interface TurnHeadSettledModel {
  kind?: 'settled'
  showHeader: ChatRenderedMessage['showHeader']
  stopNotice: ChatRenderedMessage['stopNotice']
  effortNotice: ChatRenderedMessage['effortNotice']
  timeIso: string
  timeAbs: string
  timeRel: string
  timeFull: string
  compactMeta: string
  provenance: ReturnType<typeof provenanceBadge>
  provenanceLabel: string
  provenanceTitle: string
  /** `showTurnOutcome && turnOutcome && !hasActivity && !hasPlan` 的整体判定。 */
  showOutcome: boolean
  outcome: ChatRenderedMessage['turnOutcome']
}

/**
 * 块 2 · 实时角色行：本轮**唯一**的 live 量子标 + 角色名。
 * 没有头像 / 时间 / 元信息 —— 实时轮还在跑，这些都还不成立。
 */
export interface TurnHeadLiveModel {
  kind: 'live'
  /** 等待裁决 / 无心跳时停住（而不是换一个图标）。 */
  paused: boolean
  /** 量子标的无障碍标签（与活动脊的相位文案同源）。 */
  label: string
}

export type TurnHeadModel = TurnHeadSettledModel | TurnHeadLiveModel

/** 块 4 · 正文（计划导语 + 答案正文，已收口轮）。 */
export interface TurnAnswerSettledModel {
  kind?: 'settled'
  showPlanIntro: boolean
  showAnswer: boolean
  answerPart: TextPartProps['part'] | null
  sources: TextPartProps['sources']
  live: boolean
  hasActivity: boolean
}

/**
 * 块 4 · 实时正文：只有「答案正文 + 流式光标」，没有计划导语
 * （实时轮的计划卡在活动脊 / 气泡外单独渲染）。
 */
export interface TurnAnswerLiveModel {
  kind: 'live'
  answerPart: TextPartProps['part'] | null
  /** 流式光标：正文存在且活动未 stale 时显示。 */
  showCaret: boolean
}

export type TurnAnswerModel = TurnAnswerSettledModel | TurnAnswerLiveModel

/** 块 5 · 活动脊（含计划卡与电脑操控监管，已收口轮）。 */
export interface TurnSpineSettledModel {
  kind?: 'settled'
  canSeparate: boolean
  hasActivity: boolean
  disclosure: ActivityDisclosureProps
  reasoning: {
    part: ReasoningPartProps['part'] | null
    live: boolean
    embedded: boolean
    hideSummary: boolean
    nested: boolean
  }
  timelineVisible: boolean
  timeline: AssistantActivityTimelineProps
  legacy: ToolCallTimelineProps
  statusHistory: StatusHistoryPartProps['entries']
  plans: Array<{ key: string, plan: PlanCardProps['plan'] }>
  planActionsDisabled: PlanCardProps['disabled']
  planActionPending: PlanCardProps['pendingAction']
  computerUse: {
    events: ComputerUseActivityCardProps['events']
    sessionKey: string
    authToken: ComputerUseActivityCardProps['authToken']
  }
}

/**
 * 实时等待指示：在声明 prop 之外多一个透传到根元素的 `title`
 * （等待串行提示），所以不能直接用 `HeartbeatWaitIndicatorProps`。
 */
export type TurnSpineLiveHeartbeat = HeartbeatWaitIndicatorProps & { title?: string }

/**
 * 块 5 · 实时活动脊。
 *
 * 实时轮的两块不在同一处：气泡内的活动折叠（`activity`）与挂在气泡外的实时计划卡
 * （`plans`）。所以两者都可缺省 —— 只给 `plans` 时只渲染计划卡（ChatView 的实时计划卡
 * 位置），只给 `activity` 时只渲染气泡内活动脊。
 */
export interface TurnSpineLiveModel {
  kind: 'live'
  activity?: {
    disclosure: ActivityDisclosureProps
    heartbeat: TurnSpineLiveHeartbeat
    reasoning: {
      part: ReasoningPartProps['part'] | null
      live: boolean
      /** 实时轮的 live 量子标归顶行（一个视图最多一个 live 实例）。 */
      markActive: boolean
    }
    timelineVisible: boolean
    timeline: AssistantActivityTimelineProps
  }
  plans?: Array<{ key: string, plan: PlanCardProps['plan'], editing?: boolean }>
  planActionsDisabled?: PlanCardProps['disabled']
  planActionPending?: PlanCardProps['pendingAction']
}

export type TurnSpineModel = TurnSpineSettledModel | TurnSpineLiveModel

/** 块 6 · 产物摘要条（含本轮小结脚注、改动组、来源与收口容器，已收口轮）。 */
export interface TurnTraySettledModel {
  kind?: 'settled'
  showSummary: boolean
  summary: TurnSummaryCardProps
  turnChangeFiles: number
  showDoneBlock: boolean
  truncated: ChatRenderedMessage['truncated']
  artifacts: ChatArtifactListProps['artifacts']
  navigationArtifacts: ChatArtifactListProps['navigationArtifacts']
  sessionKey: ChatArtifactListProps['sessionKey']
  authToken: ChatArtifactListProps['authToken']
  preferWorkbench: ChatArtifactListProps['preferWorkbench']
  taskPanelAvailable: ChatArtifactListProps['taskPanelAvailable']
  toolCalls: SourcesRowProps['calls']
  sources: SourcesRowProps['sources']
  showFileChanges: boolean
  diffSessionKey: FileChangeDiffViewerProps['sessionKey']
}

/** 块 6 · 实时托盘：只有产物卡，没有收口容器 / 小结 / 来源 / 改动组。 */
export interface TurnTrayLiveModel {
  kind: 'live'
  artifacts: ChatArtifactListProps['artifacts']
  navigationArtifacts: ChatArtifactListProps['navigationArtifacts']
  sessionKey: ChatArtifactListProps['sessionKey']
  authToken: ChatArtifactListProps['authToken']
  preferWorkbench: ChatArtifactListProps['preferWorkbench']
  taskPanelAvailable: ChatArtifactListProps['taskPanelAvailable']
}

export type TurnTrayModel = TurnTraySettledModel | TurnTrayLiveModel

/** 块 7 · 回执（只有已收口轮才有）。 */
export interface TurnReceiptModel {
  showReceipt: boolean
  sessionKey: DeliveryReceiptCardProps['sessionKey']
  since: DeliveryReceiptCardProps['since']
  until: DeliveryReceiptCardProps['until']
  stampPath: DeliveryReceiptCardProps['stampPath']
}

/**
 * 块 3 · 裁决卡（R30：待决 interrupt 保持在轮末）。
 *
 * `legacy` 是 `foldLiveTurn=0` 回滚分支的同一裁决面：待决审批卡 + 澄清卡。
 * 它仍然经由本构件渲染，回滚杠杆不动、DOM 不动。
 */
export interface TurnInterruptLegacyApproval {
  key: string
  approval: ApprovalCardProps['approval']
  resolution: ApprovalCardProps['resolution']
  busy: boolean
  /** 与 `ChatApprovalEntry.error` 同型（必填字符串），回传时可直接交给 resolveApproval。 */
  error: string
}

export interface TurnInterruptLegacyClarify {
  request: ClarifyCardProps['request']
  submitted: boolean
  busy: boolean
  error: string
}

export interface TurnInterruptModel {
  parts: Array<{ key: string, part: InterruptPartProps['part'] }>
  legacy?: {
    approvals: TurnInterruptLegacyApproval[]
    clarify: TurnInterruptLegacyClarify | null
  }
}
