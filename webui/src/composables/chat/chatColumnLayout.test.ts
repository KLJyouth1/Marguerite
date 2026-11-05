import { describe, expect, it } from 'vitest'

import { shellSplitThreshold } from '@/composables/shell/shellLayout'
import {
  CHAT_MIN_COLUMN_WIDTH,
  chatColumnWidth,
  chatSidePanelPlacement,
  chatSidePanelReserve,
} from './chatColumnLayout'

// 实测口径：`.content--chat` 的内容宽度 = 视口 − docked 侧栏 260px；
// 检查器默认 340px、最宽 420px。并排门槛按最宽检查器预留（984）。
const DOCKED_SIDEBAR_WIDTH = 260
const frame = (viewport: number) => viewport - DOCKED_SIDEBAR_WIDTH

describe('聊天列与右侧检查器', () => {
  it('1440 档 + 340 面板：并排，聊天列 840 ≥560', () => {
    const available = frame(1440)
    expect(available).toBe(1180)
    expect(chatSidePanelPlacement(available, 340)).toBe('reserved')
    expect(chatSidePanelReserve(available, 340)).toBe(340)
    expect(chatColumnWidth(available, 340)).toBe(840)
    expect(chatColumnWidth(available, 340)).toBeGreaterThanOrEqual(CHAT_MIN_COLUMN_WIDTH)
  })

  it('1440 档 + 420 面板：门槛 984，聊天列 760 ≥560', () => {
    const available = frame(1440)
    expect(shellSplitThreshold(420)).toBe(984)
    expect(chatSidePanelPlacement(available, 420)).toBe('reserved')
    expect(chatColumnWidth(available, 420)).toBe(760)
    expect(chatColumnWidth(available, 420)).toBeGreaterThanOrEqual(CHAT_MIN_COLUMN_WIDTH)
  })

  it('1180 档：可用 920 < 984 → 覆盖式抽屉，聊天列保持整宽', () => {
    const available = frame(1180)
    expect(available).toBe(920)
    expect(chatSidePanelPlacement(available, 340)).toBe('overlay')
    expect(chatSidePanelReserve(available, 340)).toBe(0)
    expect(chatColumnWidth(available, 340)).toBe(920)
  })

  it('1024 档：可用 764 < 984 → 覆盖', () => {
    const available = frame(1024)
    expect(chatSidePanelPlacement(available, 340)).toBe('overlay')
    expect(chatSidePanelPlacement(available, 420)).toBe('overlay')
    expect(chatColumnWidth(available, 340)).toBe(764)
  })

  it('门槛恰好相等时并排，低 1px 即改为覆盖', () => {
    const threshold = shellSplitThreshold(340)
    expect(threshold).toBe(984)
    expect(chatSidePanelPlacement(threshold, 340)).toBe('reserved')
    expect(chatSidePanelPlacement(threshold - 1, 340)).toBe('overlay')
    expect(chatColumnWidth(threshold - 1, 340)).toBe(threshold - 1)
  })

  it('390 移动档：面板覆盖，聊天列保留整宽', () => {
    const available = 390
    expect(chatSidePanelPlacement(available, 340)).toBe('overlay')
    expect(chatColumnWidth(available, 340)).toBe(390)
  })

  it('并排门槛不低于 984，面板更宽时继续抬升', () => {
    expect(chatSidePanelPlacement(1000, 300)).toBe('reserved') // 门槛 984
    expect(chatSidePanelPlacement(1000, 420)).toBe('reserved') // 门槛 984
    expect(chatSidePanelPlacement(980, 420)).toBe('overlay') // 980 < 984
    expect(chatSidePanelPlacement(1000, 436)).toBe('reserved') // 门槛 1000
    expect(chatSidePanelPlacement(1000, 500)).toBe('overlay') // 门槛 1064
  })

  it('面板关闭时不占位，聊天列用满容器', () => {
    expect(chatSidePanelPlacement(500, 0)).toBe('reserved')
    expect(chatSidePanelReserve(500, 0)).toBe(0)
    expect(chatColumnWidth(500, 0)).toBe(500)
  })

  it('脏输入按 0 收敛，不产生负宽或 NaN', () => {
    expect(chatSidePanelPlacement(Number.NaN, 340)).toBe('overlay')
    expect(chatSidePanelPlacement(-1, 340)).toBe('overlay')
    expect(chatSidePanelReserve(-1, -1)).toBe(0)
    expect(chatColumnWidth(Number.NaN, 340)).toBe(0)
  })
})
