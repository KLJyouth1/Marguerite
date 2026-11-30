// Mallow 在聊天页的状态推导。
//
// 只读 ChatView 已有的三个真实流式信号，不新增 RPC、不猜测：
//   - thinkingVisible        流式回合正在思考（useChatStream）
//   - isStreaming            正在流式输出 / 工具执行中（useChatStream）
//   - streamHasVisibleOutput 本轮已有可见输出（useChatStream）
//
// 状态优先级：thinking > working > done（短暂闪现）> idle。
//   - thinking：思考中。thinkingVisible 为真时优先显示思考，即使也在流式。
//   - working：流式进行中（有输出或工具在跑）。
//   - done：仅当一轮流式“真的结束、且本轮出过可见内容”时闪现，随后回 idle。
//     流式结束时没有任何可见输出（中途取消、首 token 前失败等）不闪 done，
//     直接回 idle——不把“没做完”演成“做完了”。
//   - idle：其余一切情况。
//
// Mallow 升级（2026-11-30，第 4 路）：新增 pat()——用户在聊天页真实点击
// 娃娃摸摸头时，mallowState 短暂覆盖为 petted 1.5 秒，随后自动回落到
// resolveMallowChatState 的推导结果。petted 只由这次真实点击触发；
// resolveMallowChatState 本身仍是纯函数，绝不返回任何表达态、不伪造。
//
// 明确不驱动的状态（没有可核实的信号，就不演）：
//   - listening：聊天页没有已核实的语音输入 / 倾听信号；“等用户打字”不是倾听。
//   - error：聊天页没有单一可核实的“本轮出错”信号（errorCardReading 只是
//     错误卡的阅读态，不是错误存在本身）。出错时娃娃保持 idle，不谎报也不装没事；
//     如后续接上 error 信号，在此加一档并补测试。
//   - celebrating：没有可核实的庆祝触发源。
//   - mode：聊天页没有 video / coding / office 的模式归属，挂载处固定传 'home'
//     （娃娃的 home 装扮：花朵发夹），不从 activeUserMode（plan / agent /
//     ensemble…运行时档位）硬凑一个模式出来。
import { computed, onUnmounted, ref, watch, type ComputedRef, type Ref } from 'vue'
import type { DollState } from '@/components/marguerite/DollCompanion.vue'

/** done 闪现时长：与 ModesView 的 2400ms 收尾一致（ModesView.vue onWorking）。 */
export const MALLOW_DONE_FLASH_MS = 2400

/** 摸摸头 petted 覆盖时长：与桌宠 useMallowPet.MALLOW_PET_PAT_MS 一致。 */
export const MALLOW_CHAT_PAT_MS = 1500

export interface MallowChatSignals {
  isStreaming: Readonly<Ref<boolean>>
  thinkingVisible: Readonly<Ref<boolean>>
  streamHasVisibleOutput: Readonly<Ref<boolean>>
}

export interface MallowChatStateInput {
  streaming: boolean
  thinking: boolean
  doneFlash: boolean
}

/**
 * 纯映射：便于单测，也让“缺信号 → idle”这条纪律只有一处实现。
 * 优先级 thinking > working > done > idle。
 */
export function resolveMallowChatState(input: MallowChatStateInput): DollState {
  if (input.thinking) return 'thinking'
  if (input.streaming) return 'working'
  if (input.doneFlash) return 'done'
  return 'idle'
}

/**
 * 聊天页娃娃状态。调用方（ChatView）在 useChatStream 解构后接上即可：
 *
 *   const { mallowState, pat } = useMallowChatState({
 *     isStreaming, thinkingVisible, streamHasVisibleOutput,
 *   })
 *
 * done 闪现只由“流式从 true 变 false 且本轮出过可见内容”触发；新一轮流式
 * 开始会立刻取消未走完的闪现；卸载时清掉定时器，不留野指针。
 *
 * pat() 只由用户在聊天页真实点击娃娃触发：mallowState 短暂覆盖为 petted
 * MALLOW_CHAT_PAT_MS，随后自动回落到信号推导结果；重复点击重新计时。
 */
export function useMallowChatState(signals: MallowChatSignals): {
  mallowState: ComputedRef<DollState>
  /** 真实点击摸摸头：petted 覆盖 1.5 秒后自动回落；返回 true 表示覆盖已挂上。 */
  pat: () => boolean
} {
  const doneFlash = ref(false)
  const patOverlay = ref(false)
  let doneTimer: ReturnType<typeof setTimeout> | null = null
  let patTimer: ReturnType<typeof setTimeout> | null = null

  function clearDoneTimer(): void {
    if (doneTimer !== null) {
      clearTimeout(doneTimer)
      doneTimer = null
    }
  }

  function clearPatTimer(): void {
    if (patTimer !== null) {
      clearTimeout(patTimer)
      patTimer = null
    }
  }

  /** 真实点击摸摸头：petted 覆盖 1.5 秒，到期回落到信号推导结果。 */
  function pat(): boolean {
    patOverlay.value = true
    clearPatTimer()
    patTimer = setTimeout(() => {
      patOverlay.value = false
      patTimer = null
    }, MALLOW_CHAT_PAT_MS)
    return true
  }

  // 本轮是否出过可见内容：只在流式进行中采样，避免“上一轮的输出”被算到下一轮。
  const hadVisibleOutput = ref(false)
  watch(
    () => signals.streamHasVisibleOutput.value,
    (visible) => {
      if (visible && signals.isStreaming.value) hadVisibleOutput.value = true
    },
  )

  watch(
    () => signals.isStreaming.value,
    (streaming) => {
      if (streaming) {
        // 新一轮开始：取消上一轮的 done 闪现，本轮输出重新采样。
        clearDoneTimer()
        doneFlash.value = false
        hadVisibleOutput.value = false
        return
      }
      // 流式结束：只有“本轮真的出过可见内容”才闪 done，否则直接 idle。
      if (hadVisibleOutput.value) {
        doneFlash.value = true
        clearDoneTimer()
        doneTimer = setTimeout(() => {
          doneFlash.value = false
          doneTimer = null
        }, MALLOW_DONE_FLASH_MS)
      }
    },
  )

  onUnmounted(() => {
    clearDoneTimer()
    clearPatTimer()
  })

  const mallowState = computed<DollState>(() =>
    // 摸摸头覆盖优先于信号推导；到期自动回落，不改信号本身。
    patOverlay.value
      ? 'petted'
      : resolveMallowChatState({
          streaming: signals.isStreaming.value,
          thinking: signals.thinkingVisible.value,
          doneFlash: doneFlash.value,
        }),
  )

  return { mallowState, pat }
}
