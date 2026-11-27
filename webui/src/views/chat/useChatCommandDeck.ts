// 指挥台（CommandDeck）与本回合建议行（从 ChatView.vue 抽出，行为不变）。
//
// 相位只由**已有**信号推导（是否有活动会话 / 在跑的工具任务组 / 待确认事项），
// 不新增任何 RPC；信号缺失时 useWorkPhase 已经落到 idle，不在这里猜。动作同样只给
// 本视图真实存在的能力（停止 / 聚焦待确认 / 打开改动抽屉）—— 没有对应能力就不放
// 按钮，也不放一个点了没反应的占位。
//
// 「下一步建议」只在有改动可操作时出现，并与汇总条共用同一次台账查询（不单独拉）。
import { computed, nextTick, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useWorkPhase } from '@/composables/shell/useWorkPhase'
import type { ChatApprovalEntry, ChatClarifyRequest } from '@/composables/chat/useChatApprovals'
import type { ChatRenderedMessage } from '@/types/chat'
import type { ForkTransitionState } from '@/utils/chat/forkTransition'
import { isLastTurnSuccessful, resolveLastTurnStartTs } from '@/utils/chat/lastTurnStart'

export interface ChatCommandDeckDeps {
  sessionKey: Readonly<Ref<string>>
  renderedMessages: Readonly<Ref<ChatRenderedMessage[]>>
  isStreaming: Readonly<Ref<boolean>>
  isNewChatLanding: Readonly<Ref<boolean>>
  shareMode: Readonly<Ref<boolean>>
  forkTransition: Readonly<Ref<ForkTransitionState | null>>
  autoScroll: Readonly<Ref<boolean>>
  activeTaskGroups: Readonly<Ref<Set<string>>>
  approvalEntries: Readonly<Ref<ChatApprovalEntry[]>>
  pendingClarify: Readonly<Ref<ChatClarifyRequest | null>>
  canStop: Readonly<Ref<boolean>>
  /** 打开本回合改动抽屉（侧栏面板在更晚处装配，故以 thunk 接入）。 */
  openFileChanges: () => void
  scrollToBottom: () => void
  /** 复用既有审批聚焦链路（与侧栏 AttentionLayer 同一条），不在这里滚动 DOM。 */
  requestApprovalFocus: (payload: { approvalId: string, sessionKey: string }) => void
  /** 停止本轮：停止动作在更晚处装配，故以 thunk 形式接入。 */
  stopTurn: () => void
  openSettings: () => void
}

export function useChatCommandDeck(deps: ChatCommandDeckDeps) {
  const { t } = useI18n()
  const {
    sessionKey,
    renderedMessages,
    isStreaming,
    isNewChatLanding,
    shareMode,
    forkTransition,
    autoScroll,
    activeTaskGroups,
    approvalEntries,
    pendingClarify,
    canStop,
    openFileChanges,
    scrollToBottom,
    requestApprovalFocus,
    stopTurn,
    openSettings,
  } = deps

  /**
   * 本回合文件改动汇总的时间窗左界：最近一条助手消息之前的用户消息时间戳。
   * 流式进行中、新会话首屏、分享/分叉过渡期间都不显示 —— 那几种状态下
   * 「本回合」尚未定型，给出汇总只会让用户误以为它已经结束。
   */
  const lastTurnChangeSince = computed<string | number | null>(() =>
    resolveLastTurnStartTs(renderedMessages.value, {
      blocked: Boolean(
        isStreaming.value || isNewChatLanding.value || shareMode.value || forkTransition.value,
      ),
    }),
  )

  /**
   * 汇总条上报的「本回合确实有改动」信号 —— 下一步建议只在有改动可操作时出现，
   * 并与汇总条共用同一次台账查询（不再单独拉一遍）。
   */
  const turnChangeStats = ref<{ files: number, canRevert: boolean }>({ files: 0, canRevert: false })
  watch(lastTurnChangeSince, () => {
    turnChangeStats.value = { files: 0, canRevert: false }
  })

  const showTurnSuggestions = computed(() => (
    lastTurnChangeSince.value !== null &&
    turnChangeStats.value.files > 0 &&
    isLastTurnSuccessful(renderedMessages.value)
  ))

  // 建议行是在台账返回后才出现的（晚于流式收尾的那次贴底）——
  // 仍跟着底部时补一次滚动，否则 chip 会刚好落在视口下沿之外。
  watch(showTurnSuggestions, async (visible) => {
    if (!visible || !autoScroll.value) return
    await nextTick()
    scrollToBottom()
  })

  const workPhaseSessions = computed(() =>
    isNewChatLanding.value || !sessionKey.value ? [] : [{ key: sessionKey.value }],
  )
  const workPhase = useWorkPhase({
    sessions: workPhaseSessions,
    activeToolCount: computed(() => activeTaskGroups.value.size),
    pendingConfirmationCount: computed(
      () => approvalEntries.value.filter(entry => !entry.resolution).length
        + (pendingClarify.value ? 1 : 0),
    ),
  })

  function focusOldestPendingApproval() {
    const pending = approvalEntries.value.find(entry => !entry.resolution)
    if (!pending) return
    requestApprovalFocus({
      approvalId: pending.approval.id,
      sessionKey: pending.approval.sessionKey || sessionKey.value,
    })
  }

  const commandDeckActions = computed<Array<{ id: string; label: string }>>(() => {
    const actions: Array<{ id: string; label: string }> = []
    if (canStop.value) {
      actions.push({ id: 'stop-turn', label: t('shell.commandDeck.actions.stopTurn') })
    }
    if (approvalEntries.value.some(entry => !entry.resolution) || pendingClarify.value) {
      actions.push({ id: 'review-pending', label: t('shell.commandDeck.actions.reviewPending') })
    }
    if (lastTurnChangeSince.value !== null) {
      actions.push({ id: 'view-diff', label: t('shell.commandDeck.actions.viewDiff') })
    }
    // 没有具体下一步时不摆「设置」兜底按钮：那会让指挥台在每条历史会话顶部
    // 常驻 41px，只为了一个随时能从侧栏/顶栏进入的设置页。组件自身的契约是
    // 「没有可做的事就整块不渲染」。
    return actions
  })

  /**
   * 指挥台只在「有活的回合」出现：单纯查看历史时它只剩一条「看本轮 diff」，
   * 而同一条消息里的 turn changeset 已经提供同一入口。历史会话里它是纯占高
   * （1440×900 实测 41px，占对话可视高度近 10%），相位还会停在 explore
   * 误导成「任务仍在跑」。
   */
  const commandDeckVisible = computed(() =>
    !isNewChatLanding.value
    && commandDeckActions.value.some(action => action.id !== 'view-diff'),
  )

  function onCommandDeckActivate(actionId: string) {
    if (actionId === 'stop-turn') {
      stopTurn()
      return
    }
    if (actionId === 'review-pending') {
      focusOldestPendingApproval()
      return
    }
    if (actionId === 'view-diff') {
      openFileChanges()
      return
    }
    if (actionId === 'open-settings') {
      openSettings()
    }
  }

  return {
    lastTurnChangeSince,
    turnChangeStats,
    showTurnSuggestions,
    workPhase,
    commandDeckActions,
    commandDeckVisible,
    onCommandDeckActivate,
  }
}
