/**
 * 「下一步建议」的回退 chip 与消息内回合卡之间的唯一通道。
 *
 * 为什么不用全局 DOM 事件：卡片可能被卸载/重建，DOM 事件会静默丢；
 * 这里只登记**当前最后一条助手消息**挂载的那张卡（showTurnSummary 只给它），
 * 卸载时自动撤销登记。
 */
type Handler = () => void

let activeHandler: Handler | null = null

export function registerTurnRevertHandler(handler: Handler): () => void {
  activeHandler = handler
  return () => {
    if (activeHandler === handler) activeHandler = null
  }
}

export function requestTurnRevert(): boolean {
  if (!activeHandler) return false
  activeHandler()
  return true
}
