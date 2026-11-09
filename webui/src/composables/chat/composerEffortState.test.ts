// @vitest-environment happy-dom
// 思考档的「来源」必须可区分：用户显式选择 / 系统归一化 / 旧数据迁移 / 从未设置。
//
// 回归背景：旧实现用一个布尔 `effortManual`：
//   · 只要 localStorage 有旧 effort 键就置 true；
//   · 能力归一化 off→lowest 时也会写这个键；
//   · 服务端回读又会置 true。
// 结果 Long/Code 自动升 deep 被静默永久关闭，而 UI 上完全看不出来。
import { describe, expect, it } from 'vitest'
import {
  COMPOSER_EFFORT_KEY,
  COMPOSER_EFFORT_ORIGIN_KEY,
  LEGACY_COMPOSER_THINKING_KEY,
  isManualEffortOrigin,
  readComposerEffortState,
} from './composerEffortState'

function fakeStorage(seed: Record<string, string> = {}) {
  const map = new Map(Object.entries(seed))
  return {
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => {
      map.set(key, value)
    },
    removeItem: (key: string) => {
      map.delete(key)
    },
    dump: () => Object.fromEntries(map),
  }
}

describe('composer effort provenance', () => {
  it('(a) 旧 effort 键残留 → legacy 迁移，不再算用户手动，自动升档可继续生效', () => {
    const storage = fakeStorage({ [COMPOSER_EFFORT_KEY]: 'normal' })

    const state = readComposerEffortState(storage)

    expect(state.level).toBe('normal')
    expect(state.origin).toBe('legacy')
    expect(state.migrated).toBe(true)
    // 这是关键：迁移后不能默认当成「用户手动」，否则 Long/Code 永远升不了 deep。
    expect(isManualEffortOrigin(state.origin)).toBe(false)
    expect(storage.dump()[COMPOSER_EFFORT_ORIGIN_KEY]).toBe('legacy')
  })

  it('(a2) 旧 thinking=true 键 → legacy 迁移为 deep，同样不锁死自动升档', () => {
    const storage = fakeStorage({ [LEGACY_COMPOSER_THINKING_KEY]: 'true' })

    const state = readComposerEffortState(storage)

    expect(state.level).toBe('deep')
    expect(state.origin).toBe('legacy')
    expect(isManualEffortOrigin(state.origin)).toBe(false)
    // 迁移后旧键不再参与判定，避免下次又被当成「手动」。
    expect(storage.dump()[LEGACY_COMPOSER_THINKING_KEY]).toBeUndefined()
  })

  it('(b) 用户显式选择 → user，自动升档不得覆盖手动值', () => {
    // 只有显式用户操作才允许钉死档位；其余来源一律允许自动升档。
    expect(isManualEffortOrigin('user')).toBe(true)
    for (const origin of ['normalized', 'legacy', 'unset'] as const) {
      expect(isManualEffortOrigin(origin)).toBe(false)
    }
  })

  it('(b2) 已带 user 来源标记：刷新后仍是 user，不被迁移改写', () => {
    const storage = fakeStorage({
      [COMPOSER_EFFORT_KEY]: 'max',
      [COMPOSER_EFFORT_ORIGIN_KEY]: 'user',
    })

    const state = readComposerEffortState(storage)

    expect(state.level).toBe('max')
    expect(state.origin).toBe('user')
    expect(state.migrated).toBe(false)
    expect(isManualEffortOrigin(state.origin)).toBe(true)
  })

  it('(c) 全新用户：unset + 默认 normal，自动升档默认可用', () => {
    const state = readComposerEffortState(fakeStorage())

    expect(state.level).toBe('normal')
    expect(state.origin).toBe('unset')
    expect(state.migrated).toBe(false)
    expect(isManualEffortOrigin(state.origin)).toBe(false)
  })

  it('迁移只发生一次：第二次读取直接采用已写入的来源标记', () => {
    const storage = fakeStorage({ [COMPOSER_EFFORT_KEY]: 'deep' })

    readComposerEffortState(storage)
    const second = readComposerEffortState(storage)

    expect(second.origin).toBe('legacy')
    expect(second.migrated).toBe(false)
  })
})
