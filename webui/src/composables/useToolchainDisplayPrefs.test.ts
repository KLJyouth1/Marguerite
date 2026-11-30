/**
 * useToolchainDisplayPrefs.test.ts — iOS 卡片显示偏好的解析与持久化。
 *
 * 锁定的规则：
 * - 默认显示 iOS 卡片（`showIosCard: true`）；
 * - 存储缺失 / 非法 JSON / 结构不对 / `showIosCard` 不是 boolean 时，
 *   一律回退默认显示，绝不因偏好损坏而丢卡片；
 * - 写偏好后重新读取仍保持；存储抛错时不抛错、回退默认。
 *
 * Run from the webui: `npm run test:unit -- useToolchainDisplayPrefs`
 */
import { describe, expect, it } from 'vitest'
import {
  DEFAULT_TOOLCHAIN_DISPLAY_PREFS,
  TOOLCHAIN_DISPLAY_PREFS_KEY,
  parseToolchainDisplayPrefs,
  readToolchainDisplayPrefs,
  useToolchainDisplayPrefs,
  writeToolchainDisplayPrefs,
} from './useToolchainDisplayPrefs'
import type { ToolchainDisplayPrefsStorage } from './useToolchainDisplayPrefs'

function fakeStorage(initial: Record<string, string> = {}): ToolchainDisplayPrefsStorage & {
  data: Record<string, string>
} {
  const data = { ...initial }
  return {
    data,
    getItem: (key: string) => (key in data ? data[key]! : null),
    setItem: (key: string, value: string) => {
      data[key] = value
    },
  }
}

describe('parseToolchainDisplayPrefs — invalid values fall back to shown', () => {
  it('defaults when nothing is stored', () => {
    expect(parseToolchainDisplayPrefs(null)).toEqual({ showIosCard: true })
    expect(DEFAULT_TOOLCHAIN_DISPLAY_PREFS).toEqual({ showIosCard: true })
  })

  it('accepts a well-formed stored preference', () => {
    expect(parseToolchainDisplayPrefs('{"showIosCard":false}')).toEqual({ showIosCard: false })
    expect(parseToolchainDisplayPrefs('{"showIosCard":true}')).toEqual({ showIosCard: true })
  })

  it('falls back to shown for malformed or wrong-typed values', () => {
    for (const bad of [
      'not-json{',
      '{"showIosCard":',
      '[]',
      '"showIosCard"',
      'true',
      '{"showIosCard":"yes"}',
      '{"showIosCard":1}',
      '{"showIosCard":null}',
      '{"other":false}',
      '{}',
    ]) {
      expect(parseToolchainDisplayPrefs(bad)).toEqual({ showIosCard: true })
    }
  })
})

describe('read/writeToolchainDisplayPrefs — persistence round-trip', () => {
  it('writes under the versioned marguerite.* key and reads it back', () => {
    expect(TOOLCHAIN_DISPLAY_PREFS_KEY).toBe('marguerite.toolchain.display.v1')
    const storage = fakeStorage()
    writeToolchainDisplayPrefs({ showIosCard: false }, storage)
    expect(storage.data[TOOLCHAIN_DISPLAY_PREFS_KEY]).toBe('{"showIosCard":false}')
    expect(readToolchainDisplayPrefs(storage)).toEqual({ showIosCard: false })
  })

  it('reads the default when storage is missing or throws', () => {
    expect(readToolchainDisplayPrefs(null)).toEqual({ showIosCard: true })
    const throwing: ToolchainDisplayPrefsStorage = {
      getItem: () => {
        throw new Error('denied')
      },
      setItem: () => {
        throw new Error('denied')
      },
    }
    expect(readToolchainDisplayPrefs(throwing)).toEqual({ showIosCard: true })
    expect(() => writeToolchainDisplayPrefs({ showIosCard: false }, throwing)).not.toThrow()
  })
})

describe('useToolchainDisplayPrefs — reactive toggle', () => {
  it('hydrates from storage and persists set/toggle', () => {
    const storage = fakeStorage({ [TOOLCHAIN_DISPLAY_PREFS_KEY]: '{"showIosCard":false}' })
    const prefs = useToolchainDisplayPrefs(storage)
    expect(prefs.showIosCard.value).toBe(false)
    prefs.setShowIosCard(true)
    expect(prefs.showIosCard.value).toBe(true)
    expect(storage.data[TOOLCHAIN_DISPLAY_PREFS_KEY]).toBe('{"showIosCard":true}')
    prefs.toggleIosCard()
    expect(prefs.showIosCard.value).toBe(false)
    expect(storage.data[TOOLCHAIN_DISPLAY_PREFS_KEY]).toBe('{"showIosCard":false}')
  })

  it('defaults to shown with empty storage', () => {
    const prefs = useToolchainDisplayPrefs(fakeStorage())
    expect(prefs.showIosCard.value).toBe(true)
  })
})
