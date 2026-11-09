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

async function mount(
  message: ChatRenderedMessage,
  props: { canReplan?: boolean; onRetry?: () => void; onResendMessage?: () => void } = {},
) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(SystemMessage, {
    message,
    canReplan: props.canReplan ?? false,
    onRetry: props.onRetry ?? vi.fn(),
    onResendMessage: props.onResendMessage ?? vi.fn(),
  })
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
    expect(el.querySelector('.msg-error-card__action--primary')?.textContent).toContain('Rerun this turn')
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

  // T3：三个出口语义分开 —— 重跑本轮（主）/ 编辑后重发（回填输入框）/ 只重跑失败阶段。
  it('offers edit-and-resend as a separate exit from rerunning the turn', async () => {
    const onRetry = vi.fn()
    const onResend = vi.fn()
    const { app, el } = await mount(
      errorMessage({ errorCode: 'agent_step_failed', text: 'agent_step_failed', errorDetail: { delivery: 'saved' } }),
      { canReplan: true, onRetry, onResendMessage: onResend },
    )
    const resend = el.querySelector('[data-testid="error-resend-message"]') as HTMLButtonElement
    expect(resend?.textContent).toContain('Edit and resend')
    resend.click()
    expect(onResend).toHaveBeenCalledTimes(1)
    expect(onRetry).not.toHaveBeenCalled()
    const labels = Array.from(el.querySelectorAll('.msg-error-card__actions button'))
      .map(node => node.textContent?.trim() ?? '')
    expect(labels).toContain('Rerun the failed stage')
    app.unmount()
  })

  // T5：裸错误码不是人话 —— 换成可读标题，原始码仍留在技术细节里。
  it('replaces a bare error code with a readable title but keeps the raw code', async () => {
    const { app, el } = await mount(errorMessage({
      errorCode: 'agent_step_failed',
      text: 'agent_step_failed',
      errorDetail: { delivery: 'saved', rawMessage: 'agent_step_failed' },
    }))
    const title = el.querySelector('.msg-error-card__title')?.textContent ?? ''
    expect(title).toContain('without a readable reason')
    expect(title).not.toContain('agent_step_failed')
    expect(el.querySelector('.msg-error-card__raw')?.textContent).toContain('agent_step_failed')
    app.unmount()
  })
})
