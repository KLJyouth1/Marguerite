/**
 * 聊天列与右侧检查器的并排约束。
 *
 * 桌面端聊天列不能低于 `CHAT_MIN_COLUMN_WIDTH`（560）：hero、消息列与输入面板
 * 都按这个下限排版。M1 起并排门槛不再等价于「扣掉面板后 ≥560」，而是统一的
 * `shellSplitThreshold(当前面板宽) = max(984, 560 + 面板宽 + 4)`：
 * 984 由「主列 560 + 检查器最宽 420 + 留边 4」推导；1024 档（左栏图标轨后
 * 可用 960）因此落到覆盖式抽屉，1280/1440 档仍并排。
 *
 * 右侧面板宽度由用户拖拽（300..420），这里**不写任何视口断点**：调用方传入
 * 实测容器宽度与当前面板宽度，由这两个数决定并排还是覆盖。
 */

import { SHELL_MAIN_MIN_WIDTH, shellSplitThreshold } from '@/composables/shell/shellLayout'

/** 桌面端聊天列最小可读宽度（单一事实源在 shellLayout，这里保留既有导出名）。 */
export const CHAT_MIN_COLUMN_WIDTH = SHELL_MAIN_MIN_WIDTH

export type ChatSidePanelPlacement = 'reserved' | 'overlay'

function finite(value: number): number {
  return Number.isFinite(value) ? Math.max(0, value) : 0
}

/**
 * 面板能否与聊天列并排。
 *
 * - `reserved`：可用宽 ≥ `shellSplitThreshold(panel)`，聊天列收缩、面板占位；
 * - `overlay`：可用宽度不足，聊天列保住整宽，面板改为覆盖式抽屉。
 */
export function chatSidePanelPlacement(
  availableWidth: number,
  panelWidth: number,
): ChatSidePanelPlacement {
  const available = finite(availableWidth)
  const panel = finite(panelWidth)
  // 面板未打开 / 宽度为 0 时不占位，聊天列直接用满容器。
  if (panel === 0) return 'reserved'
  return available >= shellSplitThreshold(panel) ? 'reserved' : 'overlay'
}

/** 并排时需要给面板预留的宽度；覆盖式抽屉不占聊天列。 */
export function chatSidePanelReserve(
  availableWidth: number,
  panelWidth: number,
): number {
  return chatSidePanelPlacement(availableWidth, panelWidth) === 'reserved'
    ? finite(panelWidth)
    : 0
}

/** 扣除面板占位后聊天列的实际宽度（供单测与断言使用）。 */
export function chatColumnWidth(
  availableWidth: number,
  panelWidth: number,
): number {
  return finite(availableWidth) - chatSidePanelReserve(availableWidth, panelWidth)
}
