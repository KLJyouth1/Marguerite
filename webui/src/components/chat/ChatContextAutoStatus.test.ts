// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createApp } from 'vue'
import i18n, { loadLocaleMessages } from '@/i18n'
import ChatContextAutoStatus from './ChatContextAutoStatus.vue'

const BASE = {
  effective_window: 200_000,
  default_window: 200_000,
  max_window: 1_000_000,
  estimated_tokens: 320_000,
  threshold_ratio: 0.60,
  threshold_tokens: 600_000,
  output_reserve_tokens: 8_192,
  trigger: null,
  token_basis: 'local_estimate',
  local_estimated_tokens: 320_000,
  provider_tokens: null,
  calibration_delta_tokens: null,
}

function mount(status: Record<string, unknown>, ledger?: Record<string, unknown>) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatContextAutoStatus, { status, ledger })
  app.use(i18n)
  app.mount(el)
  return { app, el }
}

beforeEach(async () => {
  await loadLocaleMessages('zh-Hans')
  i18n.global.locale.value = 'zh-Hans'
  document.body.innerHTML = ''
})

describe('ChatContextAutoStatus', () => {
  it('shows the inactive token formula and local-estimate basis', () => {
    const { app, el } = mount({ ...BASE, activated: false })
    expect(el.textContent).toContain('1M 未激活')
    expect(el.textContent).toContain('本地估算（CJK 1.6/字 · 拉丁 0.25/字符） 320K < 0.6×窗口（600K）')
    app.unmount()
  })

  it('labels the conservative estimate with its factor, raw value and evidence', () => {
    const evidence = 'Anthropic 官方代际说明：新一代 tokenizer 对同文本约多 30% tokens'
    const { app, el } = mount({
      ...BASE,
      activated: false,
      judged_tokens: 416_000,
      estimate_multiplier: 1.3,
      estimate_multiplier_evidence: evidence,
      conservative_estimate: true,
    })
    expect(el.textContent).toContain('本地保守估算（原始估算 320K×1.3） 416K < 0.6×窗口（600K）')
    expect(el.querySelector('[role="status"]')?.getAttribute('title')).toBe(evidence)
    app.unmount()
  })

  it('shows the activation trigger and provider-usage basis', () => {
    const { app, el } = mount({
      ...BASE,
      activated: true,
      effective_window: 1_000_000,
      estimated_tokens: 650_000,
      trigger: 'threshold',
      token_basis: 'provider_usage',
      provider_tokens: 650_000,
      calibration_delta_tokens: 330_000,
    })
    expect(el.textContent).toContain('1M 已激活')
    expect(el.textContent).toContain('provider 用量 650K ≥ 0.6×窗口（600K）')
    expect(el.textContent).toContain('达到阈值')
    app.unmount()
  })

  it('shows exact segment accounting and usage reconciliation', () => {
    const { app, el } = mount(
      { ...BASE, activated: false },
      {
        ledger: {
          system_tokens: 100,
          tools_tokens: 200,
          history_tokens: 300,
          retrieval_tokens: 400,
          output_reserve_tokens: 1024,
        },
        reconciliation: {
          delta_tokens: 20,
          relative_error: 0.02,
          cache_read_tokens: 400,
          cache_creation_tokens: 100,
          reasoning_tokens: 120,
        },
      },
    )
    expect(el.textContent).toContain('S100 · T200 · H300 · R400 · O1024')
    expect(el.textContent).toContain('Δ20 (2.0%)')
    expect(el.textContent).toContain('C400/100')
    expect(el.textContent).toContain('120')
    app.unmount()
  })
})
