// @vitest-environment happy-dom
// 输入框底栏的推理等级拖动条：渲染位置、事件上抛、锁定态。
//
// 锁的是「接线」而不是滑块内部（内部交互在 ChatEffortSlider.test.ts）：
// 滑块必须真的挂在 composer 底栏、点一下必须把档位抛给父级、
// 会话锁定（runModeLocked）时必须禁用 —— 否则会出现「能点但无效」的假反馈。
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import ChatComposer from './ChatComposer.vue'

const FULL_CAPABILITY = {
  thinking: {
    protocol: 'reasoning_effort',
    efforts: {
      off: {},
      normal: { effort: 'low' },
      deep: { effort: 'medium' },
      xhigh: { effort: 'high' },
      max: { effort: 'high' },
    },
  },
}

const BASE_PROPS = {
  capability: FULL_CAPABILITY,
  modelValue: '',
  'onUpdate:modelValue': () => {},
  attachments: [],
  busySendMode: 'queue',
  hasSendContent: false,
  isStreaming: false,
  canStop: false,
  runModeLocked: false,
  runModeLockMessage: '',
  isNewLanding: false,
  placeholder: 'Send a message',
  sendButtonTitle: 'Send',
  runMode: 'safe',
  allowedRunModes: ['safe', 'full'],
  modelRoutingMode: 'off',
  modelRoutingSettingsBusy: false,
  voiceBusy: false,
  voiceRecording: false,
  voiceReady: true,
}

const apps: ReturnType<typeof createApp>[] = []

async function mount(overrides: Record<string, unknown> = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatComposer, { ...BASE_PROPS, ...overrides })
  // composer 现在内嵌 ChatModelPicker（依赖 rpc store），挂载必须带 Pinia。
  app.use(createPinia())
  app.use(i18n)
  apps.push(app)
  app.mount(el)
  await nextTick()
  return el
}

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
})

describe('ChatComposer reasoning effort wiring', () => {
  it('renders the effort slider in the composer footer', async () => {
    const el = await mount()
    expect(el.querySelector('[data-testid="composer-effort-bar"]')).not.toBeNull()
  })

  it('shows the level passed by the parent', async () => {
    const el = await mount({ effort: 'max' })
    const trigger = el.querySelector('.effort-picker__trigger')
    expect(trigger?.textContent).toContain(i18n.global.t('chat.effort.levelMax'))
  })

  it('keeps the wire hint outside the input panel and offers an action when unsupported', async () => {
    const el = await mount({
      effortWireHint: 'demo-model is not on the backend support list',
      effortWireUnsupported: true,
    })
    const hint = el.querySelector('.chat-composer-wire-hint')
    expect(hint).not.toBeNull()
    // 白名单提示不属于输入行为，不能占输入面板的预算。
    expect(hint?.closest('.chat-input-panel')).toBeNull()
    const action = el.querySelector('[data-testid="composer-wire-hint-action"]')
    expect(action?.textContent).toContain(i18n.global.t('chat.effort.wireUnsupportedAction'))
  })

  it('keeps injected wire details out of the composer copy', async () => {
    // 真实快照形如 "Injected reasoning_effort=low into deepseek-v4-pro"。
    // 输入区是面向用户的位置：参数注入属于系统行为，不得把字段名直接摊在这里。
    const el = await mount({
      effortWireHint: 'Injected reasoning_effort=low into deepseek-v4-pro',
      effortWireUnsupported: false,
    })
    expect(el.querySelector('.chat-composer-wire-hint')).toBeNull()
    const composerText = el.querySelector('.chat-composer')?.textContent ?? ''
    expect(composerText).not.toContain('reasoning_effort')
    expect(composerText).not.toContain('Injected')
  })

  it('emits setEffort when a level is picked', async () => {
    const onSetEffort = vi.fn()
    const el = await mount({ effort: 'off', onSetEffort })
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const items = [...el.querySelectorAll('.effort-scale__item')] as HTMLButtonElement[]
    expect(items).toHaveLength(5)
    items[2].click()
    await nextTick()
    expect(onSetEffort).toHaveBeenCalledWith('deep')
  })

  it('disables the slider while the run mode is locked', async () => {
    const onSetEffort = vi.fn()
    const el = await mount({ effort: 'off', runModeLocked: true, onSetEffort })
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const items = [...el.querySelectorAll('.effort-scale__item')] as HTMLButtonElement[]
    expect(items.every((i) => i.disabled)).toBe(true)
    items[3].click()
    await nextTick()
    expect(onSetEffort).not.toHaveBeenCalled()
  })

  it('defaults to normal instead of off', async () => {
    const el = await mount()
    expect(el.querySelector('.effort-picker__trigger')?.textContent).toContain(
      i18n.global.t('chat.effort.levelNormal'),
    )
  })

  it('disables levels not declared by the active model', async () => {
    const el = await mount({
      effort: 'normal',
      capability: {
        thinking: {
          protocol: 'reasoning_effort',
          efforts: { off: {}, normal: { effort: 'low' } },
        },
      },
    })
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const items = [...el.querySelectorAll('.effort-scale__item')] as HTMLButtonElement[]
    expect(items[0].disabled).toBe(false)
    expect(items[1].disabled).toBe(false)
    expect(items[2].disabled).toBe(true)
    expect(items[3].disabled).toBe(true)
    expect(items[4].disabled).toBe(true)
  })

  it('shows when the model cannot disable thinking and blocks the off level', async () => {
    const el = await mount({
      effort: 'off',
      capability: {
        thinking: {
          protocol: 'glm_thinking',
          efforts: {
            normal: { effort: 'low' },
            deep: { effort: 'high' },
            max: { effort: 'max' },
          },
        },
      },
    })
    expect(el.textContent).toContain(i18n.global.t('chat.effort.cannotDisable'))
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const items = [...el.querySelectorAll('.effort-scale__item')] as HTMLButtonElement[]
    expect(items[0].disabled).toBe(true)
  })

  // 「自动升档被静默关掉」的可见性：不能只体现在行为上，用户必须能读到原因。
  it('explains why auto upgrade is off when the user turned it off', async () => {
    const el = await mount({ effortAutoUpgrade: false })
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const reason = el.querySelector('[data-testid="effort-auto-upgrade-reason"]')
    expect(reason?.textContent).toContain(i18n.global.t('chat.effort.autoUpgradeOffManual'))
  })

  it('tells the user that a migrated legacy origin no longer suppresses auto upgrade', async () => {
    const el = await mount({ effortOrigin: 'legacy' })
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const reason = el.querySelector('[data-testid="effort-auto-upgrade-reason"]')
    expect(reason?.textContent).toContain(i18n.global.t('chat.effort.autoUpgradeMigrated'))
  })

  it('states that a manually picked level wins while auto upgrade stays on', async () => {
    const el = await mount({ effortOrigin: 'user' })
    ;(el.querySelector('.effort-picker__trigger') as HTMLButtonElement).click()
    await nextTick()
    const reason = el.querySelector('[data-testid="effort-auto-upgrade-reason"]')
    expect(reason?.textContent).toContain(i18n.global.t('chat.effort.autoUpgradeUserPriority'))
  })
})
