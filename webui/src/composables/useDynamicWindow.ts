import { computed, onScopeDispose, ref, unref, watch, type ComputedRef, type Ref } from 'vue'
import { registerLiveEdgePin } from '../utils/chat/liveEdgePin'

export type DynamicWindowKey = string | number | symbol

export interface DynamicWindowOptions<T, K extends DynamicWindowKey> {
  items: Ref<readonly T[]> | ComputedRef<readonly T[]>
  scrollContainer: Ref<HTMLElement | null | undefined>
  getKey: (item: T, index: number) => K
  estimateHeight: number | Ref<number>
  overscan?: number | Ref<number>
}

export interface DynamicWindowRow<T, K extends DynamicWindowKey> {
  item: T
  index: number
  key: K
  height: number
}

export interface DynamicWindowApi<T, K extends DynamicWindowKey> {
  visible: ComputedRef<Array<DynamicWindowRow<T, K>>>
  topPad: ComputedRef<number>
  bottomPad: ComputedRef<number>
  setRowRef: (key: K, element: Element | null) => void
  scrollToIndex: (index: number) => void
  /** 程序贴底：置贴底标志后滚到底边。 */
  scrollToBottom: () => void
  /** 贴底标志：到底边置位，只有读者主动上翻或 scrollToIndex 才清除；历史层据此决定前置分页时要不要锚定可见消息。 */
  isPinnedToBottom: () => boolean
}

function lowerBound(values: number[], target: number): number {
  let low = 0
  let high = values.length
  while (low < high) {
    const middle = (low + high) >>> 1
    if (values[middle] < target) low = middle + 1
    else high = middle
  }
  return low
}

