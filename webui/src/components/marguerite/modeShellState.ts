/**
 * modeShellState.ts — 四模式主区的「切换不丢状态」状态层（Task 1.3.3）。
 *
 * 为什么存在
 * ----------
 * 主区骨架（shells/*.vue）只负责布局，内容与事件仍由 ModesView 持有。切换模式时
 * 骨架被 KeepAlive 缓存，子工作区组件不重挂载；但**主区自己**的这几样东西必须按模式
 * 隔离，否则「回到某个工作区」时看到的是另一个工作区留下的输入：
 *
 *   - 草稿（draft）：输入框里没发出去的文字；
 *   - 排队输入（queue）：模型还在 working/thinking 时提交的文字，按顺序排队；
 *   - 视口（viewport）：主区滚动容器的滚动位置。
 *
 * 输出（消息与请求台账）**不在这里**：它是四个模式共用的唯一状态出口（设计稿 §3），
 * 切换模式既不丢也不分叉。
 *
 * 边界：状态是组件实例级的 —— 路由级 keepAlive 在应用会话切换间保住 ModesView 实例，
 * 所以状态随之存活；实例被缓存淘汰后不恢复（本层不落盘，见设计稿 §4）。
 */
import type { ModeId } from './tokens'

/** 单个模式的输入态。 */
export interface ModeInputState {
  /** 草稿：输入框里没发出去的文字。 */
  draft: string
  /** 排队输入：模型工作中提交的文字，idle 时按顺序各发一次。 */
  queue: string[]
}

/** 主区滚动容器在某个模式下的位置。 */
export interface ModeShellViewport {
  top: number
  left: number
  /** 记位置时的那个滚动容器：回来时写回同一个元素，不重新猜（会话切换后
   *  容器可能还没排版完，重新发现会落到文档根上）。 */
  container: HTMLElement | null
}

export type ModeInputStates = Record<ModeId, ModeInputState>
export type ModeShellViewports = Record<ModeId, ModeShellViewport>

export function createModeInputStates(): ModeInputStates {
  return {
    video: { draft: '', queue: [] },
    coding: { draft: '', queue: [] },
    office: { draft: '', queue: [] },
    home: { draft: '', queue: [] },
  }
}

export function createModeShellViewports(): ModeShellViewports {
  return {
    video: { top: 0, left: 0, container: null },
    coding: { top: 0, left: 0, container: null },
    office: { top: 0, left: 0, container: null },
    home: { top: 0, left: 0, container: null },
  }
}

/**
 * 找到真正在滚的祖先容器；找不到时退回文档滚动元素。
 *
 * 只认「overflow-y 是 auto/scroll 且内容比盒子高」的祖先：主区骨架自己不是滚动容器，
 * 滚动发生在宿主（.content / 文档根）。happy-dom 下 getComputedStyle 与 scrollHeight
 * 都是空值，函数一路走到 document.scrollingElement，同样安全。
 */
export function findScrollContainer(el: HTMLElement | null): HTMLElement | null {
  let node: HTMLElement | null = el?.parentElement ?? null
  while (node) {
    const overflowY = typeof getComputedStyle === 'function' ? getComputedStyle(node).overflowY : ''
    if ((overflowY === 'auto' || overflowY === 'scroll') && node.scrollHeight > node.clientHeight) {
      return node
    }
    node = node.parentElement
  }
  return typeof document === 'undefined' ? null : (document.scrollingElement as HTMLElement | null)
}

/** 把当前滚动位置记到 `into`（切换离开该模式前调用）。 */
export function captureViewport(el: HTMLElement | null, into: ModeShellViewport): void {
  const container = findScrollContainer(el)
  if (!container) return
  into.container = container
  into.top = container.scrollTop
  into.left = container.scrollLeft
}

/** 把 `from` 里记的位置写回同一个滚动容器（回到该模式后调用）。 */
export function restoreViewport(el: HTMLElement | null, from: ModeShellViewport): void {
  const container = from.container ?? findScrollContainer(el)
  if (!container) return
  container.scrollTop = from.top
  container.scrollLeft = from.left
}
