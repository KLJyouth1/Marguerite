// @vitest-environment happy-dom
import { createApp, nextTick } from 'vue'
import { describe, expect, it } from 'vitest'
import i18n from '@/i18n'
import RunModePanel from './RunModePanel.vue'

interface PanelProps {
  runMode?: 'safe' | 'full'
  allowedRunModes?: Array<'safe' | 'full'>
  safeSetupAvailable?: boolean
  runModeLocked?: boolean
  runModeLockMessage?: string
  collaborationMode?: 'plan' | 'default'
  planModeAvailable?: boolean
  planModeBusy?: boolean
  planModeDisabled?: boolean
  modelRoutingMode?: string
  modelRoutingSettingsBusy?: boolean
  approvalBypass?: boolean
  showNewBadge?: boolean
}

function mountPanel(props: PanelProps = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const emitted = {
    runMode: [] as string[],
    collaborationMode: [] as string[],
    modelRoutingMode: [] as string[],
    approvalBypass: [] as boolean[],
  }
  const app = createApp(RunModePanel, {
    runMode: props.runMode ?? 'safe',
    allowedRunModes: props.allowedRunModes ?? ['safe', 'full'],
    safeSetupAvailable: props.safeSetupAvailable ?? false,
    runModeLocked: props.runModeLocked ?? false,
    runModeLockMessage: props.runModeLockMessage ?? '',
    collaborationMode: props.collaborationMode ?? 'default',
    planModeAvailable: props.planModeAvailable ?? true,
    planModeBusy: props.planModeBusy ?? false,
    planModeDisabled: props.planModeDisabled ?? false,
    modelRoutingMode: props.modelRoutingMode ?? 'off',
    modelRoutingSettingsBusy: props.modelRoutingSettingsBusy ?? false,
    approvalBypass: props.approvalBypass ?? false,
    showNewBadge: props.showNewBadge ?? false,
    onSetRunMode: (m: string) => emitted.runMode.push(m),
    onSetCollaborationMode: (m: string) => emitted.collaborationMode.push(m),
    onSetModelRoutingMode: (m: string) => emitted.modelRoutingMode.push(m),
    onSetApprovalBypass: (enabled: boolean) => emitted.approvalBypass.push(enabled),
  })
  app.use(i18n)
  app.mount(el)
  return { app, el, emitted }
}

function chip(el: HTMLElement): HTMLButtonElement {
  const btn = el.querySelector<HTMLButtonElement>('.run-mode-panel__chip')
  expect(btn).not.toBeNull()
  return btn!
}

function popover(el: HTMLElement): HTMLElement {
  const node = el.querySelector<HTMLElement>('.run-mode-panel__popover')
  expect(node).not.toBeNull()
  return node!
}

function tierButton(el: HTMLElement, tier: string): HTMLButtonElement {
  const btn = popover(el).querySelector<HTMLButtonElement>(`.run-mode-panel__tier[data-tier="${tier}"]`)
  expect(btn).not.toBeNull()
  return btn!
}

async function openPanel(el: HTMLElement) {
  chip(el).click()
  await nextTick()
}

function elevationBlock(el: HTMLElement): HTMLElement | null {
  return el.querySelector<HTMLElement>('[data-testid="run-mode-elevation-confirm"]')
}

