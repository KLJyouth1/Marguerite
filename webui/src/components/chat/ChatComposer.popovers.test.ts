// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, reactive, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import ChatComposer from './ChatComposer.vue'

function pointerDown(target: EventTarget) {
  target.dispatchEvent(new Event('pointerdown', { bubbles: true, composed: true }))
}

/// 编排四面板（子智能体 / 团队 / 蜂群 / 模式能力）只有在传入 orchestration 时才渲染。
const ORCH = {
  form: 'single',
  agents: [],
  swarmOn: false,
  swarmSize: 3,
  modeKey: 'standard_doit',
  capabilities: [],
  confirmed: false,
}

async function mountComposer(overrides: Record<string, unknown> = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ChatComposer, {
    modelValue: '',
    'onUpdate:modelValue': () => {},
    attachments: [],
    busySendMode: 'queue',
    hasSendContent: false,
    isStreaming: false,
    isNewLanding: false,
    placeholder: 'Send a message',
    sendButtonTitle: 'Send',
    runMode: 'safe',
    allowedRunModes: ['safe', 'full'],
    modelRoutingMode: 'off',
    modelRoutingSettingsBusy: false,
    routerVisualEffectsEnabled: true,
    codingModeEnabled: false,
    codingModeSettingsBusy: false,
    voiceBusy: false,
    voiceRecording: false,
    voiceReady: true,
    runModeLocked: false,
    runModeLockMessage: '',
    ...overrides,
  })
  app.use(createPinia())
  app.use(i18n)
  const vm = app.mount(el) as unknown as { canCollapse: () => boolean }
  await nextTick()
  return { app: app as App<Element>, el, vm }
}

async function clickButton(el: HTMLElement, label: string) {
  const button = el.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)
  expect(button).toBeTruthy()
  button?.click()
  await nextTick()
}

async function clickMoreAction(el: HTMLElement, label: string) {
  await clickButton(el, 'More')
  expectPopover(el, '.chat-more-actions-menu', true)
  await clickButton(el, label)
}

