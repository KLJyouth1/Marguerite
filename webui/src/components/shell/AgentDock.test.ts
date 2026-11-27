// @vitest-environment happy-dom
//
// Agent Dock 只负责「在哪个工作台出现」和「展开/收起」；这里用桩面板验证接线，
// 真实会话、审批与 WS 过滤由 SideChatPanel / useSideChatSession 自己的用例覆盖。

import { afterEach, describe, expect, it } from 'vitest'
import { createApp, defineComponent, h, nextTick, type App } from 'vue'

import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import AgentDock from './AgentDock.vue'

const MAIN_KEY = 'agent:main:webchat:main'
const STORAGE_KEY = 'marguerite.agent-dock.open.v1'
const apps: App<Element>[] = []

const StubPanel = defineComponent({
  props: {
    mainSessionKey: { type: String, default: '' },
  },
  setup(props) {
    return () => h('div', {
      'data-testid': 'agent-dock-stub',
      'data-main-key': props.mainSessionKey,
    })
  },
})

function mount(mainSessionKey = MAIN_KEY): HTMLElement {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    setup: () => () => h(AgentDock, { mainSessionKey, panelComponent: StubPanel }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  return host
}

async function settle(): Promise<void> {
  await nextTick()
  await new Promise<void>(resolve => setTimeout(resolve, 0))
  await nextTick()
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  localStorage.removeItem(STORAGE_KEY)
})

describe('AgentDock', () => {
  it('starts collapsed and opens into the injected panel with the main session key', async () => {
    const host = mount()
    expect(host.querySelector('[data-testid="agent-dock-toggle"]')).not.toBeNull()
    expect(host.querySelector('[data-testid="agent-dock-panel"]')).toBeNull()

    host.querySelector<HTMLButtonElement>('[data-testid="agent-dock-toggle"]')?.click()
    await settle()

    const panel = host.querySelector('[data-testid="agent-dock-panel"]')
    expect(panel).not.toBeNull()
    expect(panel?.getAttribute('aria-label')).toBe('智能体对话')
    expect(host.querySelector('[data-testid="agent-dock-stub"]')?.getAttribute('data-main-key')).toBe(MAIN_KEY)
    expect(localStorage.getItem(STORAGE_KEY)).toBe('1')
  })

  it('closes from the header button and persists the collapsed state', async () => {
    const host = mount()
    host.querySelector<HTMLButtonElement>('[data-testid="agent-dock-toggle"]')?.click()
    await settle()

    host.querySelector<HTMLButtonElement>('[data-testid="agent-dock-close"]')?.click()
    await settle()

    expect(host.querySelector('[data-testid="agent-dock-panel"]')).toBeNull()
    expect(host.querySelector('[data-testid="agent-dock-toggle"]')).not.toBeNull()
    expect(localStorage.getItem(STORAGE_KEY)).toBe('0')
  })

  it('restores an open dock from localStorage and closes on Escape', async () => {
    localStorage.setItem(STORAGE_KEY, '1')
    const host = mount()
    expect(host.querySelector('[data-testid="agent-dock-panel"]')).not.toBeNull()

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await settle()

    expect(host.querySelector('[data-testid="agent-dock-panel"]')).toBeNull()
    expect(localStorage.getItem(STORAGE_KEY)).toBe('0')
  })

  it('keeps working when localStorage is unavailable', async () => {
    const original = Object.getOwnPropertyDescriptor(window, 'localStorage')
    Object.defineProperty(window, 'localStorage', {
      configurable: true,
      get() {
        throw new Error('blocked')
      },
    })
    try {
      const host = mount()
      host.querySelector<HTMLButtonElement>('[data-testid="agent-dock-toggle"]')?.click()
      await settle()
      expect(host.querySelector('[data-testid="agent-dock-panel"]')).not.toBeNull()
    } finally {
      if (original) Object.defineProperty(window, 'localStorage', original)
    }
  })
})