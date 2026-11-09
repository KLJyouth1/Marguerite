// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'

import i18n from '@/i18n'
import ToolInvocationCard from './ToolInvocationCard.vue'

const mocks = vi.hoisted(() => ({
  copyTextWithFallback: vi.fn(),
  pushToast: vi.fn(),
}))
vi.mock('@/utils/browser', () => ({ copyTextWithFallback: mocks.copyTextWithFallback }))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: mocks.pushToast }),
}))

const apps: App<Element>[] = []

beforeEach(() => {
  i18n.global.locale.value = 'en'
  mocks.copyTextWithFallback.mockReset()
  mocks.pushToast.mockReset()
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

async function settle() {
  await Promise.resolve()
  await nextTick()
}

describe('ToolInvocationCard copy feedback', () => {
  it('uses the fallback and does not report a failed copy as successful', async () => {
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(ToolInvocationCard, {
      tool: 'write_file',
      args: '{"path":"src/a.ts"}',
      output: 'written',
      status: 'ok',
      defaultOpen: true,
    })
    app.use(i18n)
    app.mount(host)
    apps.push(app)
    await nextTick()

    const button = host.querySelector<HTMLButtonElement>('.tool-inv__copy')!
    const idleLabel = button.textContent
    mocks.copyTextWithFallback.mockRejectedValueOnce(new Error('denied'))
    button.click()
    await settle()

    expect(mocks.copyTextWithFallback).toHaveBeenCalledWith('{\n  "path": "src/a.ts"\n}')
    expect(button.textContent).toBe(idleLabel)
    expect(mocks.pushToast).toHaveBeenCalledOnce()

    mocks.copyTextWithFallback.mockResolvedValueOnce(undefined)
    button.click()
    await settle()
    expect(button.textContent).toBe(i18n.global.t('chat.orchestration.runToolCopied'))
  })
})
