// 错误卡阅读态（从 ChatView.vue 抽出，行为不变）。
//
// 展开技术细节后的错误卡贴近 live edge 时，把 composer 收敛为单行输入条，
// 给卡片腾出完整高度。展开/收起 <details> 只改卡片高度、不触发消息数组更新，
// 所以卡片自身也要挂 ResizeObserver 驱动复测。依赖一律以 thunk 接入：
// 这些状态在 ChatView 里定义得比本 composable 早或晚，用 thunk 就不必搬动它们。
import { nextTick, onBeforeUnmount, onMounted, watch, type Ref } from 'vue'
import { errorCardNeedsReadingDock } from '@/utils/chat/errorCardClearance'

export interface ErrorCardReadingDeps {
  /** 消息滚动容器，阅读区的判定基准。 */
  thread: () => HTMLElement | null
  /** 输入区在文档流内的外层元素；拿不到就退出阅读态。 */
  composerDock: () => HTMLElement | null
  /** 输入区展开态是否允许收起（单行/多行切换能力）。 */
  canCollapse: () => boolean
  floatingFxEnabled: () => boolean
  isLanding: () => boolean
  slashOpen: () => boolean
  renderedMessages: () => ReadonlyArray<{ id?: string; displayRole: string }>
  /** 阅读态开合，模板直接绑它。 */
  reading: Ref<boolean>
  /** 用户主动展开过错误卡后抑制自动收起，直到下一次新失败。 */
  suppressed: Ref<boolean>
}

export function useErrorCardReading(deps: ErrorCardReadingDeps) {
  // 展开态的 dock 高度缓存：进入阅读态后 dock 会变矮，判定必须用展开态的高度。
  let expandedDockHeight = 0
  let observer: ResizeObserver | null = null
  let observedCard: HTMLElement | null = null
  let measureFrame: number | null = null
  let lastErrorCardId = ''

  function clear() {
    deps.reading.value = false
  }

  function observe() {
    const cards = deps.thread()?.querySelectorAll<HTMLElement>('.msg-error-card')
    const card = cards && cards.length > 0 ? cards[cards.length - 1] : null
    if (card === observedCard) return
    observer?.disconnect()
    observer = null
    observedCard = card
    if (card && typeof ResizeObserver !== 'undefined') {
      observer = new ResizeObserver(() => schedule())
      observer.observe(card)
    }
  }

  function measure() {
    const thread = deps.thread()
    const dock = deps.composerDock()

    if (!deps.floatingFxEnabled() || deps.isLanding()) {
      deps.suppressed.value = false
      clear()
      return
    }
    if (deps.suppressed.value || !thread || !dock || deps.slashOpen() || !deps.canCollapse()) {
      clear()
      return
    }

    const threadRect = thread.getBoundingClientRect()
    // 失败消息后面可能还跟着一条用户气泡（发送侧顺序），所以不能假设错误卡
    // 是「最后一条 rendered message」。取当前滚进视口的最下面一张错误卡：
    // 读者正在看哪张卡，就为哪张卡让出空间。
    const cards = [...thread.querySelectorAll<HTMLElement>('.msg-error-card')]
    const visibleCards = cards.filter(candidate => {
      const rect = candidate.getBoundingClientRect()
      return rect.bottom > threadRect.top + 1 && rect.top < threadRect.bottom - 1
    })
    const card = visibleCards[visibleCards.length - 1] ?? null
    if (!card) {
      clear()
      return
    }

    const cardRect = card.getBoundingClientRect()
    const cardHeight = cardRect.height
    const currentDockHeight = dock.getBoundingClientRect().height
    // 用展开态的缓存高度做判定，避免「收起→容得下→展开→又容不下」的振荡。
    const expandedHeight = expandedDockHeight || currentDockHeight
    // 输入区在文档流内、位于 thread 之后：阅读区就是 thread 自身，判定基准
    // 是 thread 边界（dock 不是压在正文上的覆盖层）。
    if (
      !errorCardNeedsReadingDock({
        card: { top: cardRect.top, bottom: cardRect.bottom },
        thread: { top: threadRect.top, bottom: threadRect.bottom },
        threadViewportHeight: thread.clientHeight,
        expandedDockHeight: expandedHeight,
        currentDockHeight,
        cardHeight,
      })
    ) {
      clear()
      return
    }

    deps.reading.value = true
  }

  function schedule() {
    if (measureFrame !== null) return
    if (typeof window.requestAnimationFrame !== 'function') {
      measure()
      return
    }
    measureFrame = window.requestAnimationFrame(() => {
      measureFrame = null
      measure()
    })
  }

  function onViewportResize() {
    // 视口变化后「展开态高度」缓存失效：先退出阅读态，让 dock 重新展开并由
    // ResizeObserver 测量新高度，再决定是否重新收起。
    expandedDockHeight = 0
    deps.suppressed.value = false
    clear()
    schedule()
  }

  /** 由输入区高度发布逻辑回填展开态高度。 */
  function setExpandedDockHeight(height: number) {
    expandedDockHeight = height
  }

  watch(
    () => deps.renderedMessages(),
    () => {
      // 失败消息后面可能还跟着用户气泡，所以按「最新一张错误卡」而不是
      // 「最后一条消息」来判断是否是新一次失败。
      let latestErrorId = ''
      const list = deps.renderedMessages()
      for (let i = list.length - 1; i >= 0; i--) {
        if (list[i].displayRole === 'error') {
          latestErrorId = list[i].id ?? ''
          break
        }
      }
      if (latestErrorId && latestErrorId !== lastErrorCardId) {
        // 新一次失败重新接管阅读态，不继承上一次用户主动展开的抑制。
        lastErrorCardId = latestErrorId
        deps.suppressed.value = false
      } else if (!latestErrorId) {
        lastErrorCardId = ''
      }
      void nextTick(() => {
        observe()
        measure()
      })
    },
    { flush: 'post' },
  )

  onMounted(() => {
    observe()
    measure()
    window.addEventListener('resize', onViewportResize)
  })

  onBeforeUnmount(() => {
    observer?.disconnect()
    observer = null
    observedCard = null
    if (measureFrame !== null) {
      cancelAnimationFrame(measureFrame)
      measureFrame = null
    }
    window.removeEventListener('resize', onViewportResize)
  })

  return { clear, observe, measure, schedule, setExpandedDockHeight }
}
