// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => reactive({
      call,
      isConnected: true,
      waitForConnection: vi.fn(async () => undefined),
    }),
  }
})

import BrowserCockpitView from './BrowserCockpitView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

async function mountView(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(BrowserCockpitView)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

function clickButton(el: HTMLElement, label: string): void {
  const button = [...el.querySelectorAll('button')]
    .find(candidate => candidate.textContent?.trim() === label)
  if (!button) throw new Error(`button not found: ${label}`)
  button.click()
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  window.history.replaceState({}, '', '/')
  vi.clearAllMocks()
})

describe('BrowserCockpitView initial target', () => {
  it('does not fake an example.com default and shows the manual-input hint', async () => {
    h.call.mockImplementation(async (method: string) => {
      if (method === 'browser.status') return { available: true }
      return {}
    })
    const el = await mountView()

    expect(el.querySelector<HTMLInputElement>('.cockpit-url')?.value).toBe('')
    const hint = el.querySelector('.cockpit-hint')
    expect(hint).not.toBeNull()
    expect(hint!.textContent?.trim().length).toBeGreaterThan(0)
  })

  it('prefills the target from the route query', async () => {
    window.history.replaceState({}, '', '/browser-cockpit?url=https%3A%2F%2Flocal.test%2Fpreview')
    h.call.mockImplementation(async (method: string) => {
      if (method === 'browser.status') return { available: true }
      return {}
    })
    const el = await mountView()

    expect(el.querySelector<HTMLInputElement>('.cockpit-url')?.value).toBe('https://local.test/preview')
    expect(el.querySelector('.cockpit-hint')).toBeNull()
  })
})

describe('BrowserCockpitView transport failures', () => {
  it('browser.open reject：错误可见并恢复 busy', async () => {
    h.call.mockImplementation(async (method: string) => {
      if (method === 'browser.status') return { available: true }
      if (method === 'browser.open') throw new Error('CDP unavailable')
      return {}
    })
    const el = await mountView()
    clickButton(el, i18n.global.t('cockpit.open'))
    await flush()

    expect(el.querySelector('.cockpit-error')?.textContent).toContain('CDP unavailable')
    const open = [...el.querySelectorAll('button')]
      .find(candidate => candidate.textContent?.trim() === i18n.global.t('cockpit.open'))
    expect(open?.disabled).toBe(false)
  })

  it('browser.close reject：保留会话与关闭入口，不伪装已关闭', async () => {
    h.call.mockImplementation(async (method: string) => {
      if (method === 'browser.status') return { available: true }
      if (method === 'browser.open') return { sessionId: 's1', title: 'Page', url: 'https://example.com' }
      if (method === 'browser.screenshot') return { dataUrl: 'data:image/png;base64,AA==' }
      if (method === 'browser.close') throw new Error('session not found')
      return {}
    })
    const el = await mountView()
    clickButton(el, i18n.global.t('cockpit.open'))
    await flush()
    clickButton(el, i18n.global.t('cockpit.closeSession'))
    await flush()

    expect(el.querySelector('.cockpit-error')?.textContent).toContain('session not found')
    const close = [...el.querySelectorAll('button')]
      .find(candidate => candidate.textContent?.trim() === i18n.global.t('cockpit.closeSession'))
    expect(close).toBeTruthy()
  })
})
