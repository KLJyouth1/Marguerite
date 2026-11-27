// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import i18n, { loadLocaleMessages } from '@/i18n'
import ChatContextAutoStatus from './ChatContextAutoStatus.vue'
import ChatComposer from './ChatComposer.vue'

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

function mount(status: Record<string, unknown>) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatContextAutoStatus, { status })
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

  it('folds the budget ledger into the cache-metrics expansion instead of the status line', async () => {
    // 账本（S/T/H/R/O + 对账差额）是纯内部账本：折叠态不得出现在输入区常驻行，
    // 只在「Cache metrics」展开区可见。改前常驻，改后展开后才出现。
    const ledger = {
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
    }
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(ChatComposer, {
      modelValue: '',
      'onUpdate:modelValue': () => {},
      attachments: [],
      busySendMode: 'queue',
      hasSendContent: false,
      isStreaming: false,
      canStop: false,
      isNewLanding: true,
      placeholder: 'Send a message',
      sendButtonTitle: 'Send',
      runMode: 'safe',
      allowedRunModes: ['safe', 'full'],
      runModeLocked: false,
      runModeLockMessage: '',
      modelRoutingMode: 'off',
      modelRoutingSettingsBusy: false,
      voiceBusy: false,
      voiceRecording: false,
      voiceReady: true,
      contextStatus: { auto_1m: { ...BASE, activated: false }, budget_ledger: ledger },
    })
    app.use(createPinia())
    app.use(i18n)
    app.mount(host)
    await nextTick()

    expect(host.textContent).not.toContain('S100')
    expect(host.textContent).not.toContain('Δ20')

    const toggle = host.querySelector<HTMLButtonElement>('.chat-context-cache-toggle')
    expect(toggle, '账本必须有可展开的入口').toBeInstanceOf(HTMLButtonElement)
    toggle!.click()
    await nextTick()

    expect(host.textContent).toContain('S100 · T200 · H300 · R400 · O1024')
    expect(host.textContent).toContain('Δ20 (2.0%)')
    expect(host.textContent).toContain('C400/100')
    expect(host.textContent).toContain('120')
    app.unmount()
  })

  it('新会话落地页与无状态时不渲染自动扩窗行；有状态后才显示，且中文不再出现「auto」', async () => {
    const mountComposer = (isNewLanding: boolean, contextStatus: unknown) => {
      const el = document.createElement('div')
      document.body.appendChild(el)
      const app = createApp(ChatComposer, {
        modelValue: '',
        'onUpdate:modelValue': () => {},
        attachments: [],
        busySendMode: 'queue',
        hasSendContent: false,
        isStreaming: false,
        canStop: false,
        isNewLanding,
        placeholder: 'Send a message',
        sendButtonTitle: 'Send',
        runMode: 'safe',
        allowedRunModes: ['safe', 'full'],
        runModeLocked: false,
        runModeLockMessage: '',
        modelRoutingMode: 'off',
        modelRoutingSettingsBusy: false,
        voiceBusy: false,
        voiceRecording: false,
        voiceReady: true,
        contextStatus,
      })
      app.use(createPinia())
      app.use(i18n)
      app.mount(el)
      return { app, el }
    }

    const status = { auto_1m: { ...BASE, activated: false } }

    const landing = mountComposer(true, status)
    await nextTick()
    expect(landing.el.querySelector('.context-auto-status')).toBeNull()
    landing.app.unmount()

    // 无 auto_1m 时也不再报「等待本轮估算」——那只是开发期占位。
    const noStatus = mountComposer(false, null)
    await nextTick()
    expect(noStatus.el.querySelector('.context-auto-status')).toBeNull()
    expect(noStatus.el.textContent).not.toContain('等待本轮估算')
    noStatus.app.unmount()

    const session = mountComposer(false, status)
    await nextTick()
    const line = session.el.querySelector('.context-auto-status')
    expect(line).toBeInstanceOf(HTMLDivElement)
    expect(line!.textContent).toContain('1M 未激活')
    expect(line!.textContent).not.toContain('auto')
    session.app.unmount()
  })
})
