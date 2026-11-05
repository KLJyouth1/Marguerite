// @vitest-environment happy-dom
/**
 * 首启门控契约（2026-11-02 收口）：
 *   1. 首次启动且无任何使用痕迹 → 播 splash；
 *   2. 播过之后（持久标记）→ 直接进工作区，不再播；
 *   3. 老用户（已有 last-route，但没有新标记）→ 补标记并直接进工作区；
 *   4. 同一 boot 的「splash 已播」是模块级状态，随页面加载重置。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import {
  BOOT_ORCHESTRA_SEEN_KEY,
  BOOT_SPLASH_SEEN_KEY,
  hasSeenSplash,
  markSplashRanThisBoot,
  markSplashSeen,
  resolveBootGate,
  splashRanThisBoot,
} from './bootSequence'

beforeEach(() => {
  localStorage.clear()
})

describe('resolveBootGate', () => {
  it('首次启动且无 last-route → splash，且不提前写 seen', () => {
    expect(resolveBootGate(false)).toBe('splash')
    expect(hasSeenSplash()).toBe(false)
  })

  it('已看过 splash → workspace（首启只出现一次）', () => {
    markSplashSeen()
    expect(resolveBootGate(false)).toBe('workspace')
  })

  it('老用户（有 last-route）→ workspace，并补齐 splash / orchestra 标记', () => {
    expect(resolveBootGate(true)).toBe('workspace')
    expect(localStorage.getItem(BOOT_SPLASH_SEEN_KEY)).toBe('1')
    expect(localStorage.getItem(BOOT_ORCHESTRA_SEEN_KEY)).toBe('1')
  })
})

describe('per-boot splash 标记', () => {
  it('默认未播；标记后本 boot 内为已播', () => {
    expect(splashRanThisBoot()).toBe(false)
    markSplashRanThisBoot()
    expect(splashRanThisBoot()).toBe(true)
  })
})
