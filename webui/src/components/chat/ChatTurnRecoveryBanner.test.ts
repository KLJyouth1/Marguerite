// @vitest-environment happy-dom

import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'

import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import ChatTurnRecoveryBanner from './ChatTurnRecoveryBanner.vue'

const apps: App<Element>[] = []

async function mountBanner(
  props: { state: 'waiting_network' | 'interrupted'; round: number; reason?: string },
  handlers: { onCancel?: () => void; onResume?: () => void } = {},
) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    setup: () => () => h(ChatTurnRecoveryBanner, { ...props, busy: false, ...handlers }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await nextTick()
  return host
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('ChatTurnRecoveryBanner', () => {
  it('announces waiting_network without failure semantics and allows cancellation', async () => {
    i18n.global.locale.value = 'en'
    const onCancel = vi.fn()
    const host = await mountBanner(
      { state: 'waiting_network', round: 2 },
      { onCancel },
    )

    const banner = host.querySelector('.chat-turn-recovery')
    expect(banner?.getAttribute('data-state')).toBe('waiting_network')
    expect(banner?.getAttribute('role')).toBe('status')
    expect(banner?.textContent).toContain('Network interrupted; waiting for recovery')
    expect(banner?.textContent).not.toContain('Resume failed')
    const button = host.querySelector<HTMLButtonElement>('[data-testid="turn-recovery-cancel"]')
    button?.click()
    await nextTick()
    expect(onCancel).toHaveBeenCalledTimes(1)
  })

  it('renders the exact Chinese network-waiting copy', async () => {
    i18n.global.setLocaleMessage('zh-Hans', zhHans)
    i18n.global.locale.value = 'zh-Hans'
    const host = await mountBanner({ state: 'waiting_network', round: 2 })

    expect(host.querySelector('.chat-turn-recovery')?.textContent).toContain('网络中断，等待恢复')
    expect(host.querySelector('.chat-turn-recovery')?.getAttribute('role')).toBe('status')
  })

  it('renders the persisted interruption round and resumes on continue', async () => {
    i18n.global.locale.value = 'en'
    const onResume = vi.fn()
    const host = await mountBanner(
      { state: 'interrupted', round: 3, reason: 'execution_interrupted' },
      { onResume },
    )

    expect(host.textContent).toContain('Interrupted at step 3 last time')
    expect(host.textContent).toContain('Context preserved')
    const button = host.querySelector<HTMLButtonElement>('[data-testid="turn-recovery-resume"]')
    button?.click()
    await nextTick()
    expect(onResume).toHaveBeenCalledTimes(1)
  })
})
