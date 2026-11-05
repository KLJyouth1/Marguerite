// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import SystemMessage from './SystemMessage.vue'

function errorMessage(overrides: Partial<ChatRenderedMessage> = {}): ChatRenderedMessage {
  return {
    role: 'error',
    displayRole: 'error',
    roleLabel: 'Error',
    text: 'Chat completion failed: OTHER: The model provider request failed.',
    timeStr: '',
    ts: '2026-11-02T12:11:03.000Z',
    showHeader: true,
    ...overrides,
  }
}

async function mount(message: ChatRenderedMessage) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(SystemMessage, { message, onRetry: vi.fn() })
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return { app, el }
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

describe('SystemMessage provider error card', () => {
  it('renders a human conclusion, an actionable line, delivery status, and collapsed details', async () => {
    const { app, el } = await mount(errorMessage({
      errorDetail: {
        requestId: 'req-1',
        model: 'deepseek-v4-flash',
        status: '502',
        rawMessage: 'Chat completion failed: OTHER: The model provider request failed.',
        delivery: 'saved',
      },
    }))
    const card = el.querySelector('.msg-error-card')
    expect(card?.getAttribute('data-failure-kind')).toBe('provider_unreachable')
    expect(card?.getAttribute('aria-live')).toBe('assertive')
    expect(card?.querySelector('.msg-error-card__title')?.textContent).toContain('Can’t reach')
    expect(card?.querySelector('.msg-error-card__advice')?.textContent).toContain('base URL')
    expect(card?.querySelector('.msg-error-card__delivery')?.textContent).toContain('saved')
    expect(card?.querySelector('.msg-error-card__details')?.hasAttribute('open')).toBe(false)
    expect(card?.textContent).toContain('req-1')
    expect(card?.textContent).toContain('502')
    expect(card?.querySelector('.msg-error-card__raw')?.textContent).toContain('OTHER')
    app.unmount()
  })

  it('says messages were not sent when the send failed before acceptance', async () => {
    const { app, el } = await mount(errorMessage({
      errorCode: 'TIMEOUT',
      text: 'Send failed: timeout',
      errorDetail: { delivery: 'not_sent', rawMessage: 'timeout after 30s' },
    }))
    expect(el.querySelector('.msg-error-card')?.getAttribute('data-failure-kind')).toBe('timeout')
    expect(el.querySelector('.msg-error-card__delivery')?.textContent).toContain('not sent')
    expect(el.querySelector('.msg-error-card__action--primary')?.textContent).toContain('Retry')
    app.unmount()
  })

  it('shows “Not provided” instead of inventing missing technical fields', async () => {
    const { app, el } = await mount(errorMessage({ errorCode: 'AUTH_FAILED', errorDetail: { delivery: 'unknown' } }))
    expect(el.querySelector('.msg-error-card')?.getAttribute('data-failure-kind')).toBe('auth_invalid')
    const text = el.querySelector('.msg-error-card__details')?.textContent ?? ''
    expect(text).toContain('Not provided')
    const actionLabels = Array.from(el.querySelectorAll('.msg-error-card__action'))
      .map(node => node.textContent?.trim() ?? '')
    expect(actionLabels).toContain('Open Settings')
    app.unmount()
  })
})
