// 待发队列条目的用户动作（从 ChatView.vue 抽出，行为不变）。
//
// 只处理「对队列里某一条做什么」：编辑回填、立即插送、上下调序、把某条改成 steer。
// 真正的投递仍由 useChatPendingQueue / useChatSend 承担 —— 这里不复制任何发送逻辑，
// 只把 pendingQueue 数组上的可见条目操作（隐藏控制项与投递中的条目一律不动）收口。
import type { Ref } from 'vue'
import { nextTick } from 'vue'
import type { ChatPendingItem } from '@/types/chat'
import type { ChatSendOutcome } from '@/composables/chat/useChatSend'
import type { ChatComposerHandle } from './chat-view.types'

export interface ChatPendingItemActionsDeps {
  sessionKey: Readonly<Ref<string>>
  pendingQueue: Ref<ChatPendingItem[]>
  inputText: Ref<string>
  pendingAttachments: Ref<import('@/types/chat').Attachment[]>
  pendingSessionIntent: Ref<string | null>
  composerRef: Readonly<Ref<ChatComposerHandle | null>>
  autoResizeTextarea: () => void
  beginPendingDelivery: (index: number, hiddenControl?: boolean) => ChatPendingItem | null
  settlePendingDelivery: (item: ChatPendingItem, outcome: ChatSendOutcome) => void
  /** 队列 drain 的调度入口（与装配层同一份，不另造定时器）。 */
  schedulePendingDrainAfterTerminal: () => void
  flushDeferredPendingDrain: () => void
  /** 隐藏控制项的投递与普通 steer 在更晚处装配：thunk 保持「调用时读取」。 */
  dispatchQueuedHiddenSend: (item: ChatPendingItem, ownerSessionKey: string) => Promise<ChatSendOutcome>
  sendQueuedSteer: (item: ChatPendingItem) => Promise<ChatSendOutcome>
}

export function useChatPendingItemActions(deps: ChatPendingItemActionsDeps) {
  const {
    sessionKey,
    pendingQueue,
    inputText,
    pendingAttachments,
    pendingSessionIntent,
    composerRef,
    autoResizeTextarea,
    beginPendingDelivery,
    settlePendingDelivery,
    schedulePendingDrainAfterTerminal,
    flushDeferredPendingDrain,
    dispatchQueuedHiddenSend,
    sendQueuedSteer,
  } = deps

  function takeVisiblePendingItem(index: number) {
    const item = pendingQueue.value[index]
    if (!item || item.hiddenControl || item.deliveryState) return null
    pendingQueue.value.splice(index, 1)
    return item
  }

  function editPendingMessage(index: number) {
    const item = takeVisiblePendingItem(index)
    if (!item) return
    inputText.value = [item.text, inputText.value].filter(text => text.trim()).join('\n')
    pendingAttachments.value = [...(item.attachments || []), ...pendingAttachments.value]
    pendingSessionIntent.value = item.intent || pendingSessionIntent.value
    autoResizeTextarea()
    nextTick(() => composerRef.value?.focusTextarea())
  }

  async function steerPendingMessage(index: number) {
    const candidate = pendingQueue.value[index]
    const item = beginPendingDelivery(index, candidate?.hiddenControl === true)
    if (!item) return

    let outcome: ChatSendOutcome = 'retryable_failure'
    try {
      outcome = item.hiddenControl
        ? await dispatchQueuedHiddenSend(item, item.ownerSessionKey || sessionKey.value)
        : await sendQueuedSteer(item)
    } finally {
      settlePendingDelivery(item, outcome)
    }
  }

  /**
   * 直接发送：把该条提到可见队首并立即尝试投递。
   * 空闲时队列会当场发出；正在执行时它成为本轮结束后的第一条（不打断当前任务）。
   */
  function sendPendingNow(index: number) {
    const item = takeVisiblePendingItem(index)
    if (!item) return
    const head = pendingQueue.value.findIndex(
      candidate => !candidate.hiddenControl && !candidate.deliveryState,
    )
    pendingQueue.value.splice(head < 0 ? 0 : head, 0, item)
    schedulePendingDrainAfterTerminal()
    flushDeferredPendingDrain()
  }

  /** 队列内上下调序：只交换普通条目，机器控制项与投递中的条目保持原位。 */
  function movePendingMessage(index: number, delta: -1 | 1) {
    const item = pendingQueue.value[index]
    if (!item || item.hiddenControl || item.deliveryState) return
    let target = index + delta
    while (target >= 0 && target < pendingQueue.value.length) {
      const candidate = pendingQueue.value[target]
      if (!candidate.hiddenControl && !candidate.deliveryState) break
      target += delta
    }
    if (target < 0 || target >= pendingQueue.value.length) return
    pendingQueue.value.splice(index, 1)
    pendingQueue.value.splice(target, 0, item)
  }

  return {
    editPendingMessage,
    steerPendingMessage,
    sendPendingNow,
    movePendingMessage,
  }
}