export function useDynamicWindow<T, K extends DynamicWindowKey>(
  options: DynamicWindowOptions<T, K>,
): DynamicWindowApi<T, K> {
  const estimateHeight = computed(() => unref(options.estimateHeight))
  const overscan = computed(() => Math.max(0, Math.floor(unref(options.overscan ?? 6))))
  const measurements = new Map<K, number>()
  const measurementVersion = ref(0)
  const scrollTop = ref(options.scrollContainer.value?.scrollTop ?? 0)
  const viewportHeight = ref(options.scrollContainer.value?.clientHeight ?? 0)

  const keys = computed(() =>
    options.items.value.map((item, index) => options.getKey(item, index)))

  const offsets = computed(() => {
    void measurementVersion.value
    const result = new Array<number>(keys.value.length + 1)
    result[0] = 0
    for (let index = 0; index < keys.value.length; index += 1) {
      result[index + 1] = result[index] + (measurements.get(keys.value[index]) ?? estimateHeight.value)
    }
    return result
  })

  const range = computed(() => {
    const count = keys.value.length
    if (count === 0) return { start: 0, end: 0 }

    const positions = offsets.value
    const top = Math.max(0, scrollTop.value)
    let low = 0
    let high = count - 1
    while (low < high) {
      const middle = (low + high) >>> 1
      if (positions[middle + 1] <= top) low = middle + 1
      else high = middle
    }
    const first = low
    const visibleEnd = Math.max(first + 1, lowerBound(positions, top + viewportHeight.value))
    return {
      start: Math.max(0, first - overscan.value),
      end: Math.min(count, visibleEnd + overscan.value),
    }
  })

  const visible = computed(() => {
    const rows: Array<DynamicWindowRow<T, K>> = []
    const positions = offsets.value
    for (let index = range.value.start; index < range.value.end; index += 1) {
      rows.push({
        item: options.items.value[index],
        index,
        key: keys.value[index],
        height: positions[index + 1] - positions[index],
      })
    }
    return rows
  })

  const topPad = computed(() => offsets.value[range.value.start] ?? 0)
  const bottomPad = computed(() => {
    const count = keys.value.length
    return Math.max(0, offsets.value[count] - offsets.value[range.value.end])
  })

  // 吸底保持：总高度由「估算」切到「实测」、以及窗口随 scrollTop 移位时，占位块会突变
  // （首屏 48 条历史实测每条 ~300px，估算 120px）。会话入口的 `scrollTop = scrollHeight` 只在
  // 加载那一刻生效一次：随后 scroll 事件把窗口移到末尾，末尾行实测高度把 bottomPad 顶大，
  // 同一个 scrollTop 就落在会话中部（2026-11-29 Playwright 实测：手机视口打开 48 条历史，
  // 最后一条不在窗口里）。这里用「贴底标志」而不是逐次比较 gap：到达底边的那次 scroll 事件
  // 置位；非贴底程序滚动（用户上滑、跳转、scrollToIndex）才清除。贴底期间任何
  // 高度/视口变化后重新贴底。
  let pinnedToBottom = false
  function atBottom(element: HTMLElement): boolean {
    return element.scrollHeight - element.scrollTop - element.clientHeight <= 2
  }
  function ensurePinned(): void {
    const element = attachedContainer
    if (!pinnedToBottom || disposed || !element || atBottom(element)) return
    scrollToBottom()
  }
  watch([offsets, viewportHeight], () => {
    // post：本组件的 DOM 已按新高度 patched；再等一帧，让同一轮里其它组件（历史层补页、
    // 输入区量高）也落完，再判断是否仍贴底。
    requestAnimationFrame(() => { if (!disposed) ensurePinned() })
  }, { flush: 'post' })

  const rowElements = new Map<K, Element>()
  const rowKeys = new WeakMap<Element, K>()
  let attachedContainer: HTMLElement | null = null
  let disposed = false

  function updateMeasuredHeight(key: K, height: number): void {
    if (!Number.isFinite(height) || height <= 0 || measurements.get(key) === height) return
    measurements.set(key, height)
    measurementVersion.value += 1
  }

  const observer = typeof ResizeObserver === 'undefined'
    ? null
    : new ResizeObserver((entries) => {
      if (disposed) return
      for (const entry of entries) {
        if (entry.target === attachedContainer) {
          viewportHeight.value = attachedContainer.clientHeight
          continue
        }
        const key = rowKeys.get(entry.target)
        if (key !== undefined) updateMeasuredHeight(key, entry.contentRect.height)
      }
    })

  function setRowRef(key: K, element: Element | null): void {
    const previous = rowElements.get(key)
    if (previous === element) return
    if (previous) {
      observer?.unobserve(previous)
      rowKeys.delete(previous)
      rowElements.delete(key)
    }
    if (!element || disposed) return
    rowElements.set(key, element)
    rowKeys.set(element, key)
    observer?.observe(element)
    const height = element.getBoundingClientRect().height
    if (height > 0) updateMeasuredHeight(key, height)
  }

  // 贴底标志只认「读者主动离开底边」：滚轮上滚 / 触摸拖动 / 上翻键 / 直接按在容器上（滚动条）。
  // 不能按 scroll 事件里的位置推断：程序贴底（本窗口、ChatView 输入区贴底、流式跟随）发生在行还是
  // 估算高度的时候，事件派发时行已实测变高，同一个 scrollTop 看起来「不在底边」；内容在上方
  // 变矮时浏览器还会把超界的 scrollTop 夹回去，也派发一个非贴底事件——高负载下这些交错出现，
  // 按位置清标志会把刚贴好的底丢掉（2026-11-29 全量 e2e 实测：48 条历史打开后停在中间）。
  // 跳转 / minimap 走 scrollToIndex，那里显式清除。
  function handleScroll(): void {
    if (!attachedContainer) return
    scrollTop.value = attachedContainer.scrollTop
    if (atBottom(attachedContainer)) pinnedToBottom = true
  }
  const SCROLL_UP_KEYS = new Set(['ArrowUp', 'PageUp', 'Home'])
  function userScrollIntent(event: Event): void {
    if (event.type === 'wheel' && (event as WheelEvent).deltaY >= 0) return
    if (event.type === 'keydown' && !SCROLL_UP_KEYS.has((event as KeyboardEvent).key)) return
    if (event.type === 'pointerdown' && event.target !== attachedContainer) return
    pinnedToBottom = false
  }
  const INTENT_EVENTS = ['wheel', 'touchmove', 'keydown', 'pointerdown'] as const
  function scrollToBottom(): void {
    const element = attachedContainer
    if (!element || disposed) return
    pinnedToBottom = true
    element.scrollTop = element.scrollHeight
    scrollTop.value = element.scrollTop
  }

  function attachContainer(element: HTMLElement | null | undefined): void {
    const next = element ?? null
    if (attachedContainer === next) return
    if (attachedContainer) {
      attachedContainer.removeEventListener('scroll', handleScroll)
      registerLiveEdgePin(attachedContainer, null)
      for (const type of INTENT_EVENTS) attachedContainer.removeEventListener(type, userScrollIntent)
      observer?.unobserve(attachedContainer)
    }
    attachedContainer = next
    if (!next || disposed) return
    scrollTop.value = next.scrollTop
    viewportHeight.value = next.clientHeight
    // 重新挂载（骨架→正文、分栏切换）不重置标志：新容器此刻多半不在底边，若据此清标志，
    // 首屏自动补页就会被历史层当成「正在阅读」而锚定中部。
    if (atBottom(next)) pinnedToBottom = true
    next.addEventListener('scroll', handleScroll, { passive: true })
    registerLiveEdgePin(next, scrollToBottom)
    for (const type of INTENT_EVENTS) next.addEventListener(type, userScrollIntent, { passive: true })
    // 关掉浏览器的滚动锚定：行从估算高度变成实测高度、补页在上方插入内容时，锚定会自行
    // 改 scrollTop 去「保住」某一行，派发一个不是贴底的 scroll 事件，贴底标志就被当成读者
    // 上翻清掉了（高负载下实测变高晚于贴底时必现）。位置由本窗口全权决定。
    next.style.overflowAnchor = 'none'
    observer?.observe(next)
  }

  watch(() => options.scrollContainer.value, attachContainer, { immediate: true, flush: 'sync' })

  watch(keys, (next, previous) => {
    const nextKeys = new Set(next)
    let removedMeasurement = false
    for (const key of measurements.keys()) {
      if (!nextKeys.has(key)) {
        measurements.delete(key)
        removedMeasurement = true
      }
    }
    for (const [key, element] of rowElements) {
      if (!nextKeys.has(key)) {
        observer?.unobserve(element)
        rowKeys.delete(element)
        rowElements.delete(key)
      }
    }
    if (removedMeasurement) measurementVersion.value += 1

    if (previous.length === 0 || next.length <= previous.length) return
    const prefixCount = next.indexOf(previous[0])
    if (prefixCount <= 0) return
    for (let index = 0; index < previous.length; index += 1) {
      if (next[prefixCount + index] !== previous[index]) return
    }

    let addedHeight = 0
    for (let index = 0; index < prefixCount; index += 1) {
      addedHeight += measurements.get(next[index]) ?? estimateHeight.value
    }
    if (attachedContainer) {
      attachedContainer.scrollTop += addedHeight
      scrollTop.value = attachedContainer.scrollTop
    } else {
      scrollTop.value += addedHeight
    }
  }, { flush: 'sync' })

  function scrollToIndex(index: number): void {
    if (!Number.isInteger(index) || index < 0 || index >= keys.value.length) return
    const element = attachedContainer
    if (!element) return
    const targetKey = keys.value[index]
    const applyTarget = () => {
      const currentIndex = keys.value.indexOf(targetKey)
      if (currentIndex < 0 || disposed || !attachedContainer) return
      attachedContainer.scrollTop = offsets.value[currentIndex]
      scrollTop.value = attachedContainer.scrollTop
      pinnedToBottom = atBottom(attachedContainer)
    }
    applyTarget()
    // 补页 watcher 可能与目标导航同帧竞争；下一任务队列按稳定 key 重算，
    // 让最终位置属于目标消息，而不是被旧索引或 prepend 补偿覆盖。
    setTimeout(applyTarget, 0)
  }

  onScopeDispose(() => {
    disposed = true
    attachedContainer?.removeEventListener('scroll', handleScroll)
    if (attachedContainer) {
      registerLiveEdgePin(attachedContainer, null)
      for (const type of INTENT_EVENTS) attachedContainer.removeEventListener(type, userScrollIntent)
    }
    attachedContainer = null
    observer?.disconnect()
    rowElements.clear()
  })

  return { visible, topPad, bottomPad, setRowRef, scrollToIndex, scrollToBottom, isPinnedToBottom: () => pinnedToBottom }
}
