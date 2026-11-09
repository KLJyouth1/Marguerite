// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import ChatContextMeter from './ChatContextMeter.vue'

const mounted: App[] = []

function mount(status: unknown, extra: Record<string, unknown> = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatContextMeter, { status, ...extra })
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  return el
}

afterEach(() => {
  while (mounted.length) mounted.pop()?.unmount()
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('ChatContextMeter', () => {
  it('renders nothing when the gateway sent no contextStatus', async () => {
    // 关键否定面：纯 Rust 且尚未上报的会话 = 没有这块数据。
    // 渲染一个 0% 会教用户误读成「窗口很空」。
    const el = mount(null)
    await nextTick()
    expect(el.querySelector('[data-testid="context-meter"]')).toBeNull()
  })

  it('renders nothing when the window is unknown', async () => {
    const el = mount({ contextTokens: 1200, contextWindowTokens: 0, tier: 'normal' })
    await nextTick()
    expect(el.querySelector('[data-testid="context-meter"]')).toBeNull()
  })

  it('shows used / window / per-band breakdown from the real numbers', async () => {
    const el = mount({
      contextTokens: 60_000,
      contextWindowTokens: 100_000,
      chatTokens: 20_000,
      toolTokens: 40_000,
      pressure: 0.6,
      tier: 'advise',
      ladder: [0.6, 0.75, 0.85],
    })
    await nextTick()

    const meter = el.querySelector('[data-testid="context-meter"]')
    expect(meter).not.toBeNull()
    expect(meter?.classList.contains('ctx-meter--advise')).toBe(true)
    expect(el.querySelector('[data-testid="context-meter-used"]')?.textContent).toContain('60')
    expect(meter?.textContent).toContain('100')
    expect(el.querySelector('[data-testid="context-meter-tool"]')?.textContent).toContain('40')
    expect(meter?.textContent).toContain('60%')
    expect(el.querySelector('[data-testid="context-meter-window-approx"]')).toBeNull()
  })

  it('derives the tier from the ladder when the gateway omits it', async () => {
    const el = mount({
      contextTokens: 90_000,
      contextWindowTokens: 100_000,
      pressure: 0.9,
      ladder: [0.6, 0.75, 0.85],
    })
    await nextTick()
    expect(el.querySelector('[data-testid="context-meter"]')
      ?.classList.contains('ctx-meter--compact')).toBe(true)
  })

  it('ceils a non-zero share to 0.1% and never rounds it down to 0%', async () => {
    const el = mount({
      contextTokens: 65,
      contextWindowTokens: 55_000,
      tier: 'normal',
    })
    await nextTick()
    const meter = el.querySelector('[data-testid="context-meter"]')
    // 65 / 55k = 0.118% → 向上取整到 0.1% 粒度 = 0.2%，绝不能是 0%。
    expect(meter?.textContent).toContain('0.2%')
    expect(meter?.textContent).not.toContain('(0%)')
  })

  it('ceils a fractional share upward (0.04% → 0.1%, 12.34% → 12.4%)', async () => {
    const tiny = mount({
      contextTokens: 22,
      contextWindowTokens: 55_000,
      tier: 'normal',
    })
    await nextTick()
    expect(tiny.querySelector('[data-testid="context-meter"]')?.textContent).toContain('<0.1%')

    const el = mount({
      contextTokens: 12_340,
      contextWindowTokens: 100_000,
      tier: 'normal',
    })
    await nextTick()
    expect(el.querySelector('[data-testid="context-meter"]')?.textContent).toContain('12.4%')
  })

  it('labels the numerator and denominator explicitly', async () => {
    const el = mount({
      contextTokens: 10_000,
      contextWindowTokens: 100_000,
      tier: 'normal',
    })
    await nextTick()
    const text = el.querySelector('[data-testid="context-meter"]')?.textContent ?? ''
    expect(text).toContain(i18n.global.t('chat.contextMeter.usedLabel'))
    expect(text).toContain(i18n.global.t('chat.contextMeter.windowLabel'))
  })

  it('labels an approximate window instead of presenting it as the real one', async () => {
    const el = mount({
      contextTokens: 500,
      contextWindowTokens: 4000,
      pressure: 0.125,
      tier: 'normal',
      windowSource: 'budget_fallback',
    })
    await nextTick()
    expect(el.querySelector('[data-testid="context-meter-window-approx"]')).not.toBeNull()
  })

  const capability = {
    thinking: { protocol: 'disabled', efforts: {} },
    context: {
      default_tokens: 262_144,
      max_tokens: 1_048_576,
      max_output_tokens: 128_000,
      activation: { kind: 'automatic' },
    },
    cache: { semantics: 'automatic' },
  }

  it('offers one-click expansion to the model maximum and emits the token count', async () => {
    let activated: number | null = null
    const el = mount({
      contextTokens: 10_000,
      contextWindowTokens: 262_144,
      tier: 'normal',
    }, {
      capability,
      'onActivate-window': (tokens: number) => { activated = tokens },
    })
    await nextTick()

    const button = el.querySelector('[data-testid="context-window-expand"]') as HTMLButtonElement | null
    expect(button).not.toBeNull()
    expect(button?.textContent).toContain('1M')
    button?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    await nextTick()
    expect(activated).toBe(1_048_576)
  })

  it('does not offer expansion when the session already uses the model maximum', async () => {
    const el = mount({
      contextTokens: 10_000,
      contextWindowTokens: 1_048_576,
      tier: 'normal',
    }, { capability })
    await nextTick()
    expect(el.querySelector('[data-testid="context-window-expand"]')).toBeNull()
  })

  it('does not invent an expansion target when the model capability is unknown', async () => {
    const el = mount({
      contextTokens: 10_000,
      contextWindowTokens: 262_144,
      tier: 'normal',
    })
    await nextTick()
    expect(el.querySelector('[data-testid="context-window-expand"]')).toBeNull()
  })
})
