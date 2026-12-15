import { describe, expect, it } from 'vitest'
import {
  parseSettingGroupHash,
  searchSettingGroups,
  SETTING_GROUPS,
  settingGroupHash,
} from './settingGroups'

const sections = [
  { id: 'provider', label: 'Model Service' },
  { id: 'memory', label: 'Memory & Profile' },
  { id: 'devices', label: 'Devices' },
  { id: 'sandbox', label: 'Sandbox' },
  { id: 'behavior', label: 'Behavior' },
  { id: 'advanced', label: 'Advanced' },
  { id: 'localUsage', label: 'Local Usage' },
  { id: 'doctor', label: 'Doctor' },
  { id: 'appearance', label: 'Appearance' },
  { id: 'capabilities', label: 'Capabilities' },
]

const titles: Record<string, string> = {
  'model-service': 'Model Service',
  'knowledge-base': 'Knowledge base',
  devices: 'Phone pairing',
  notifications: 'Turn-ended desktop notification',
  'storage-maintenance': 'Data maintenance',
  'local-usage': 'Local usage',
  diagnostics: 'Doctor',
  'sandbox-runtimes': 'Runtime and isolation',
  appearance: 'Appearance',
  'multimodal-capabilities': 'Multimodal capabilities',
}

function search(query: string) {
  return searchSettingGroups(query, titles, sections)
}

describe('settings in-panel group search', () => {
  it('finds real destinations by user language and returns stable section/group coordinates', () => {
    expect(search('notification')).toContainEqual(expect.objectContaining({
      section: 'behavior', groupId: 'notifications', key: 'group:notifications',
    }))
    expect(search('knowledge')).toContainEqual(expect.objectContaining({
      section: 'memory', groupId: 'knowledge-base',
    }))
    expect(search('pairing')).toContainEqual(expect.objectContaining({
      section: 'devices', groupId: 'devices',
    }))
    expect(search('存储')).toContainEqual(expect.objectContaining({
      section: 'advanced', groupId: 'storage-maintenance',
    }))
    expect(search('token cost')).toContainEqual(expect.objectContaining({
      section: 'localUsage', groupId: 'local-usage',
    }))
  })

  it('requires every registered group to belong to a real section and have a non-empty title key', () => {
    const ids = new Set<string>()
    for (const group of SETTING_GROUPS) {
      expect(ids.has(group.id), `duplicate group ${group.id}`).toBe(false)
      ids.add(group.id)
      expect(sections.some(section => section.id === group.section)
        || group.section === 'privacy').toBe(true)
      expect(group.titleKey.length).toBeGreaterThan(0)
    }
  })

  it('does not turn an empty query into navigation and treats all terms as required', () => {
    expect(search('   ')).toEqual([])
    expect(search('notification storage')).toEqual([])
    expect(search('definitely-not-a-setting')).toEqual([])
  })

  it('builds and parses only group deep links without adding a route', () => {
    expect(settingGroupHash('knowledge-base')).toBe('#group-knowledge-base')
    expect(parseSettingGroupHash('#group-knowledge-base')).toBe('knowledge-base')
    expect(parseSettingGroupHash('group-storage-maintenance')).toBe('storage-maintenance')
    expect(parseSettingGroupHash('#provider-openai')).toBeNull()
    expect(parseSettingGroupHash('#group-')).toBeNull()
  })
})
