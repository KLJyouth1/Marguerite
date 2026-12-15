// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { mount, type DOMWrapper, type VueWrapper } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

import i18n from '@/i18n'
import WorkspaceModeRail from './WorkspaceModeRail.vue'
import WorkspaceModeSwitcher from './WorkspaceModeSwitcher.vue'
import {
  getGroupedNavigation,
  getWorkNavigationSection,
} from '@/router/nav'
import {
  useWorkspaceModeStore,
  WORKSPACE_MODES,
  type WorkspaceModeId,
} from '@/stores/workspaceMode'

const routerMocks = vi.hoisted(() => ({ push: vi.fn() }))

vi.mock('vue-router', () => ({
  useRoute: () => ({ path: '/sessions' }),
  useRouter: () => ({ push: routerMocks.push }),
}))

let wrappers: VueWrapper[] = []

beforeEach(() => {
  localStorage.clear()
  routerMocks.push.mockReset()
})

afterEach(() => {
  for (const wrapper of wrappers) wrapper.unmount()
  wrappers = []
  document.body.innerHTML = ''
  localStorage.clear()
})

async function mountRail(mode: WorkspaceModeId, showAll = false) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const store = useWorkspaceModeStore()
  store.setMode(mode)
  const wrapper = mount(WorkspaceModeRail, {
    props: { showAll },
    attachTo: document.body,
    global: { plugins: [pinia, i18n] },
  })
  wrappers.push(wrapper)
  await nextTick()
  return wrapper
}

function primaryPaths(wrapper: VueWrapper): string[] {
  const nav = wrapper.findAll('.workspace-rail__nav')[0]
  return nav
    ?.findAll('button[data-workspace-item]')
    .map((button: DOMWrapper<Element>) => button.attributes('data-workspace-item')!) ?? []
}

function toolPaths(wrapper: VueWrapper): string[] {
  return wrapper.findAll('button[data-tools-path]')
    .map(button => button.attributes('data-tools-path')!)
}

describe('WorkspaceModeRail first-screen destinations', () => {
  it.each(WORKSPACE_MODES.map(mode => mode.id))(
    '%s exposes three routes plus exactly one CTA/New task, with settings counted separately',
    async (mode) => {
      const wrapper = await mountRail(mode)
      const ctaCount = wrapper.findAll('.workspace-rail__cta').length
      const routes = primaryPaths(wrapper)

      // 首屏目的地：3 条路由 + 1 个 CTA/New task = 4；App footer 设置 = 第 5 个。
      // “全部工具”展开按钮、模式 tab、折叠/账户/窗口工具不在这一目的地计数内。
      const landing = {
        video: '/studio',
        office: '/task',
        coding: '/editor',
        home: '/modes',
      }[mode]
      expect(routes).toEqual([landing, '/sessions', '/artifacts'])
      expect(routes).toHaveLength(3)
      expect(ctaCount).toBe(1)
      expect(routes.length + ctaCount + 1).toBe(5)
      expect(wrapper.findAll('.workspace-rail__nav')).toHaveLength(1)
      expect(wrapper.find('.workspace-rail__nav[aria-label="Create"]').exists()).toBe(false)
    },
  )

  it('renders exactly four independent mode tabs', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const wrapper = mount(WorkspaceModeSwitcher, {
      global: { plugins: [pinia, i18n] },
    })
    wrappers.push(wrapper)
    expect(wrapper.findAll('[role="tab"]')).toHaveLength(4)
  })
})

describe('WorkspaceModeRail expanded tool index', () => {
  it.each(WORKSPACE_MODES.map(mode => mode.id))(
    '%s restores Work flat items and all five groups without duplicate paths',
    async (mode) => {
      const wrapper = await mountRail(mode, true)
      const observeToggle = wrapper.find('[data-testid="workspace-observe-toggle"]')
      if (observeToggle.exists()) {
        await observeToggle.trigger('click')
        await nextTick()
      }
      const pinned = new Set(primaryPaths(wrapper))
      const tools = toolPaths(wrapper)
      const grouped = getGroupedNavigation()

      expect(wrapper.findAll('section[data-tools-group]').map(section =>
        section.attributes('data-tools-group'),
      )).toEqual(['Work', 'Operate', 'Observe', 'Settings', 'Extras'])

      const expected = new Set<string>()
      for (const item of getWorkNavigationSection()) expected.add(item.path)
      for (const group of grouped) for (const item of group.items) expected.add(item.path)
      for (const path of pinned) expected.delete(path)

      expect(new Set(tools).size).toBe(tools.length)
      expect(tools.filter(path => pinned.has(path))).toEqual([])
      expect(new Set(tools)).toEqual(expected)
      expect(tools).toEqual(expect.arrayContaining(['/skills', '/cron', '/usage', '/market', '/pet']))
      if (!pinned.has('/task')) expect(tools).toContain('/task')
    },
  )

  it('converges the Observe group behind the /deck hub toggle', async () => {
    const wrapper = await mountRail('office', true)
    const observeSection = wrapper.find('section[data-tools-group="Observe"]')
    expect(observeSection.exists()).toBe(true)

    // 默认只露出聚合宿主 /deck，其余观测页收进开关。
    const collapsed = observeSection.findAll('button[data-tools-path]')
      .map(button => button.attributes('data-tools-path'))
    expect(collapsed).toEqual(['/deck'])
    const toggle = observeSection.find('[data-testid="workspace-observe-toggle"]')
    expect(toggle.exists()).toBe(true)
    expect(toggle.attributes('aria-expanded')).toBe('false')

    await toggle.trigger('click')
    await nextTick()
    const expanded = observeSection.findAll('button[data-tools-path]')
      .map(button => button.attributes('data-tools-path'))
    expect(expanded[0]).toBe('/deck')
    expect(expanded).toEqual(expect.arrayContaining(['/logs', '/engine', '/team-board']))
    expect(new Set(expanded).size).toBe(expanded.length)
    expect(toggle.attributes('aria-expanded')).toBe('true')
  })

  it('navigates from a restored Work item', async () => {
    const wrapper = await mountRail('office', true)
    const skills = wrapper.find('button[data-tools-path="/skills"]')
    expect(skills.exists()).toBe(true)
    await skills.trigger('click')
    expect(routerMocks.push).toHaveBeenCalledWith('/skills')
    expect(wrapper.emitted('navigate')).toHaveLength(1)
  })
})