function expectPopover(el: HTMLElement, selector: string, visible: boolean) {
  expect(Boolean(el.querySelector(selector))).toBe(visible)
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

describe('ChatComposer popovers', () => {
  it('stays in the document flow with no floating variant', async () => {
    const { app, el } = await mountComposer()
    const root = el.querySelector('.chat-composer')

    // 悬浮 composer 已删除：不再有 floating / docked 两套名字与行为对不上的分支。
    expect(root?.classList.contains('chat-composer--floating')).toBe(false)
    expect(root?.classList.contains('chat-composer--docked')).toBe(false)
    app.unmount()
  })

  it('requests expansion before pointer, focus, and input interactions', async () => {
    const expand = vi.fn()
    const { app, el } = await mountComposer({ collapsed: true, onExpand: expand })
    const textarea = el.querySelector<HTMLTextAreaElement>('.chat-textarea')!

    pointerDown(textarea)
    textarea.focus()
    textarea.dispatchEvent(new Event('beforeinput', { bubbles: true }))

    expect(expand).toHaveBeenCalledTimes(3)
    app.unmount()
  })

  it('prevents collapse while a composer control owns focus or a popover is open', async () => {
    const { app, el, vm } = await mountComposer()
    expect(vm.canCollapse()).toBe(true)

    const textarea = el.querySelector<HTMLTextAreaElement>('.chat-textarea')!
    textarea.focus()
    expect(vm.canCollapse()).toBe(true)
    textarea.blur()

    const more = el.querySelector<HTMLButtonElement>('button[aria-label="More"]')!
    more.focus()
    expect(vm.canCollapse()).toBe(false)
    more.blur()

    await clickButton(el, 'More')
    expect(vm.canCollapse()).toBe(false)
    pointerDown(document.body)
    await nextTick()
    more.blur()
    expect(vm.canCollapse()).toBe(true)
    app.unmount()
  })

  it('retains attachment DOM while the visual region retracts', async () => {
    const { app, el } = await mountComposer({
      collapsed: true,
      attachments: [{
        kind: 'inline',
        local_id: 1,
        name: 'synthetic.txt',
        mime: 'text/plain',
        size: 12,
        data: 'c3ludGhldGlj',
      }],
    })

    expect(el.querySelector('.attachment-chip__name')?.textContent).toBe('synthetic.txt')
    expect(el.querySelector('.chat-attachments')?.closest('.chat-collapse-region')).toBeTruthy()
    app.unmount()
  })

  it('shows an accessible Coding ON chip that requests disabling the global mode', async () => {
    const setCodingModeEnabled = vi.fn()
    const { app, el } = await mountComposer({
      codingModeEnabled: true,
      onSetCodingModeEnabled: setCodingModeEnabled,
    })

    const chip = el.querySelector<HTMLButtonElement>('.chat-coding-mode-chip')
    expect(chip?.textContent).toContain('Coding ON')
    expect(chip?.getAttribute('aria-label')).toBe('Disable Coding mode')
    chip?.click()
    await nextTick()
    expect(setCodingModeEnabled).toHaveBeenCalledWith(false)

    app.unmount()
  })

  it('hides the Coding mode chip while off and disables it during a pending update', async () => {
    const { app, el } = await mountComposer()
    expect(el.querySelector('.chat-coding-mode-chip')).toBeNull()
    app.unmount()

    const busy = await mountComposer({
      codingModeEnabled: true,
      codingModeSettingsBusy: true,
    })
    const chip = busy.el.querySelector<HTMLButtonElement>('.chat-coding-mode-chip')
    expect(chip?.disabled).toBe(true)
    expect(chip?.getAttribute('aria-busy')).toBe('true')
    busy.app.unmount()
  })

  it('preserves the original single stop control while streaming', async () => {
    const { app, el } = await mountComposer({
      isStreaming: true,
      canStop: true,
      hasSendContent: true,
    })

    expect(el.querySelector('.chat-busy-mode')).toBeNull()
    expect(el.querySelector('.chat-input-actions--right .btn--primary')).toBeNull()
    expect(el.querySelectorAll('.chat-input-actions--right .btn--danger')).toHaveLength(1)
    app.unmount()
  })

  it('closes the more-actions menu on outside pointerdown', async () => {
    const { app, el } = await mountComposer()

    await clickButton(el, 'More')
    expectPopover(el, '.chat-more-actions-menu', true)
    pointerDown(document.body)
    await nextTick()
    expectPopover(el, '.chat-more-actions-menu', false)

    app.unmount()
  })

  it.each([
    ['Run mode & routing', '.run-mode-panel__popover'],
  ])('closes %s on outside pointerdown', async (label, selector) => {
    const { app, el } = await mountComposer()

    await clickButton(el, label)
    expectPopover(el, selector, true)
    pointerDown(document.body)
    await nextTick()
    expectPopover(el, selector, false)

    app.unmount()
  })

  it('keeps the more-actions menu open when clicking inside it', async () => {
    const { app, el } = await mountComposer()

    await clickButton(el, 'More')
    const popover = el.querySelector<HTMLElement>('.chat-more-actions-menu')
    expect(popover).toBeTruthy()
    if (popover) pointerDown(popover)
    await nextTick()
    expectPopover(el, '.chat-more-actions-menu', true)

    app.unmount()
  })

  it('keeps only one composer popover open at a time', async () => {
    const { app, el } = await mountComposer()

    await clickButton(el, 'More')
    expectPopover(el, '.chat-more-actions-menu', true)
    expectPopover(el, '.run-mode-panel__popover', false)
    await clickButton(el, 'Run mode & routing')
    expectPopover(el, '.chat-more-actions-menu', false)
    expectPopover(el, '.run-mode-panel__popover', true)

    // 面板内同时承载沙箱/协作/模型路由三个维度
    expect(el.querySelector('.composer-run-mode')).toBeTruthy()
    expect(el.querySelector('.composer-model-routing')).toBeTruthy()

    await clickButton(el, 'More')
    expectPopover(el, '.run-mode-panel__popover', false)
    expectPopover(el, '.chat-more-actions-menu', true)

    app.unmount()
  })

  // 真机截图缺陷（模式与能力 + 执行模式与路由 同时挂在输入区上方互相叠压）。
  // 编排四面板此前是各自独立的 ref，只和 Add/More 互斥，彼此之间不互斥。
  it('keeps orchestration panels mutually exclusive with run-mode and with each other', async () => {
    const { app, el } = await mountComposer({ orchestration: ORCH })

    const modeBtn = el.querySelector<HTMLButtonElement>(
      '[data-testid="chat-orchestration-btn-mode"]',
    )!
    const teamBtn = el.querySelector<HTMLButtonElement>(
      '[data-testid="chat-orchestration-btn-team"]',
    )!

    // 1) 先开执行模式与路由，再开模式与能力 → 前者必须被抢占关闭
    await clickButton(el, 'Run mode & routing')
    expectPopover(el, '.run-mode-panel__popover', true)
    modeBtn.click()
    await nextTick()
    expectPopover(el, '.orch-mode', true)
    expectPopover(el, '.run-mode-panel__popover', false)

    // 2) 模式与能力 → 团队专家：同一时刻仍只有一个
    teamBtn.click()
    await nextTick()
    expectPopover(el, '.orch-popover', true)
    expect(el.querySelectorAll('.orch-popover')).toHaveLength(1)

    // 3) 再点同一个控件 = 关闭
    teamBtn.click()
    await nextTick()
    expect(el.querySelectorAll('.orch-popover')).toHaveLength(0)

    app.unmount()
  })

  it('closes every open popover when the composer collapses', async () => {
    const props = reactive({
      modelValue: '',
      'onUpdate:modelValue': () => {},
      attachments: [],
      busySendMode: 'queue',
      hasSendContent: false,
      isStreaming: false,
      isNewLanding: false,
      placeholder: 'Send a message',
      sendButtonTitle: 'Send',
      runMode: 'safe',
      allowedRunModes: ['safe', 'full'],
      modelRoutingMode: 'off',
      modelRoutingSettingsBusy: false,
      routerVisualEffectsEnabled: true,
      codingModeEnabled: false,
      codingModeSettingsBusy: false,
      voiceBusy: false,
      voiceRecording: false,
      voiceReady: true,
      runModeLocked: false,
      runModeLockMessage: '',
      collapsed: false,
    })
    const el = document.createElement('div')
    document.body.appendChild(el)
    const app = createApp({ render: () => h(ChatComposer, props as any) })
    app.use(createPinia())
  app.use(i18n)
    app.mount(el)
    await nextTick()

    const popovers = [
      ['Add', '.composer-add-menu'],
      ['More', '.chat-more-actions-menu'],
      ['Run mode & routing', '.run-mode-panel__popover'],
    ] as const
    for (const [label, selector] of popovers) {
      props.collapsed = false
      await nextTick()
      await clickButton(el, label)
      expectPopover(el, selector, true)

      props.collapsed = true
      await nextTick()
      expectPopover(el, selector, false)
    }

    // re-expanding keeps the menu closed
    props.collapsed = false
    await nextTick()
    expectPopover(el, '.chat-more-actions-menu', false)

    app.unmount()
  })

  it('shows a custom lock tooltip while the sandbox is locked (chip stays enabled for routing/plan)', async () => {
    const lockMessage = 'Run mode cannot be changed while a task is running.'
    const { app, el } = await mountComposer({
      runModeLocked: true,
      runModeLockMessage: lockMessage,
    })
    const chip = el.querySelector<HTMLButtonElement>('.run-mode-panel__chip')
    const tooltip = el.querySelector<HTMLElement>('[role="tooltip"]')

    expect(chip?.disabled).toBe(false)
    expect(chip?.getAttribute('aria-describedby')).toBe(tooltip?.id)
    expect(tooltip?.classList.contains('run-mode-panel__lock-tip')).toBe(true)
    expect(tooltip?.textContent?.trim()).toBe(lockMessage)

    // 展开后，沙箱分区展示锁定说明，但协作/路由仍可使用
    chip?.click()
    await nextTick()
    expectPopover(el, '.run-mode-panel__popover', true)
    expect(el.querySelector('.run-mode-panel__lock-note')?.textContent?.trim()).toBe(lockMessage)
    expect(el.querySelector('.composer-run-mode__option')?.hasAttribute('disabled')).toBe(true)

    app.unmount()
  })

  it('exports from the more-actions menu and closes the menu', async () => {
    let exports = 0
    const el = document.createElement('div')
    document.body.appendChild(el)
    const app = createApp(ChatComposer, {
      modelValue: '',
      'onUpdate:modelValue': () => {},
      attachments: [],
      busySendMode: 'queue',
      hasSendContent: false,
      isStreaming: false,
      isNewLanding: false,
      placeholder: 'Send a message',
      sendButtonTitle: 'Send',
      runMode: 'safe',
      allowedRunModes: ['safe', 'full'],
      modelRoutingMode: 'off',
      modelRoutingSettingsBusy: false,
      routerVisualEffectsEnabled: true,
      codingModeEnabled: false,
      codingModeSettingsBusy: false,
      voiceBusy: false,
      voiceRecording: false,
      voiceReady: true,
      onExportMarkdown: () => { exports += 1 },
    })
    app.use(createPinia())
  app.use(i18n)
    app.mount(el)
    await nextTick()

    await clickMoreAction(el, 'Export as Markdown')
    expect(exports).toBe(1)
    expectPopover(el, '.chat-more-actions-menu', false)

    app.unmount()
  })

  it('shows keepalive only when supported and enables it after the session is materialized', async () => {
    const unsupported = await mountComposer()
    await clickButton(unsupported.el, 'More')
    expect(unsupported.el.querySelector('[data-testid="chat-composer-action-keepalive"]')).toBeNull()
    unsupported.app.unmount()

    const openKeepalive = vi.fn()
    const draft = await mountComposer({
      promptCacheKeepaliveAvailable: true,
      promptCacheKeepaliveSessionReady: false,
      onOpenPromptCacheKeepalive: openKeepalive,
    })
    await clickButton(draft.el, 'More')
    const disabledAction = draft.el.querySelector<HTMLButtonElement>(
      '[data-testid="chat-composer-action-keepalive"]',
    )
    expect(disabledAction?.disabled).toBe(true)
    expect(disabledAction?.textContent).toContain('Available after the first message is sent')
    disabledAction?.click()
    expect(openKeepalive).not.toHaveBeenCalled()
    expectPopover(draft.el, '.chat-more-actions-menu', true)
    draft.app.unmount()

    const ready = await mountComposer({
      promptCacheKeepaliveAvailable: true,
      promptCacheKeepaliveSessionReady: true,
      onOpenPromptCacheKeepalive: openKeepalive,
    })
    await clickMoreAction(ready.el, 'Prompt cache keepalive')
    expect(openKeepalive).toHaveBeenCalledTimes(1)
    expectPopover(ready.el, '.chat-more-actions-menu', false)
    ready.app.unmount()
  })

  it('refreshes and shows the current keepalive state inside the existing menu', async () => {
    const refreshKeepalive = vi.fn()
    const { app, el } = await mountComposer({
      promptCacheKeepaliveAvailable: true,
      promptCacheKeepaliveSessionReady: true,
      promptCacheKeepaliveStatus: {
        enabled: true,
        ttlSeconds: 300,
        intervalSeconds: 240,
        idleTimeoutSeconds: 3_600,
        idleExpiresAt: Date.now() + 3_600_000,
        state: 'scheduled',
        reason: null,
        hasSnapshot: true,
        nextProbeAt: Date.now() + 240_000,
        lastProbeAt: null,
        lastCacheHitTokens: 0,
        provider: 'synthetic',
        model: 'synthetic-model',
      },
      onRefreshPromptCacheKeepalive: refreshKeepalive,
    })

    await clickButton(el, 'More')

    expect(refreshKeepalive).toHaveBeenCalledTimes(1)
    const action = el.querySelector<HTMLButtonElement>(
      '[data-testid="chat-composer-action-keepalive"]',
    )
    expect(action?.textContent).toContain('Scheduled')
    expect(action?.getAttribute('aria-label')).toBe('Prompt cache keepalive. Scheduled')
    expect(
      action?.querySelector('[data-state="scheduled"] .chat-more-actions-menu__status-dot'),
    ).toBeTruthy()
    app.unmount()
  })
})
