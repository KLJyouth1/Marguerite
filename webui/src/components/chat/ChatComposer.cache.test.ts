// @vitest-environment happy-dom
// 输入区降噪：缓存明细默认收在角标弹层；键位提示只在「输入框聚焦 + 内容为空」出现；
// 上下文条无告警时压成单行低权重。
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, reactive } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import ChatComposer from './ChatComposer.vue'

async function mountComposer(overrides: Record<string, unknown> = {}) {
  const props = reactive({
    modelValue: '',
    'onUpdate:modelValue': () => {},
    attachments: [],
    busySendMode: 'queue',
    hasSendContent: false,
    isStreaming: false,
    canStop: false,
    isNewLanding: false,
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

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

afterEach(() => {
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('ChatComposer quiet input area', () => {
  it('keeps cache details collapsed until the badge is clicked', async () => {
    const { app, el } = await mountComposer()

    expect(el.querySelector('.chat-context-cache-detail')).toBeNull()

    el.querySelector<HTMLButtonElement>('.chat-context-cache-toggle')?.click()
    await nextTick()
    const detail = el.querySelector('.chat-context-cache-detail')
    expect(detail).toBeTruthy()
    expect(detail?.getAttribute('role')).toBe('dialog')

    el.querySelector<HTMLButtonElement>('.chat-context-cache-toggle')?.click()
    await nextTick()
    expect(el.querySelector('.chat-context-cache-detail')).toBeNull()

    app.unmount()
  })

  it('shows the key hint only while the textarea is focused and empty', async () => {
    const { app, el } = await mountComposer()
    const textarea = el.querySelector<HTMLTextAreaElement>('textarea')!

    expect(el.querySelector('.chat-composer-keyhint')).toBeNull()

    textarea.focus()
    await nextTick()
    expect(el.querySelector('.chat-composer-keyhint')).toBeTruthy()

    textarea.blur()
    await nextTick()
    expect(el.querySelector('.chat-composer-keyhint')).toBeNull()

    app.unmount()

    const filled = await mountComposer({ modelValue: 'hello' })
    const filledTextarea = filled.el.querySelector<HTMLTextAreaElement>('textarea')!
    filledTextarea.focus()
    await nextTick()
    expect(filled.el.querySelector('.chat-composer-keyhint')).toBeNull()
    filled.app.unmount()
  })

  it('collapses the context status row only when there is no alert', async () => {
    const quiet = await mountComposer()
    expect(quiet.el.querySelector('.chat-context-status-row--quiet')).toBeTruthy()
    quiet.app.unmount()

    const alerted = await mountComposer({ contextStatus: { tier: 'watch' } })
    expect(alerted.el.querySelector('.chat-context-status-row--quiet')).toBeNull()
    alerted.app.unmount()
  })

  it('keeps the effort slider visible inside its narrowed wrapper', async () => {
    const { app, el } = await mountComposer()
    expect(el.querySelector('.chat-effort-slot .effort-picker')).toBeTruthy()
    app.unmount()
  })
})