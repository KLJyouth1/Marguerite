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

import ArtifactsView from './ArtifactsView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

async function mountView(openResult: unknown): Promise<HTMLElement> {
  h.call.mockImplementation(async (method: string) => {
    if (method === 'artifacts.list') {
      return {
        artifacts: [{ id: 'a1', name: 'report.md', path: 'D:/ws/report.md', kind: 'doc', size: 12, ts: 1, present: true }],
        has_more: false,
        next_cursor: null,
      }
    }
    if (method === 'artifacts.open_in_system') return openResult
    return {}
  })
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(ArtifactsView)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('ArtifactsView open_in_system envelope', () => {
  it('code!=0 时展示 message，不把业务失败当成已打开', async () => {
    const el = await mountView({ code: 1502, message: 'launch denied', data: null })
    const button = [...el.querySelectorAll('button')]
      .find(candidate => candidate.textContent?.includes(i18n.global.t('artifacts.open')))
    expect(button).toBeTruthy()
    button!.click()
    await flush()

    expect(el.querySelector('.artifacts-note')?.textContent).toContain('launch denied')
  })
})
