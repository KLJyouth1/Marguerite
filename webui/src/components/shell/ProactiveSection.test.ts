// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import ProactiveSection from './ProactiveSection.vue'

const rpcMock = vi.hoisted(() => ({
  supported: true,
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    supportsMethod: () => rpcMock.supported,
    call: (...args: unknown[]) =>
      (rpcMock.call as unknown as (...a: unknown[]) => unknown)(...args),
  }),
}))

const mounted: App[] = []

function mountSection(): HTMLElement {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ProactiveSection)
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  return el
}

async function flush(): Promise<void> {
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

function button(el: HTMLElement, id: string): HTMLButtonElement {
  const node = el.querySelector(`[data-testid="${id}"]`)
  if (!(node instanceof HTMLButtonElement)) throw new Error(`missing ${id}`)
  return node
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  rpcMock.supported = true
  rpcMock.call = vi.fn(async (method: string) => {
    if (method === 'assistant.proactive.status') {
      return {
        policy: { enabled: true },
        counts: { open: 1, deferred: 0, deliveredToday: 2, rules: 3, clues: 1 },
      }
    }
    if (method === 'assistant.proactive.inbox') {
      return {
        items: [{
          id: 'evt-1',
          title: 'Export finished',
          summary: 'The teaser is on disk',
          state: 'new',
          next_step: 'Check the first frame',
        }],
        count: 1,
      }
    }
    if (method === 'assistant.proactive.decide') {
      return { success: true, decision: { action: 'tell_now', message: 'Tell them now' } }
    }
    if (method === 'assistant.proactive.reply') {
      return { success: true, learning: { signal: 'tell_now' } }
    }
    if (method === 'assistant.proactive.review') {
      return { success: true, rulesAdded: 1, open: 1 }
    }
    return { success: true }
  })
  document.body.innerHTML = ''
})

afterEach(() => {
  while (mounted.length) mounted.pop()?.unmount()
  document.body.innerHTML = ''
  vi.clearAllMocks()
  i18n.global.locale.value = 'en'
})

describe('ProactiveSection', () => {
  it('stays closed until asked, then loads status and inbox', async () => {
    const el = mountSection()
    expect(rpcMock.call).not.toHaveBeenCalled()

    button(el, 'proactive-toggle').click()
    await flush()

    expect(rpcMock.call).toHaveBeenCalledWith('assistant.proactive.status', {})
    expect(rpcMock.call).toHaveBeenCalledWith('assistant.proactive.inbox', { state: 'all' })
    expect(el.querySelector('[data-testid="proactive-summary"]')?.textContent)
      .toContain('1 open')
    expect(el.querySelector('[data-testid="proactive-item"]')?.textContent)
      .toContain('Export finished')
  })

  it('shows deferred items but hides settled history from the open list', async () => {
    rpcMock.call = vi.fn(async (method: string) => {
      if (method === 'assistant.proactive.status') {
        return {
          policy: { enabled: true },
          counts: { open: 2, deferred: 1, deliveredToday: 0, rules: 0, clues: 0 },
        }
      }
      if (method === 'assistant.proactive.inbox') {
        return {
          items: [
            { id: 'evt-new', title: 'New thing', state: 'new' },
            { id: 'evt-deferred', title: 'Deferred thing', state: 'deferred' },
            { id: 'evt-delivered', title: 'Already delivered', state: 'delivered' },
          ],
          count: 3,
        }
      }
      return { success: true }
    })

    const el = mountSection()
    button(el, 'proactive-toggle').click()
    await flush()

    expect(rpcMock.call).toHaveBeenCalledWith('assistant.proactive.inbox', { state: 'all' })
    const text = [...el.querySelectorAll('[data-testid="proactive-item"]')]
      .map(node => node.textContent || '')
      .join(' ')
    expect(text).toContain('New thing')
    expect(text).toContain('Deferred thing')
    expect(text).not.toContain('Already delivered')
  })

  it('wires every proactive action to a real RPC, not a local-only update', async () => {
    const el = mountSection()
    button(el, 'proactive-toggle').click()
    await flush()

    button(el, 'proactive-decide').click()
    await flush()
    button(el, 'proactive-deliver').click()
    await flush()
    button(el, 'proactive-defer').click()
    await flush()
    button(el, 'proactive-tell-now').click()
    await flush()
    button(el, 'proactive-too-late').click()
    await flush()
    button(el, 'proactive-silent').click()
    await flush()
    button(el, 'proactive-review').click()
    await flush()
    button(el, 'proactive-policy').click()
    await flush()

    const input = el.querySelector('[data-testid="proactive-title"]') as HTMLInputElement
    input.value = 'Check invoice'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    button(el, 'proactive-enqueue').click()
    await flush()

    const methods = rpcMock.call.mock.calls.map(call => call[0])
    expect(methods).toEqual(expect.arrayContaining([
      'assistant.proactive.decide',
      'assistant.proactive.settle',
      'assistant.proactive.reply',
      'assistant.proactive.review',
      'assistant.proactive.policy.set',
      'assistant.proactive.enqueue',
    ]))
  })

  it('renders an honest unsupported state for older gateways', async () => {
    rpcMock.supported = false
    const el = mountSection()
    button(el, 'proactive-toggle').click()
    await flush()

    expect(rpcMock.call).not.toHaveBeenCalled()
    expect(el.querySelector('[data-testid="proactive-unsupported"]')).not.toBeNull()
  })
})
