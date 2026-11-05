import { computed, onScopeDispose, ref, unref, watch, type ComputedRef, type Ref } from 'vue'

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

  function handleScroll(): void {
    if (attachedContainer) scrollTop.value = attachedContainer.scrollTop
  }

  function attachContainer(element: HTMLElement | null | undefined): void {
    const next = element ?? null
    if (attachedContainer === next) return
    if (attachedContainer) {
      attachedContainer.removeEventListener('scroll', handleScroll)
      observer?.unobserve(attachedContainer)
    }
    attachedContainer = next
    if (!next || disposed) return
    scrollTop.value = next.scrollTop
    viewportHeight.value = next.clientHeight
    next.addEventListener('scroll', handleScroll, { passive: true })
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
    }
    applyTarget()
    // 补页 watcher 可能与目标导航同帧竞争；下一任务队列按稳定 key 重算，
    // 让最终位置属于目标消息，而不是被旧索引或 prepend 补偿覆盖。
    setTimeout(applyTarget, 0)
  }

  onScopeDispose(() => {
    disposed = true
    attachedContainer?.removeEventListener('scroll', handleScroll)
    attachedContainer = null
    observer?.disconnect()
    rowElements.clear()
  })

  return { visible, topPad, bottomPad, setRowRef, scrollToIndex }
}
