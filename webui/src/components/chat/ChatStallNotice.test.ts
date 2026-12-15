// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import i18n from '@/i18n'
import type { RunLivenessVerdict } from '@/composables/chat/useChatStallWatchdog'
import ChatStallNotice from './ChatStallNotice.vue'

async function mountNotice(props: {
  seconds: number
  onWait?: () => void
  onInterrupt?: () => void
  verdict?: RunLivenessVerdict | null
}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatStallNotice, props)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return { app, el }
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

describe('ChatStallNotice', () => {
  it('renders as a polite live status region with both actions', async () => {
    const { app, el } = await mountNotice({ seconds: 92 })

    const notice = el.querySelector('[data-testid="chat-stall-notice"]')
    expect(notice).toBeTruthy()
    expect(notice?.getAttribute('role')).toBe('status')
    expect(notice?.getAttribute('aria-live')).toBe('polite')

    const wait = el.querySelector<HTMLButtonElement>('[data-testid="chat-stall-wait"]')
    const interrupt = el.querySelector<HTMLButtonElement>('[data-testid="chat-stall-interrupt"]')
    expect(wait?.tagName).toBe('BUTTON')
    expect(interrupt?.tagName).toBe('BUTTON')
    // Buttons carry visible text labels (accessible names).
    expect(wait?.textContent?.trim()).toBeTruthy()
    expect(interrupt?.textContent?.trim()).toBeTruthy()
    app.unmount()
  })

  it('emits wait and interrupt from the two buttons', async () => {
    const onWait = vi.fn()
    const onInterrupt = vi.fn()
    const { app, el } = await mountNotice({ seconds: 90, onWait, onInterrupt })

    el.querySelector<HTMLButtonElement>('[data-testid="chat-stall-wait"]')
      ?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    el.querySelector<HTMLButtonElement>('[data-testid="chat-stall-interrupt"]')
      ?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    await nextTick()

    expect(onWait).toHaveBeenCalledTimes(1)
    expect(onInterrupt).toHaveBeenCalledTimes(1)
    app.unmount()
  })

  it('renders no verdict line before any liveness frame arrives', async () => {
    const { app, el } = await mountNotice({ seconds: 45 })

    expect(el.querySelector('[data-testid="chat-stall-verdict"]')).toBe(null)
    expect(el.querySelector('.stall-notice__detail')?.textContent)
      .toBe(i18n.global.t('chat.stall.detail', { seconds: 45 }))
    app.unmount()
  })

  it('shows the backend verdict and stops claiming the run is active without evidence', async () => {
    const { app, el } = await mountNotice({
      seconds: 120,
      verdict: {
        runId: 'run-1',
        kind: 'chat_turn',
        state: 'stalled',
        badge: 'red',
        stallCode: 'RUN_STALLED',
        stallReason: 'idle=900000ms',
        transition: 'stalled',
        noEvidence: true,
        atMs: 1,
      },
    })

    const verdict = el.querySelector('[data-testid="chat-stall-verdict"]')
    expect(verdict?.textContent).toContain('RUN_STALLED')
    expect(verdict?.textContent).toContain('idle=900000ms')
    expect(el.querySelector('.stall-notice__detail')?.textContent)
      .toBe(i18n.global.t('chat.stall.detailNoEvidence', { seconds: 120 }))
    app.unmount()
  })

  it('keeps the running wording when the backend verdict carries evidence', async () => {
    const { app, el } = await mountNotice({
      seconds: 30,
      verdict: {
        runId: 'run-2',
        kind: 'chat_turn',
        state: 'running',
        badge: 'green',
        stallCode: '',
        stallReason: '',
        transition: 'healthy',
        noEvidence: false,
        atMs: 2,
      },
    })

    expect(el.querySelector('.stall-notice__detail')?.textContent)
      .toBe(i18n.global.t('chat.stall.detail', { seconds: 30 }))
    expect(el.querySelector('[data-testid="chat-stall-verdict"]')?.textContent).toContain('running')
    app.unmount()
  })
})
