/**
 * 「贴到底边」的唯一入口。虚拟滚动窗口挂到容器上时会登记自己的贴底实现：它会先置贴底标志
 * 再改 scrollTop，这样随后派发的 scroll 事件不会被当成「读者离开了底边」（首屏行是估算高度，
 * 事件派发时行已实测变高，同一个 scrollTop 看起来不在底边）。没登记时退回原生写法。
 */
const pins = new WeakMap<HTMLElement, () => void>()

export function registerLiveEdgePin(container: HTMLElement, pin: (() => void) | null): void {
  if (pin) pins.set(container, pin)
  else pins.delete(container)
}

export function pinToLiveEdge(container: HTMLElement | null | undefined): void {
  if (!container) return
  const pin = pins.get(container)
  if (pin) pin()
  else container.scrollTop = container.scrollHeight
}
