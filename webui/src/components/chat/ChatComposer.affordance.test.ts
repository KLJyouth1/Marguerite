// @vitest-environment happy-dom

// 输入区可发现性：空输入时在输入卡片内教用户「/ 命令」「@ 上下文」「技能」「插件」，
// 开始输入后立即让位（不挤占写作区域）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, reactive } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import ChatComposer from './ChatComposer.vue'

const CHIP_TESTIDS = [
  'composer-affordance-commands',
  'composer-affordance-context',
  'composer-affordance-skills',
  'composer-affordance-plugins',
] as const

async function mountComposer(overrides: Record<string, unknown> = {}) {
  const props = reactive({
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
    modelRoutingMode: 'off',
    modelRoutingSettingsBusy: false,
    codingModeEnabled: false,
    codingModeSettingsBusy: false,
    voiceBusy: false,
    voiceRecording: false,
    voiceReady: true,
    runModeLocked: false,
    runModeLockMessage: '',
    ...overrides,
  })

  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({ render: () => h(ChatComposer, props as any) })
  app.use(createPinia())
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return { app, el, props }
}

function chip(el: HTMLElement, id: (typeof CHIP_TESTIDS)[number]) {
  return el.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

afterEach(() => {
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('ChatComposer affordance chips', () => {
  it('teaches the four entry points while the input is empty', async () => {
    const { app, el } = await mountComposer()

    for (const id of CHIP_TESTIDS) {
      const button = chip(el, id)
      expect(button).toBeTruthy()
      expect(button?.getAttribute('type')).toBe('button')
    }
    expect(el.querySelectorAll('[data-testid^="composer-affordance-"]')).toHaveLength(4)
    expect(chip(el, 'composer-affordance-commands')?.textContent).toBe('/ Commands')
    expect(chip(el, 'composer-affordance-context')?.textContent).toBe('@ Context')
    expect(chip(el, 'composer-affordance-skills')?.textContent).toBe('Skills')
    expect(chip(el, 'composer-affordance-plugins')?.textContent).toBe('Plugins')

    app.unmount()
  })

  it('disappears as soon as the user starts typing', async () => {
    const { app, el, props } = await mountComposer()

    expect(el.querySelectorAll('[data-testid^="composer-affordance-"]')).toHaveLength(4)
    props.modelValue = 'hello'
    await nextTick()
    expect(el.querySelectorAll('[data-testid^="composer-affordance-"]')).toHaveLength(0)

    app.unmount()
  })

  it('stays hidden while streaming or when the input is disabled', async () => {
    const streaming = await mountComposer({ isStreaming: true })
    expect(streaming.el.querySelectorAll('[data-testid^="composer-affordance-"]')).toHaveLength(0)
    streaming.app.unmount()

    const disabled = await mountComposer({ inputDisabled: true })
    expect(disabled.el.querySelectorAll('[data-testid^="composer-affordance-"]')).toHaveLength(0)
    disabled.app.unmount()
  })

  it('stays hidden in an existing conversation (not the empty landing session)', async () => {
    // 教学 chip 只服务空会话：既有会话照常输入，不再常驻占位。
    const { app, el } = await mountComposer({ isNewLanding: false })
    expect(el.querySelectorAll('[data-testid^="composer-affordance-"]')).toHaveLength(0)
    app.unmount()
  })

  it('opens the command list without blurring the textarea', async () => {
    const openCommands = vi.fn()
    const { app, el } = await mountComposer({ onOpenCommands: openCommands })
    const button = chip(el, 'composer-affordance-commands')!

    const pointer = new MouseEvent('mousedown', { bubbles: true, cancelable: true })
    button.dispatchEvent(pointer)
    expect(pointer.defaultPrevented).toBe(true)

    button.click()
    await nextTick()
    expect(openCommands).toHaveBeenCalledTimes(1)

    app.unmount()
  })

  it('opens the shared reference picker for the @ context entry', async () => {
    const openFileTree = vi.fn()
    const { app, el } = await mountComposer({ onOpenFileTree: openFileTree })

    chip(el, 'composer-affordance-context')?.click()
    await nextTick()
    expect(openFileTree).not.toHaveBeenCalled()
    expect(el.querySelector('.mention-popover')).toBeTruthy()
    expect(el.textContent).toContain('Reference capabilities and context')

    app.unmount()
  })

  it('opens skills and plugins inline instead of routing away', async () => {
    const { app, el } = await mountComposer()

    chip(el, 'composer-affordance-skills')?.click()
    await nextTick()
    expect(el.querySelector('[data-testid="reference-search"]')).toBeTruthy()
    expect(el.querySelector('.mention-popover__head')?.textContent).toContain('Skills')

    chip(el, 'composer-affordance-plugins')?.click()
    await nextTick()
    expect(el.querySelector('.mention-popover__head')?.textContent).toContain('Plugins')

    app.unmount()
  })
})
