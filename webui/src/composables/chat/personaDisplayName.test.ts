import { describe, expect, it } from 'vitest'
import {
  containsCJK,
  isChineseLocale,
  personaDescription,
  personaName,
} from './personaDisplayName'

const MAIN = {
  agentId: 'main',
  name: '严工 · 高级开发工程师',
  description: '学霸型高级工程师：先盘点工具再动手',
}
const EXPERT = { agentId: 'code-engineer', name: '代码工程师', description: '编写与调试代码' }
const CUSTOM = { agentId: 'reviewer', name: 'Code Reviewer', description: 'Reviews pull requests' }

describe('personaName', () => {
  it('keeps the stored name under every Chinese locale', () => {
    for (const locale of ['zh', 'zh-Hans', 'zh-Hant', 'zh-CN']) {
      expect(personaName(MAIN, locale)).toEqual({ kind: 'raw', value: MAIN.name })
      expect(personaName(EXPERT, locale)).toEqual({ kind: 'raw', value: EXPERT.name })
    }
  })

  it('uses the registered translation for the built-in main agent in other locales', () => {
    for (const locale of ['en', 'ja', 'fr', 'de', 'es']) {
      expect(personaName(MAIN, locale)).toEqual({ kind: 'main-name' })
    }
  })

  it('falls back to the agent id for a Chinese-named expert in other locales', () => {
    expect(personaName(EXPERT, 'en')).toEqual({ kind: 'fallback-name', id: 'code-engineer' })
  })

  it('leaves a Latin-script name alone whatever the locale', () => {
    expect(personaName(CUSTOM, 'en')).toEqual({ kind: 'raw', value: 'Code Reviewer' })
    expect(personaName(CUSTOM, 'zh-Hans')).toEqual({ kind: 'raw', value: 'Code Reviewer' })
  })
})

describe('personaDescription', () => {
  it('shows the stored description under Chinese locales', () => {
    expect(personaDescription(MAIN, 'zh-Hans')).toEqual({ kind: 'raw', value: MAIN.description })
    expect(personaDescription(EXPERT, 'zh-Hans')).toEqual({ kind: 'raw', value: EXPERT.description })
  })

  it('uses the translated description for the main agent and hides it for other experts', () => {
    expect(personaDescription(MAIN, 'en')).toEqual({ kind: 'main-description' })
    expect(personaDescription(EXPERT, 'en')).toEqual({ kind: 'hidden' })
  })

  it('hides an empty description and keeps a Latin-script one', () => {
    expect(personaDescription({ agentId: 'x', name: 'x', description: '  ' }, 'en')).toEqual({ kind: 'hidden' })
    expect(personaDescription(CUSTOM, 'ja')).toEqual({ kind: 'raw', value: CUSTOM.description })
  })
})

describe('locale and script helpers', () => {
  it('recognises the Chinese locales only', () => {
    expect(isChineseLocale('zh')).toBe(true)
    expect(isChineseLocale('zh-Hans')).toBe(true)
    expect(isChineseLocale('ZH-Hant')).toBe(true)
    expect(isChineseLocale('ja')).toBe(false)
    expect(isChineseLocale('en-US')).toBe(false)
  })

  it('detects CJK characters', () => {
    expect(containsCJK('严工')).toBe(true)
    expect(containsCJK('Code 工程师')).toBe(true)
    expect(containsCJK('Code Reviewer')).toBe(false)
    expect(containsCJK('')).toBe(false)
  })
})
