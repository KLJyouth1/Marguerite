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
  // 市场空态/错误态是一整块居中说明 + 主操作；桌宠会落在它的右下角，
  // 气泡与虚线框叠在一起（2026-11-14 /market 实测）。状态面板没有"安全空角"，
  // 直接让桌宠退出这一块，而不是给气泡调透明度。
  '.market-state',
  // 共享空状态（我的文件 / MCP / 技能…）：内容居中但卡片是整宽的，桌宠
  // 会压在卡片右缘、气泡盖住说明（2026-11-14 /artifacts 实测）。空状态没有
  // 可安全停靠的角，统一退出。
  '.empty-panel',
  '.workbench-host',
  // 消息流末尾的交互面（2026-11-09 实测）：桌宠默认落点是「输入框上方右下角」，
  // 而会话区最新一条消息正好在那里 —— 168×186 的矩形会把审批卡的「Allow once」
  // 和媒体卡缩略图整块吃掉（Playwright 点击 60s 超时，拦截元素 .desktop-pet__3d；
  // 真实用户同样点不动）。任何可见按钮都不允许被桌宠压住。
  '.approval-card',
  '.msg-media-card',
  'button',
  '[role="button"]',
] as const

export interface RectLike {
  left: number
  top: number
  right: number
  bottom: number
}

/**
 * 半透明让位区（与上面的「整页让位」区分开）：
 *
 * 桌宠压住可交互控件或首屏正文块时**不隐藏、不挪位**，只降到低透明度并让出
 * 指针事件——内容依然可读可点，用户手动拖出来的位置也不会被重置（挪位会在
 * 重叠消失后跳回原位，那才是打扰）。
 *
 * 三次真实遮挡（审批按钮、对账条说明、空态建议卡）都不是「位置没调好」，
 * 而是浮层没有任何避让规则。所以这里写成按元素类别判定，而不是继续往
 * PET_CONTENT_KEEP_OUT_SELECTORS 里逐个补类名：
 *   - 控件：button / a[href] / input / select / textarea / role=button|link|menuitem
 *   - 正文块：首屏引导区（问候语 + 建议卡 + 说明文字）
 *
 * 边界：不做全文扫描，`p`/`span` 这类通用文本节点不进列表——否则桌宠会在任何
 * 有文字页面上常亮半透明，等于变相移除。新增正文块请加到下面的数组里。
 */
export const PET_DODGE_SELECTORS = [
  'button',
  'a[href]',
  'input',
  'select',
  'textarea',
  'summary',
  '[role="button"]',
  '[role="link"]',
  '[role="menuitem"]',
  '[contenteditable="true"]',
  // 状态/告警文字条（如对账结果、恢复提示）：可读性优先，不给盖。
  '[role="status"]',
  '[role="alert"]',
  '.empty-state',
  '.chat-empty',
] as const

/** 桌宠自身（含能力卡、上下文菜单）里的按钮不算遮挡源。 */
const PET_ROOT_SELECTOR = '.desktop-pet'

/**
 * 可点击控件（2026-11-12 规则）：桌宠或气泡与任何控件的间距不得小于 24px。
 * 与 `PET_DODGE_SELECTORS`（相交才半透明让位）不同，这里用**外扩矩形**判定，
 * 一旦进入 24px 就整只隐藏（parked），不再只降透明度——硬规则，不靠宠物自己躲。
 */
export const PET_CLICKABLE_SELECTORS = [
  'button',
  'a[href]',
  'input',
  'select',
  'textarea',
  'summary',
  '[role="button"]',
  '[role="link"]',
  '[role="menuitem"]',
  '[role="tab"]',
  '[role="switch"]',
  '[role="checkbox"]',
  '[role="radio"]',
  '[role="option"]',
  '[contenteditable="true"]',
] as const

export const PET_CONTROL_CLEARANCE = 24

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
      // 桌宠自身也在 body 里（Teleport），它自己的脉冲条/菜单也是 button：
      // 不排除自己的子树，桌宠会「和自己相交」→ 永远 is-parked（等于整页看不到）。
      if (el.closest('.desktop-pet')) continue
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

/**
 * 硬禁区：桌宠/气泡外扩 24px 后碰到任何可点击控件 → 整只隐藏。
 * 与 petOccludesProtected 的区别：那个相交才半透明让位，这个连「差 24px」也算。
 */
export function petViolatesControlClearance(
  petRect: RectLike,
  root: ParentNode = document,
  selectors: readonly string[] = PET_CLICKABLE_SELECTORS,
  padding = PET_CONTROL_CLEARANCE,
): boolean {
  if (typeof window === 'undefined') return false
  return collectVisibleRects(selectors, root).some(rect => rectIntersects(petRect, rect, padding))
}

/**
 * 桌宠是否压住了可交互控件或正文块（压住 → 调用方降透明度 + 让出指针）。
 *
 * 与 petOverlapsContent 的区别：那个是「这一页不适合桌宠常驻，整只隐藏」，
 * 这个是「这一小块内容不能被挡住，桌宠退让但不消失」。
 */
export function petOccludesProtected(
  petRect: RectLike,
  root: ParentNode = document,
  selectors: readonly string[] = PET_DODGE_SELECTORS,
  padding = 8,
): boolean {
  // 与 isVisible 保持同一道门：没有 window 就没有可量测的布局（SSR / node 测试）。
  if (typeof window === 'undefined') return false
  for (const selector of selectors) {
    for (const el of Array.from(root.querySelectorAll(selector))) {
      // Teleport 到 body 的桌宠自身控件（能力卡按钮、菜单项）是遮挡源本身，跳过。
      const closest = (el as Element).closest
      if (typeof closest === 'function' && closest.call(el, PET_ROOT_SELECTOR)) continue
      if (!isVisible(el)) continue
      const rect = el.getBoundingClientRect()
      if (!rectIntersects(petRect, rect, padding)) continue
      return true
    }
  }
  return false
}
