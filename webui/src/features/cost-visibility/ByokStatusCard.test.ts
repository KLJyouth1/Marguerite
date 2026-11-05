// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import ByokStatusCard from './ByokStatusCard.vue'

const rpc = vi.hoisted(() => ({
  state: 'connected',
  call: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => rpc,
}))

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  rpc.call.mockReset()
})

async function mountCard() {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({ render: () => h(ByokStatusCard) })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  return host
}

describe('ByokStatusCard', () => {
  it('names the active model and the key source', async () => {
    rpc.call.mockImplementation(async (method: string) => {
      if (method === 'config.get') {
        return { llm: { provider: 'deepseek', model: 'deepseek-chat', api_key_env: 'DEEPSEEK_API_KEY' } }
      }
      return {
        llmConfigured: true,
        llmCredentialStatus: {
          provider: 'deepseek',
          available: true,
          source: 'env',
          envKey: 'DEEPSEEK_API_KEY',
        },
      }
    })

    const host = await mountCard()
    expect(host.querySelector('[data-testid="byok-current-model"]')?.textContent).toContain('deepseek-chat')
    expect(host.querySelector('[data-testid="byok-current-model"]')?.textContent).toContain('deepseek')
    expect(host.querySelector('[data-testid="byok-current-key"]')?.textContent)
      .toContain('DEEPSEEK_API_KEY')
    expect(host.textContent).toContain('BYOK')
  })

  it('shows a masked saved key without exposing the secret', async () => {
    rpc.call.mockImplementation(async (method: string) => {
      if (method === 'config.get') {
        return { llm: { provider: 'openai', model: 'gpt-test' } }
      }
      return {
        llmCredentialStatus: {
          provider: 'openai',
          available: true,
          source: 'explicit',
          masked: 'sk-…9f2a',
        },
      }
    })

    const host = await mountCard()
    expect(host.querySelector('[data-testid="byok-current-key"]')?.textContent).toContain('sk-…9f2a')
  })

  it('keeps — when the gateway exposes no credential status', async () => {
    rpc.call.mockImplementation(async (method: string) => {
      if (method === 'config.get') return { llm: { provider: 'local', model: 'qwen' } }
      return {}
    })

    const host = await mountCard()
    expect(host.querySelector('[data-testid="byok-current-key"]')?.textContent).toBe('—')
  })

  it('does not attribute another provider key to the active model', async () => {
    rpc.call.mockImplementation(async (method: string) => {
      if (method === 'config.get') return { llm: { provider: 'deepseek', model: 'deepseek-chat' } }
      return {
        llmCredentialStatus: {
          provider: 'openai',
          available: true,
          source: 'explicit',
          masked: 'sk-…other',
        },
      }
    })

    const host = await mountCard()
    expect(host.querySelector('[data-testid="byok-current-model"]')?.textContent).toContain('deepseek-chat')
    expect(host.querySelector('[data-testid="byok-current-key"]')?.textContent).toBe('—')
  })

  it('keeps — when the config read fails', async () => {
    rpc.call.mockRejectedValue(new Error('offline'))
    const host = await mountCard()
    expect(host.querySelector('[data-testid="byok-current-model"]')?.textContent).toBe('—')
    expect(host.querySelector('[data-testid="byok-current-key"]')?.textContent).toBe('—')
  })
})
