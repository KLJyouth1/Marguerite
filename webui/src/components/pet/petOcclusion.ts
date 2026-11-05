/**
 * 桌宠让位判定：
 *
 * 1. 抽屉 / 弹窗 / 全屏层打开时，桌宠必须隐藏（不能画在抽屉之上，也不能继续
 *    吃掉遮罩后的指针事件）；
 * 2. 内容区出现列表 / KPI / 表格 / 输入框时，桌宠不得压在上面。
 *
 * 这里只做「元素是否存在且可见」的判定，摆放策略留给 DesktopPet。
 */

/** 打开即要求桌宠让位的应用级浮层选择器（与 layers.css 的分层语义一致）。 */
export const PET_OVERLAY_SELECTORS = [
  '.sidebar-scrim',
  '.sidebar--drawer.docked',
  '.prov-drawer',
  '.deliv-overlay',
  '.deliv-preview',
  '.chc',
  '.fx-dialog__backdrop',
  '.ccc-remote-backdrop',
  '.setup-provider-modal-overlay',
  '.modal-overlay',
  '.settings-overlay',
  '.cmdp-backdrop',
  '.quick-open-backdrop',
  '.drawer-overlay',
  '.manage-drawer-scrim',
  '.manage-dialog-scrim',
  '.tools-drawer-scrim',
  '.cron-panel-overlay',
  '.chc__scrim',
  '.update-dialog-overlay',
  '.onboarding-overlay',
  '.boot-orch',
  '.lg-detail-overlay',
  '.inspect-overlay',
  '.sandbox-setup-overlay',
  '.tool-sheet-overlay',
  '.share-modal-overlay',
  '.workbench-host--mobile-dialog',
  '.fcd-overlay',
  '.aie-overlay',
  '[aria-modal="true"]',
] as const

/**
 * 内容保护区：桌宠与这些区域相交时视为「不安全落点」。
 *
 * 列表 / KPI 页的策略是**隐藏，不是挪位**（2026-11-02 产品拍板）：
 * 会话列表、KPI 网格、用量表格都是整宽数据面，页面上没有任何一个能保证
 * 168×186 桌宠零遮挡的空角；试遍底部右/右上/左缘候选位，最终都会压到
 * 列表行、KPI 卡或页面操作按钮上，反而制造更严重的遮挡。
 * 因此这些页面直接让桌宠退出（is-parked），只在聊天/宠物等存在安全空角的
 * 页面显示。**不要把这里的隐藏当成 bug 改成「自动挪位」或删掉这些选择器。**
 */
export const PET_CONTENT_KEEP_OUT_SELECTORS = [
  '.hub-list',
  // 用量页整页都是 KPI/热力/表格：与其找角落，不如让桌宠不在这一页常驻。
  '.usage-stage',
  '.stat-row',
  '.usage-table-wrap',
  'table',
  '.chat-composer',
  '.chat-input',
  'input',
  'textarea',
  '[contenteditable="true"]',
  '.rs-panel',
  '.workbench-host',
] as const

export interface RectLike {
  left: number
  top: number
  right: number
  bottom: number
}

export function rectIntersects(a: RectLike, b: RectLike, padding = 0): boolean {
  return !(
    a.right + padding <= b.left
    || a.left - padding >= b.right
    || a.bottom + padding <= b.top
    || a.top - padding >= b.bottom
  )
}

function isVisible(el: Element): boolean {
  if (typeof window === 'undefined' || typeof window.getComputedStyle !== 'function') return false
  const style = window.getComputedStyle(el)
  if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') return false
  const rect = el.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return false
  return (
    rect.bottom > 0
    && rect.right > 0
    && rect.top < window.innerHeight
    && rect.left < window.innerWidth
  )
}

export function hasBlockingOverlay(root: ParentNode = document): boolean {
  if (typeof document === 'undefined') return false
  return PET_OVERLAY_SELECTORS.some(selector =>
    Array.from(root.querySelectorAll(selector)).some(isVisible),
  )
}

export function collectVisibleRects(
  selectors: readonly string[],
  root: ParentNode = document,
): RectLike[] {
  if (typeof document === 'undefined') return []
  const rects: RectLike[] = []
  for (const selector of selectors) {
    for (const el of Array.from(root.querySelectorAll(selector))) {
      if (!isVisible(el)) continue
      const rect = el.getBoundingClientRect()
      rects.push({ left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom })
    }
  }
  return rects
}

export function petOverlapsContent(
  petRect: RectLike,
  root: ParentNode = document,
  selectors: readonly string[] = PET_CONTENT_KEEP_OUT_SELECTORS,
): boolean {
  return collectVisibleRects(selectors, root).some(rect => rectIntersects(petRect, rect, 8))
}
