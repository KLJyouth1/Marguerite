// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const rpc = vi.hoisted(() => ({
  calls: [] as Array<{ method: string; params?: Record<string, unknown> }>,
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    isConnected: true,
    waitForConnection: async () => true,
    supportsMethod: () => false,
    on: () => () => undefined,
    call: async (method: string, params?: Record<string, unknown>) => {
      rpc.calls.push({ method, params })
      switch (method) {
        case 'browser.status': return { available: true }
        case 'browser.control.get': return { ok: true, owner: 'agent' }
        case 'browser.open':
        case 'browser.navigate':
          return { sessionId: 'browser-1', url: String(params?.url ?? '') }
        case 'browser.screenshot': return { dataUrl: '' }
        case 'browser.close': return { ok: true }
        default: return { ok: true }
      }
    },
  }),
}))

import BrowserCdpPanel from './BrowserCdpPanel.vue'

const apps: App<Element>[] = []

async function settle() {
  for (let index = 0; index < 8; index += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  rpc.calls.length = 0
})

describe('BrowserCdpPanel navigation', () => {
  it('已有会话时提交新地址走 navigate，而不是再开一个浏览器会话', async () => {
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(BrowserCdpPanel, {
      scopeId: 'session-a',
      initialUrl: 'https://example.test/start',
      active: false,
    })
    app.use(i18n)
    apps.push(app)
    app.mount(host)
    await settle()
    expect(rpc.calls.filter(call => call.method === 'browser.open')).toHaveLength(1)

    const input = host.querySelector<HTMLInputElement>('.pd-browser__addr')!
    input.value = 'https://example.test/next'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()
    host.querySelector<HTMLButtonElement>('.pd-browser__btn')!.click()
    await settle()

    const navigates = rpc.calls.filter(call => call.method === 'browser.navigate')
    expect(navigates).toHaveLength(1)
    expect(navigates[0].params).toMatchObject({
      sessionId: 'browser-1',
      url: 'https://example.test/next',
    })
    expect(rpc.calls.filter(call => call.method === 'browser.open')).toHaveLength(1)
  })
})
