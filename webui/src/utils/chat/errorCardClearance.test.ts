import { describe, expect, it } from 'vitest'

import {
  ERROR_CARD_READING_GAP_PX,
  composerReclaimableHeight,
  errorCardNeedsReadingDock,
  expandedThreadViewportHeight,
} from './errorCardClearance'

/**
 * 几何取自 1440×900 的真实视口读数（2026-11-12）：
 * - 展开态：thread 视口 509px（131.8..641.6），dock 197px，dock 在 thread 之后
 *   （文档流内，不覆盖对话区），thread 底部预留 48px。
 * - 收起态：thread 视口 631px（131.8..763.4），dock 76px。
 * 判定基准是 thread 自身边界，**不能再扣 dock 高度**——输入区在文档流下方，
 * 不会压住任何一条消息。
 */
const THREAD_TOP = 131.8
const EXPANDED = {
  threadBottom: 641.6,
  threadViewportHeight: 509,
  expandedDockHeight: 197,
  currentDockHeight: 197,
}
const COLLAPSED = {
  threadBottom: 763.4,
  threadViewportHeight: 631,
  expandedDockHeight: 197,
  currentDockHeight: 76,
}

describe('error card reading state (document-flow composer)', () => {
  it('长错误卡贴底且完整可见、dock 在对话区下方 → 不收起', () => {
    // 440px 的卡整张落在 thread 视口内。旧实现会按「509 − 197 = 312px 阅读区」
    // 判定它放不下并误收起；输入区回到文档流后这种收起没有遮挡依据。
    expect(errorCardNeedsReadingDock({
      card: { top: 153.8, bottom: 593.8 },
      thread: { top: THREAD_TOP, bottom: EXPANDED.threadBottom },
      ...EXPANDED,
      cardHeight: 440,
    })).toBe(false)
  })

  it('反向：卡片真的放不下（高于对话区视口）→ 收起为单行', () => {
    expect(errorCardNeedsReadingDock({
      card: { top: -6.2, bottom: 593.8 },
      thread: { top: THREAD_TOP, bottom: EXPANDED.threadBottom },
      ...EXPANDED,
      cardHeight: 600,
    })).toBe(true)
  })

  it('收起态下保持收起：换算回展开态后仍放不下，不会来回振荡', () => {
    expect(errorCardNeedsReadingDock({
      card: { top: 115.4, bottom: 715.4 },
      thread: { top: THREAD_TOP, bottom: COLLAPSED.threadBottom },
      ...COLLAPSED,
      cardHeight: 600,
    })).toBe(true)
  })

  it('收起态下可以恢复：卡片在展开态视口里放得下 → 退出阅读态', () => {
    // 430px 的卡在收起态完整可见，但展开态视口（509px − 48px 预留）也能容纳，
    // 因此应恢复展开，而不是把阅读态挂住。
    expect(errorCardNeedsReadingDock({
      card: { top: 285.4, bottom: 715.4 },
      thread: { top: THREAD_TOP, bottom: COLLAPSED.threadBottom },
      ...COLLAPSED,
      cardHeight: 430,
    })).toBe(false)
  })

  it('阅读区只按 thread 自身高度计算，dock 高度不参与相减', () => {
    expect(expandedThreadViewportHeight({ ...EXPANDED })).toBe(509)
    // 收起态换算回展开态：631 − (197 − 76) = 510。
    expect(expandedThreadViewportHeight({ ...COLLAPSED })).toBe(510)
    expect(composerReclaimableHeight(197, 76)).toBe(121)
    expect(composerReclaimableHeight(76, 197)).toBe(0)
    expect(errorCardNeedsReadingDock({
      card: { top: 153.8, bottom: 593.8 },
      thread: { top: THREAD_TOP, bottom: EXPANDED.threadBottom },
      ...EXPANDED,
      // 刚好塞进 509px 视口（含 8px 呼吸）。
      cardHeight: 509 - ERROR_CARD_READING_GAP_PX,
    })).toBe(false)
  })

  it('dock 比视口还高时：阅读区钳到 0 不为负，长卡仍须收起', () => {
    // 旧浮层实现的「阅读区钳零」契约在文档流下的等价物：
    // 回收高度超过 thread 视口时，展开态视口高度不得为负。
    expect(composerReclaimableHeight(300, 0)).toBe(300)
    expect(expandedThreadViewportHeight({
      threadViewportHeight: 200,
      expandedDockHeight: 300,
      currentDockHeight: 0,
    })).toBe(0)
    expect(errorCardNeedsReadingDock({
      card: { top: 140, bottom: 740 },
      thread: { top: THREAD_TOP, bottom: 331.8 },
      threadViewportHeight: 200,
      expandedDockHeight: 300,
      currentDockHeight: 0,
      cardHeight: 600,
    })).toBe(true)
  })

  it('呼吸间距边界：卡片越过视口顶边时，卡高 + 8px 恰好等于视口不收起，超 1px 即收起', () => {
    // 卡片顶边在 thread 之上（不完整可见），判定走「卡高 + gap ≤ 展开态视口」预算分支。
    const thread = { top: THREAD_TOP, bottom: EXPANDED.threadBottom }
    expect(errorCardNeedsReadingDock({
      card: { top: 100, bottom: 601 },
      thread,
      ...EXPANDED,
      cardHeight: EXPANDED.threadViewportHeight - ERROR_CARD_READING_GAP_PX,
    })).toBe(false)
    expect(errorCardNeedsReadingDock({
      card: { top: 100, bottom: 602 },
      thread,
      ...EXPANDED,
      cardHeight: EXPANDED.threadViewportHeight - ERROR_CARD_READING_GAP_PX + 1,
    })).toBe(true)
  })
})
