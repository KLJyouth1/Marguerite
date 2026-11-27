// 会话历史恢复状态控制器（从 ChatView.vue 抽出，行为不变）。
//
// 只归属「历史读失败 → 有界自动重试 → 失败态文案」这条链路：
// 初次读失败（首启瞬时不可用）不该只能等用户手点「重新加载历史」；重连路径仍由
// session bootstrap 的 handleConnectionState 兜底，这里补齐「连接从未掉线、读请求
// 自身失败」那个窗口。退避与预算判定留在 utils/chat/historyAutoRetry.ts（单一真源），
// 本控制器只持有 attempt / timer / exhausted 这三个本地状态。
import { computed, ref, watch, type Ref } from 'vue'
import type { ChatHistoryState, HistoryFailureInfo } from '@/composables/chat/useChatHistory'
import type { SessionLivePhase } from '@/composables/chat/sessionBootstrapContract'
import {
  resolveChatHistoryRecoveryState,
  shouldShowConfirmedEmptySession,
  visibleChatHistoryRecoveryState,
} from '@/utils/chat/sessionLoadState'
import {
  HISTORY_AUTO_RETRY_DELAYS_MS,
  decideHistoryAutoRetry,
} from '@/utils/chat/historyAutoRetry'
import { isTransientHistoryFailure } from '@/composables/chat/sessionBootstrapContract'

export interface ChatHistoryRecoveryDeps {
  historyState: Readonly<Ref<ChatHistoryState>>
  lastHistoryFailure: Readonly<Ref<HistoryFailureInfo | null>>
  /** 直接重发一次历史请求（coordinator 的入口，不经手动重试包装，避免每次自动重试复位预算）。 */
  retryHistoryRequest: () => unknown
  isNewChatLanding: Readonly<Ref<boolean>>
  isStreaming: Readonly<Ref<boolean>>
  livePhase: Readonly<Ref<SessionLivePhase>>
  pendingSessionIntent: Readonly<Ref<string | null>>
  messageCount: () => number
}

export function useChatHistoryRecovery(deps: ChatHistoryRecoveryDeps) {
  const {
    historyState,
    lastHistoryFailure,
    retryHistoryRequest,
    isNewChatLanding,
    isStreaming,
    livePhase,
    pendingSessionIntent,
    messageCount,
  } = deps

  const historyRecoveryState = computed(() => {
    return resolveChatHistoryRecoveryState({
      isDraftLanding: isNewChatLanding.value,
      initialHistoryStatus: historyState.value.initialLoadStatus,
      retrying: historyState.value.retrying,
      recoveryError: historyState.value.recoveryError,
    })
  })

  const visibleHistoryRecoveryState = computed(() => (
    visibleChatHistoryRecoveryState(historyRecoveryState.value)
  ))

  // 历史恢复失败态的有界自愈：初次读失败（首启瞬时不可用）不该只能等用户手点
  // 「重新加载历史」。重连路径由 bootstrap 的 handleConnectionState 兜底，这里
  // 补齐「连接从未掉线、读请求自身失败」这一窗口；预算耗尽仍是诚实的手动重试。
  // 退避与预算判定在 `utils/chat/historyAutoRetry.ts`：旧实现把「重试进行中」
  // 也当成新一轮故障并把 attempt 复位为 0，于是永远取第一档 1s —— 实测 64s 内
  // 发了 64 次 `chat.history`（约 1Hz），既刷屏又持续占用网关在途名额。
  const historyAutoRetryExhausted = ref(false)
  let historyAutoRetryTimer: ReturnType<typeof setTimeout> | null = null
  let historyAutoRetryAttempt = 0

  function cancelHistoryAutoRetry() {
    if (!historyAutoRetryTimer) return
    clearTimeout(historyAutoRetryTimer)
    historyAutoRetryTimer = null
  }

  /** 手动重试是用户意图：给它一整轮新的自动退避预算，并把「已停止」文案复位。 */
  function resetHistoryAutoRetryBudget() {
    historyAutoRetryAttempt = 0
    historyAutoRetryExhausted.value = false
  }

  watch(visibleHistoryRecoveryState, state => {
    // 永久失败（参数/协议被拒等）重跑也是同一个结果：直接留给手动按钮，
    // 把预算标记为用尽，别用无意义的请求掩盖真实原因。
    if (state === 'history-error') {
      const failure = lastHistoryFailure.value
      const transient = isTransientHistoryFailure({
        error: failure?.error,
        canonicalAvailable: failure?.canonicalAvailable ?? historyState.value.canonicalAvailable,
      })
      if (!transient && historyAutoRetryAttempt < HISTORY_AUTO_RETRY_DELAYS_MS.length) {
        historyAutoRetryAttempt = HISTORY_AUTO_RETRY_DELAYS_MS.length
      }
    }
    const decision = decideHistoryAutoRetry({
      state,
      attempt: historyAutoRetryAttempt,
      scheduled: historyAutoRetryTimer !== null,
    })
    historyAutoRetryAttempt = decision.attempt
    if (decision.kind === 'keep') return
    if (decision.kind === 'idle') {
      cancelHistoryAutoRetry()
      historyAutoRetryExhausted.value = false
      return
    }
    if (decision.kind === 'exhausted') {
      // 到上限：保留失败态与手动按钮，只把文案换成「自动重试已停止」。
      historyAutoRetryExhausted.value = historyAutoRetryAttempt > 0
      return
    }
    historyAutoRetryExhausted.value = false
    historyAutoRetryTimer = setTimeout(() => {
      historyAutoRetryTimer = null
      if (visibleHistoryRecoveryState.value !== 'history-error') return
      // 走 coordinator 直接重发；不经手动重试包装，避免每次自动重试又复位预算。
      void retryHistoryRequest()
    }, decision.delayMs)
  })

  const liveRecoveryState = computed(() => {
    if (livePhase.value === 'degraded') return 'live-degraded' as const
    if (
      livePhase.value === 'connecting'
      && historyRecoveryState.value === null
    ) {
      return 'live-connecting' as const
    }
    return null
  })

  const showConfirmedEmptySession = computed(() => shouldShowConfirmedEmptySession({
    isDraftLanding: isNewChatLanding.value,
    isStreaming: isStreaming.value,
    messageCount: messageCount(),
    initialHistoryStatus: historyState.value.initialLoadStatus,
    // 裸 /chat（刷新后 lastRoute 只恢复路径、丢弃 ?session=）会重建一个临时草稿：
    // 它不请求历史，状态永远停在 pending。这里把它当作权威空会话，避免空态被跳过。
    isNewSession: pendingSessionIntent.value === 'new_chat',
  }))

  return {
    historyRecoveryState,
    visibleHistoryRecoveryState,
    historyAutoRetryExhausted,
    liveRecoveryState,
    showConfirmedEmptySession,
    cancelHistoryAutoRetry,
    resetHistoryAutoRetryBudget,
  }
}
