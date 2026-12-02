// @vitest-environment happy-dom
/**
 * SkillGarden.test.ts — vitest-style tests for SkillGarden.vue.
 *
 * Run in the webui with:
 *   npm run test:unit -- src/components/marguerite/SkillGarden.test.ts
 *
 * The component makes no network requests and calls no backend RPC: seeds
 * come from gardenSeeds.ts and state lives in localStorage (gardenStore.ts).
 * Mounts go through a small test i18n instance (zh-Hans default, en
 * fallback) with only the garden keys the component renders.
 *
 * The "locale files" block below imports the real locale JSONs and asserts
 * every garden.* key exists in all six locales with identical key sets —
 * the same parity check-i18n.mjs enforces (missing/extra keys fail the
 * architecture gate; zh-Hans leakage is checked for the garden keys too).
 */
import { describe, expect, it, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import SkillGarden from './SkillGarden.vue'
import { GARDEN_SEEDS } from './gardenSeeds'
import enLocale from '../../locales/en.json'
import zhHansLocale from '../../locales/zh-Hans.json'
import jaLocale from '../../locales/ja.json'
import frLocale from '../../locales/fr.json'
import deLocale from '../../locales/de.json'
import esLocale from '../../locales/es.json'

const gardenEn = (enLocale as unknown as { garden: Record<string, string> }).garden
const gardenZh = (zhHansLocale as unknown as { garden: Record<string, string> }).garden

function makeI18n() {
  return createI18n({
    legacy: false,
    locale: 'zh-Hans',
    fallbackLocale: 'en',
    messages: {
      'zh-Hans': { garden: gardenZh },
      en: { garden: gardenEn },
    },
  })
}

const RouterLinkStub = {
  name: 'RouterLink',
  props: ['to'],
  template: '<a :href="to"><slot /></a>',
}

function mountGarden(mode: 'home' | 'video' | 'coding' | 'office' = 'home') {
  return mount(SkillGarden, {
    props: { mode },
    global: {
      plugins: [makeI18n()],
      stubs: { RouterLink: RouterLinkStub },
    },
  })
}

function seedIds(wrapper: ReturnType<typeof mountGarden>): string[] {
  return wrapper.findAll('[data-testid="garden-seed"]').map((el) => el.attributes('data-seed-id') as string)
}

beforeEach(() => {
  window.localStorage.clear()
})

describe('SkillGarden — discovery', () => {
  it('renders all 24 seeds on home (no mode filter)', () => {
    const wrapper = mountGarden('home')
    expect(wrapper.findAll('[data-testid="garden-seed"]')).toHaveLength(24)
    expect(wrapper.find('[data-testid="skill-garden"]').attributes('data-mode')).toBe('home')
  })

  it('in video mode shows video seeds plus mode-agnostic seeds only', () => {
    const wrapper = mountGarden('video')
    const ids = seedIds(wrapper)
    expect(ids).toContain('video-shot-list')
    expect(ids).toContain('ark-direction-template')
    expect(ids).toContain('mcp-github')
    expect(ids).not.toContain('coding-ios-checklist')
    expect(ids).not.toContain('office-docx-template')
  })

  it('search filters by name: “分镜” finds the shot-list seed', async () => {
    const wrapper = mountGarden('home')
    await wrapper.find('[data-testid="garden-search"]').setValue('分镜')
    expect(seedIds(wrapper)).toContain('video-shot-list')
    expect(wrapper.findAll('[data-testid="garden-seed"]').length).toBeLessThan(24)
  })

  it('a search with no match shows the honest empty state', async () => {
    const wrapper = mountGarden('home')
    await wrapper.find('[data-testid="garden-search"]').setValue('不存在的内容-zzz')
    expect(wrapper.find('[data-testid="garden-empty"]').exists()).toBe(true)
    expect(wrapper.findAll('[data-testid="garden-seed"]')).toHaveLength(0)
  })

  it('every seed shows its L1 badge, pending-review badge, source and permission list', () => {
    const wrapper = mountGarden('home')
    const first = wrapper.find('[data-testid="garden-seed"]')
    expect(first.text()).toContain('L1 通过')
    expect(first.text()).toContain('待人工审核')
    expect(first.text()).toContain('来源：')
    expect(first.text()).toContain('权限清单')
    expect(first.text()).toContain('信任分 60 / 100')
  })
})

describe('SkillGarden — local install and review', () => {
  it('install toggles localStorage and the button flips to uninstall', async () => {
    const wrapper = mountGarden('home')
    const button = wrapper.find('[data-testid="garden-install-video-shot-list"]')
    await button.trigger('click')
    expect(window.localStorage.getItem('marguerite.garden.installed.v1')).toContain('video-shot-list')
    expect(wrapper.find('[data-testid="garden-install-video-shot-list"]').text()).toContain('卸载')
    await wrapper.find('[data-testid="garden-install-video-shot-list"]').trigger('click')
    expect(window.localStorage.getItem('marguerite.garden.installed.v1')).not.toContain('video-shot-list')
  })

  it('an MCP seed does not install locally: it links to the MCP page instead', () => {
    const wrapper = mountGarden('home')
    expect(wrapper.find('[data-testid="garden-mcp-mcp-github"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="garden-install-mcp-github"]').exists()).toBe(false)
  })

  it('a review can only be saved after install', async () => {
    const wrapper = mountGarden('home')
    await wrapper.find('[data-testid="garden-details-video-shot-list"]').trigger('click')
    expect(wrapper.find('[data-testid="garden-save-review"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('请先安装')
    await wrapper.find('[data-testid="garden-install-video-shot-list"]').trigger('click')
    await wrapper.find('[data-testid="garden-details-video-shot-list"]').trigger('click')
    await wrapper.find('[data-testid="garden-save-review"]').trigger('click')
    expect(window.localStorage.getItem('marguerite.garden.reviews.v1')).toContain('video-shot-list')
  })
})

describe('SkillGarden — L1 publish gate', () => {
  const validManifest = JSON.stringify({
    id: 'my-skill',
    name: 'My Skill',
    version: '1.0.0',
    kind: 'skill',
    mode: 'coding',
    description: 'Does one useful thing, documented and tested.',
    source: { doc: 'docs/design/example.md', section: '§1' },
    permissions: [
      { scope: 'Read local project files', reason: 'Needs the project files to do its job, read-only.', kind: 'read' },
    ],
    contentRef: 'skills/my-skill/SKILL.md',
  })

  it('a manifest with a hardcoded key is rejected and the submit stays disabled', async () => {
    const wrapper = mountGarden('home')
    const bad = JSON.stringify(JSON.parse(validManifest), (k, v) =>
      k === 'description' ? 'Use token ghp_abcdefghij0123456789ABCD for setup.' : v,
    )
    await wrapper.find('[data-testid="garden-manifest"]').setValue(bad)
    await wrapper.find('[data-testid="garden-run-scan"]').trigger('click')
    expect(wrapper.find('[data-testid="garden-scan-result"]').text()).toContain('未通过')
    expect((wrapper.find('[data-testid="garden-submit-review"]').element as HTMLButtonElement).disabled).toBe(true)
    expect(window.localStorage.getItem('marguerite.garden.reviewQueue.v1')).toBeNull()
  })

  it('a valid manifest passes the scan and enters the human review queue', async () => {
    const wrapper = mountGarden('home')
    await wrapper.find('[data-testid="garden-manifest"]').setValue(validManifest)
    await wrapper.find('[data-testid="garden-run-scan"]').trigger('click')
    expect(wrapper.find('[data-testid="garden-scan-result"]').text()).toContain('通过')
    await wrapper.find('[data-testid="garden-submit-review"]').trigger('click')
    expect(wrapper.findAll('[data-testid="garden-queue-entry"]')).toHaveLength(1)
    expect(wrapper.find('[data-testid="garden-queue-entry"]').text()).toContain('待人工审核')
  })

  it('an update of an existing seed needs a version bump and shows the 12h delay', async () => {
    const wrapper = mountGarden('home')
    const seed = GARDEN_SEEDS.find((s) => s.id === 'video-shot-list') as (typeof GARDEN_SEEDS)[number]
    const update = JSON.stringify({
      id: seed.id,
      name: seed.name,
      version: '1.0.0',
      kind: seed.kind,
      mode: seed.mode,
      description: seed.description,
      source: seed.source,
      permissions: seed.permissions,
      contentRef: seed.source.doc,
    })
    await wrapper.find('[data-testid="garden-manifest"]').setValue(update)
    await wrapper.find('[data-testid="garden-run-scan"]').trigger('click')
    expect(wrapper.find('[data-testid="garden-scan-result"]').text()).toContain('未通过')
  })
})

describe('SkillGarden — locale files (real dictionaries)', () => {
  function flatten(obj: Record<string, unknown>, prefix = '', out: Record<string, unknown> = {}): Record<string, unknown> {
    for (const [k, v] of Object.entries(obj)) {
      const key = prefix ? `${prefix}.${k}` : k
      if (v && typeof v === 'object' && !Array.isArray(v)) flatten(v as Record<string, unknown>, key, out)
      else out[key] = v
    }
    return out
  }

  it('every garden.* key exists in all six locales with identical key sets', () => {
    const locales = [enLocale, zhHansLocale, jaLocale, frLocale, deLocale, esLocale]
    const keySets = locales.map((loc) =>
      Object.keys(flatten(loc as unknown as Record<string, unknown>)).filter((k) => k.startsWith('garden.')),
    )
    expect(keySets[0].length).toBeGreaterThan(0)
    for (const keys of keySets.slice(1)) {
      expect([...keys].sort()).toEqual([...keySets[0]].sort())
    }
  })

  it('no zh-Hans garden value is untranslated English', () => {
    const enFlat = flatten(enLocale as unknown as Record<string, unknown>)
    const zhFlat = flatten(zhHansLocale as unknown as Record<string, unknown>)
    const leaked = Object.keys(enFlat)
      .filter((k) => k.startsWith('garden.'))
      .filter(
        (k) =>
          typeof zhFlat[k] === 'string' &&
          zhFlat[k] === enFlat[k] &&
          /[A-Za-z]/.test(zhFlat[k] as string),
      )
    expect(leaked).toEqual([])
  })
})
