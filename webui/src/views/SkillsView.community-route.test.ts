import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

const source = readFileSync(new URL('./SkillsView.vue', import.meta.url), 'utf8')

describe('SkillsView community deep link', () => {
  it('opens the existing community tab for composer exploration links', () => {
    expect(source).toContain("useRoute()")
    expect(source).toContain("route?.query?.tab === 'community'")
    expect(source).toContain("activeTab.value = 'community'")
  })
})