describe('RunModePanel', () => {
  it('summarises the chip as the derived permission tier followed by routing', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel({
      runMode: 'safe',
      collaborationMode: 'default',
      modelRoutingMode: 'omni_agent',
    })
    const label = chip(el).querySelector('.run-mode-panel__chip-label')?.textContent
    expect(label).toBe(`Sandboxed write · ${i18n.global.t('chat.composer.modeShort.omni')}`)
    app.unmount()
    el.remove()
  })

  it('adds a No approvals segment to the chip while approval bypass is on', () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel({
      runMode: 'full',
      collaborationMode: 'default',
      approvalBypass: true,
      modelRoutingMode: 'off',
    })
    const label = chip(el).querySelector('.run-mode-panel__chip-label')?.textContent
    expect(label).toBe(
      `Full access · ${i18n.global.t('chat.permissionTier.bypassShort')} · ${i18n.global.t('chat.composer.modeShort.off')}`,
    )
    app.unmount()
    el.remove()
  })

  it('marks plan as the read-only tier even when the run mode is full access', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel({ runMode: 'full', collaborationMode: 'plan' })
    await openPanel(el)
    expect(tierButton(el, 'readonly').getAttribute('aria-checked')).toBe('true')
    expect(tierButton(el, 'full').getAttribute('aria-checked')).toBe('false')
    app.unmount()
    el.remove()
  })

  it('hides the read-only tier when plan mode is unavailable', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel({ planModeAvailable: false })
    await openPanel(el)
    expect(popover(el).querySelectorAll('.run-mode-panel__tier')).toHaveLength(2)
    expect(popover(el).querySelector('.run-mode-panel__tier[data-tier="readonly"]')).toBeNull()
    app.unmount()
    el.remove()
  })

  it('switching to the read-only tier only asks for plan and needs no confirmation', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'full', collaborationMode: 'default' })
    await openPanel(el)

    tierButton(el, 'readonly').click()
    await nextTick()

    expect(emitted.collaborationMode).toEqual(['plan'])
    expect(emitted.runMode).toEqual([])
    expect(elevationBlock(el)).toBeNull()
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    app.unmount()
    el.remove()
  })

  it('lowers the tier from full access to sandboxed write without asking', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'full', collaborationMode: 'default' })
    await openPanel(el)

    tierButton(el, 'workspace').click()
    await nextTick()

    expect(emitted.runMode).toEqual(['safe'])
    expect(emitted.collaborationMode).toEqual([])
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    app.unmount()
    el.remove()
  })

  it('asks before elevating from the read-only tier to full access', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'safe', collaborationMode: 'plan' })
    await openPanel(el)

    tierButton(el, 'full').click()
    await nextTick()

    // 确认之前什么都不发，面板留着，并把目标档位的说明摆出来
    expect(emitted.runMode).toEqual([])
    expect(emitted.collaborationMode).toEqual([])
    const block = elevationBlock(el)
    expect(block).not.toBeNull()
    expect(block!.textContent).toContain(i18n.global.t('chat.permissionTier.full'))
    expect(block!.textContent).toContain(i18n.global.t('chat.composer.runModeFullDesc'))

    el.querySelector<HTMLButtonElement>('[data-testid="run-mode-elevation-ok"]')!.click()
    await nextTick()

    expect(emitted.collaborationMode).toEqual(['default'])
    expect(emitted.runMode).toEqual(['full'])
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    app.unmount()
    el.remove()
  })

  it('emits nothing when an elevation is cancelled', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'safe', collaborationMode: 'default' })
    await openPanel(el)

    tierButton(el, 'full').click()
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="run-mode-elevation-cancel"]')!.click()
    await nextTick()

    expect(emitted.runMode).toEqual([])
    expect(elevationBlock(el)).toBeNull()
    // 取消确认只是收回确认块，面板还开着
    expect(popover(el)).not.toBeNull()
    app.unmount()
    el.remove()
  })

  it('cancels a pending elevation on the first Escape and closes on the second', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'safe', collaborationMode: 'default' })
    await openPanel(el)
    tierButton(el, 'full').click()
    await nextTick()
    expect(elevationBlock(el)).not.toBeNull()

    popover(el).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(elevationBlock(el)).toBeNull()
    expect(popover(el)).not.toBeNull()

    popover(el).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    expect(emitted.runMode).toEqual([])
    app.unmount()
    el.remove()
  })

  it('asks before turning approval bypass on, and not before turning it off', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'full', collaborationMode: 'default' })
    await openPanel(el)
    const toggle = () => popover(el).querySelector<HTMLButtonElement>('.run-mode-panel__approval-toggle')!

    toggle().click()
    await nextTick()
    expect(emitted.approvalBypass).toEqual([])
    const block = elevationBlock(el)
    expect(block).not.toBeNull()
    expect(block!.textContent).toContain(i18n.global.t('chat.composer.approvalBypassDesc'))

    el.querySelector<HTMLButtonElement>('[data-testid="run-mode-elevation-ok"]')!.click()
    await nextTick()
    expect(emitted.approvalBypass).toEqual([true])
    app.unmount()
    el.remove()

    // 关闭旁路是降权：不问，直接发
    const off = mountPanel({ runMode: 'full', collaborationMode: 'default', approvalBypass: true })
    await openPanel(off.el)
    off.el.querySelector<HTMLButtonElement>('.run-mode-panel__approval-toggle')!.click()
    await nextTick()
    expect(off.emitted.approvalBypass).toEqual([false])
    expect(elevationBlock(off.el)).toBeNull()
    off.app.unmount()
    off.el.remove()
  })

  it('asks before leaving plan from the fine-grained plan radios', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ runMode: 'full', collaborationMode: 'plan' })
    await openPanel(el)

    const defaultOption = Array.from(el.querySelectorAll<HTMLButtonElement>('.run-mode-panel__plan-option'))
      .find(o => o.textContent?.includes('Default'))
    defaultOption?.click()
    await nextTick()

    expect(emitted.collaborationMode).toEqual([])
    expect(elevationBlock(el)).not.toBeNull()
    app.unmount()
    el.remove()
  })

  it('opens the unified popover with every section', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel()
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()

    chip(el).click()
    await nextTick()

    expect(el.querySelector('.run-mode-panel__popover')).not.toBeNull()
    expect(el.querySelectorAll('.run-mode-panel__tier')).toHaveLength(3)
    expect(el.querySelectorAll('.composer-run-mode__option')).toHaveLength(2)
    expect(el.querySelectorAll('.composer-model-routing__option')).toHaveLength(5)
    expect(el.querySelectorAll('.run-mode-panel__plan-option')).toHaveLength(2)
    app.unmount()
    el.remove()
  })

  it('emits setModelRoutingMode and closes', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ modelRoutingMode: 'off' })
    chip(el).click()
    await nextTick()

    const omni = Array.from(el.querySelectorAll<HTMLButtonElement>('.composer-model-routing__option'))
      .find(o => o.classList.contains('composer-model-routing__option--omni_agent'))
    omni?.click()
    await nextTick()

    expect(emitted.modelRoutingMode).toEqual(['omni_agent'])
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    app.unmount()
    el.remove()
  })

  it('emits setCollaborationMode and closes when choosing a plan', async () => {
    i18n.global.locale.value = 'en'
    const { app, el, emitted } = mountPanel({ collaborationMode: 'default' })
    chip(el).click()
    await nextTick()

    const plan = Array.from(el.querySelectorAll<HTMLButtonElement>('.run-mode-panel__plan-option'))
      .find(o => o.textContent?.includes('Plan'))
    plan?.click()
    await nextTick()

    expect(emitted.collaborationMode).toEqual(['plan'])
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    app.unmount()
    el.remove()
  })

  it('disables sandbox options (but not the chip) while the run mode is locked', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel({
      runModeLocked: true,
      runModeLockMessage: 'locked',
    })
    const c = chip(el)
    expect(c.disabled).toBe(false)
    expect(c.getAttribute('aria-describedby')).toBe('run-mode-panel-lock-tip')

    c.click()
    await nextTick()
    expect(el.querySelector('.run-mode-panel__lock-note')?.textContent?.trim()).toBe('locked')
    expect(el.querySelector<HTMLButtonElement>('.composer-run-mode__option')?.disabled).toBe(true)
    // 可写档位同样被锁，并给出同一句原因
    const workspace = tierButton(el, 'workspace')
    expect(workspace.disabled).toBe(true)
    expect(workspace.getAttribute('title')).toBe('locked')
    app.unmount()
    el.remove()
  })

  it('closes the popover on outside pointerdown', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel()
    chip(el).click()
    await nextTick()
    expect(el.querySelector('.run-mode-panel__popover')).not.toBeNull()

    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true, composed: true }))
    await nextTick()
    expect(el.querySelector('.run-mode-panel__popover')).toBeNull()
    app.unmount()
    el.remove()
  })

  // 回归（2026-10-24）：「运行模式与路由」最后一段内容缺失。
  // 两个子面板原本各自 `position: absolute`，塞进父面板的滚动盒后会再弹一层、
  // 逃出 max-height。契约：它们必须以内联形态渲染在 popover 内，且不再自带标题。
  it('renders both sub-panels inline inside the scrollable popover', async () => {
    i18n.global.locale.value = 'en'
    const { app, el } = mountPanel()
    chip(el).click()
    await nextTick()

    const panel = popover(el)
    const runMode = panel.querySelector('.composer-run-mode')!
    const routing = panel.querySelector('.composer-model-routing')!

    expect(runMode.classList.contains('is-inline')).toBe(true)
    expect(routing.classList.contains('is-inline')).toBe(true)
    // 内联形态不再重复渲染自己的标题/关闭按钮（父面板已有段标题）
    expect(runMode.querySelector('.composer-run-mode__head')).toBeNull()
    expect(routing.querySelector('.composer-model-routing__head')).toBeNull()
    // 五段都在同一个滚动容器里，顺序为 权限档位 → 执行模式 → PLAN → 审批旁路 → 模型路由
    const sections = Array.from(panel.querySelectorAll('.run-mode-panel__section'))
    expect(sections).toHaveLength(5)
    expect(sections[0].querySelectorAll('.run-mode-panel__tier')).toHaveLength(3)
    expect(sections[4].querySelectorAll('.composer-model-routing__option')).toHaveLength(5)
    app.unmount()
    el.remove()
  })
})
