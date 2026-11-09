// @vitest-environment happy-dom

import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

const PROFILE = {
  id: 'p',
  label: 'P',
  provider: 'custom',
  base_url: 'http://localhost:18080/v1',
  model: 'm',
  kind: 'custom',
  builtin: false,
  temperature: 0,
  max_tokens: 16,
  wire_api: 'chat',
  capabilities: { declared: true, text: true, image_input: true },
  capability: {
    context: {
      default_tokens: 4096,
      max_tokens: 8192,
      max_output_tokens: 128,
      activation: { kind: 'automatic' },
      expanded: false,
    },
    thinking: { protocol: 'disabled', efforts: {}, reasoning_billing: 'unknown' },
    cache: { semantics: 'unknown' },
  },
}

async function settle() {
  for (let index = 0; index < 12; index++) await Promise.resolve()
}

type TestLocale = 'en' | 'zh-Hans' | 'ja' | 'fr' | 'de' | 'es'

async function mountEditor(
  probeResult: Record<string, unknown> = {},
  locale: TestLocale = 'en',
) {
  vi.resetModules()
  document.body.innerHTML = ''
  const calls: Array<{ method: string, params?: Record<string, unknown> }> = []
  const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
    calls.push({ method, params })
    if (method === 'models.access.validate') return { ok: true, valid: true, issues: [], status: 'unverified' }
    if (method === 'models.access.probe') {
      return {
        ok: true,
        connected: false,
        status: 'failed',
        report: {
          fingerprint: 'f',
          requested_model: 'm',
          actual_model: 'router-m',
          routed_to_other_model: true,
          text: {
            state: 'unverified',
            failure: 'auth_or_quota',
            detail: 'quota',
            evidence: {
              probed_at_ms: 1000,
              request_summary: 'POST /chat/completions max_tokens=1',
              http_status: 429,
              provider_code: 'quota',
              duration_ms: 12,
              sample: 'text',
            },
            usage: { input_tokens: 4, output_tokens: 0, total_tokens: 4 },
            first_token_ms: null,
            finish_reason: null,
          },
          capabilities: {
            image_input: {
              state: 'unverified', failure: 'skipped', detail: 'text_prerequisite_failed',
              evidence: { probed_at_ms: 1000, request_summary: 'not_run', http_status: null, sample: '32x32' },
            },
          },
        },
        ...probeResult,
      }
    }
    if (method === 'models.access.save') {
      return { ok: true, saved: true, connected: false, status: 'unverified', profile: params?.profile, access: params?.access }
    }
    throw new Error(`unexpected method: ${method}`)
  })
  vi.doMock('@/stores/rpc', () => ({ useRpcStore: () => ({ call }) }))
  const { createApp } = await import('vue')
  // 组件已全量 i18n（settings.modelAccess.*）：不装插件会直接抛 useI18n 未注入。
  // 断言统一用 en，避免测试绑死某一种语言的文案。
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = locale
  const Component = (await import('./ModelAccessEditor.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component, { profile: PROFILE, access: null, apiKey: 'sk-secret' })
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el, calls }
}

async function fillIdentity(el: HTMLElement) {
  for (const [testid, value] of [
    ['access-revision', 'provider:2026-11-08'],
    ['access-quantization', 'provider-managed'],
  ] as const) {
    const input = el.querySelector(`[data-testid="${testid}"]`) as HTMLInputElement
    input.value = value
    input.dispatchEvent(new Event('input'))
  }
  await settle()
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('ModelAccessEditor', () => {
  it('stops before probing when local validation fails', async () => {
    const { el, calls } = await mountEditor()
    ;(el.querySelector('[data-testid="access-probe"]') as HTMLButtonElement).click()
    await settle()
    expect(calls.some(call => call.method === 'models.access.probe')).toBe(false)
    expect(el.querySelector('[data-testid="access-status"]')?.textContent).toContain('required')
  })

  it('keeps failed probes unverified and shows evidence without leaking the key', async () => {
    const { el, calls } = await mountEditor()
    await fillIdentity(el)
    ;(el.querySelector('[data-testid="access-probe"]') as HTMLButtonElement).click()
    await settle()
    expect(calls.some(call => call.method === 'models.access.probe')).toBe(true)
    expect(el.querySelector('[data-testid="access-status"]')?.textContent).toContain('Unverified')
    expect(el.querySelector('[data-testid="access-status"]')?.textContent).not.toContain('Connected')
    expect(el.querySelector('[data-testid="access-evidence-image_input"]')?.textContent).toContain('Untested')
    expect(el.querySelector('[data-testid="access-usage"]')?.textContent).toContain('router-m')
    expect(el.textContent).not.toContain('sk-secret')
  })

  it('never leaks raw i18n keys in any shipped locale', async () => {
    // 六语言齐平由 check-i18n 静态守；这里守的是**运行期**：键存在但模板拼错、
    // 或动态 key 少了分支，vue-i18n 会把 'settings.modelAccess.xxx' 原样渲染给用户。
    for (const locale of ['zh-Hans', 'en', 'de', 'es', 'fr', 'ja'] as const) {
      const { el } = await mountEditor({}, locale)
      const text = el.textContent || ''
      expect(text, `${locale} 泄漏裸键`).not.toContain('settings.modelAccess')
      expect(text.trim().length, `${locale} 渲染为空`).toBeGreaterThan(0)
    }
  })

  it('saves versioned unverified access with the probe report', async () => {
    const { el, calls } = await mountEditor()
    await fillIdentity(el)
    ;(el.querySelector('[data-testid="access-probe"]') as HTMLButtonElement).click()
    await settle()
    ;(el.querySelector('[data-testid="access-save"]') as HTMLButtonElement).click()
    await settle()
    const save = calls.find(call => call.method === 'models.access.save')
    expect(save).toBeTruthy()
    const access = save!.params!.access as Record<string, unknown>
    expect(access.revision).toBe('provider:2026-11-08')
    expect(access.quantization).toBe('provider-managed')
    expect(access.probe).toBeTruthy()
    expect(save!.params!.apiKey).toBe('sk-secret')
    expect(el.querySelector('[data-testid="access-status"]')?.textContent).toContain('Unverified')
  })
})
