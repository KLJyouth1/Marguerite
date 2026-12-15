import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { SETTING_GROUPS } from '@/utils/settings/settingGroups'

// This file lives in src/components/settings; repository root is three levels up.
const root = resolve(__dirname, '../../..')
const locales = ['en', 'zh-Hans', 'ja', 'fr', 'de', 'es'] as const

function read(path: string): string {
  return readFileSync(resolve(root, path), 'utf8')
}

function keyExists(value: unknown, key: string): boolean {
  let current: unknown = value
  for (const part of key.split('.')) {
    if (current == null || typeof current !== 'object' || !(part in (current as Record<string, unknown>))) {
      return false
    }
    current = (current as Record<string, unknown>)[part]
  }
  return true
}

describe('settings search production wiring contract', () => {
  it('every indexed group has a real testid/name anchor in its declared panel', () => {
    for (const group of SETTING_GROUPS) {
      const source = read(`src/${group.source}`)
      const testIdAnchor = `data-testid="${group.testId}"`
      const nameAnchor = `name="${group.testId}"`
      // Capability cards derive both id and data-testid from their stable id:
      // `:id="\`capability-${capability.id}-trigger\`"`. Accept that explicit
      // template binding only when the indexed id is one of the card types.
      const dynamicCapabilityAnchor = group.testId.startsWith('capability-')
        && group.testId.endsWith('-trigger')
        && source.includes('`capability-${capability.id}-trigger`')
        && source.includes(`{ id: '${group.testId.slice('capability-'.length, -'-trigger'.length)}'`)
      expect(
        source.includes(testIdAnchor) || source.includes(nameAnchor) || dynamicCapabilityAnchor,
        `${group.id}: missing ${testIdAnchor} or ${nameAnchor} in ${group.source}`,
      ).toBe(true)
    }
  })

  it('every indexed title exists in all six locales', () => {
    for (const locale of locales) {
      const messages = JSON.parse(read(`src/locales/${locale}.json`)) as unknown
      for (const group of SETTING_GROUPS) {
        expect(keyExists(messages, group.titleKey), `${locale}: ${group.titleKey}`).toBe(true)
      }
      expect(keyExists(messages, 'settings.dialog.searchResults'), `${locale}: searchResults`).toBe(true)
      expect(keyExists(messages, 'settings.dialog.returnToSearchResults'), `${locale}: return`).toBe(true)
      expect(keyExists(messages, 'settings.sandbox.isolationState.verified'), `${locale}: verified`).toBe(true)
    }
  })

  it('search results are rendered by the real SettingsDialog, not only by a utility', () => {
    const dialog = read('src/components/settings/SettingsDialog.vue')
    expect(dialog).toContain('searchSettingGroups(')
    expect(dialog).toContain('@click="selectSearchResult(result)"')
    expect(dialog).toContain('parseSettingGroupHash(route.hash)')
    expect(dialog).toContain('focusSettingGroup(groupId)')
  })
})
