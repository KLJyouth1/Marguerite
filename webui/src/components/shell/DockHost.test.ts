// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import DockHost from './DockHost.vue'
import type { ShellDockMode } from '@/composables/shell/shellLayout'
import type { ShellDockTab } from '@/stores/shellLayout'

const apps: App[] = []

interface DockProps {
  mode?: ShellDockMode
  tab?: ShellDockTab
  containerWidth: number
  containerHeight: number
  topbarHeight?: number
  shortcutHint?: string
  ariaKeyshortcuts?: string
  project?: string
  branch?: string
  runningCount?: number
  connection?: 'ready' | 'connecting' | 'not_ready' | 'disconnected' | null
}

function mountDock(props: DockProps) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const onMode = vi.fn()
  const onTab = vi.fn()
  const app = createApp(DockHost, {
    ...props,
    'onUpdate:mode': onMode,
    'onUpdate:tab': onTab,
  })
  app.use(i18n)
  app.mount(el)
  apps.push(app)
  return { el, onMode, onTab }
}

function dock(el: HTMLElement): HTMLElement {
  return el.querySelector<HTMLElement>('[data-testid="dock-host"]')!
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('DockHost — 三态高度', () => {
  it('hidden：高度 0、inert、aria-hidden，不可聚焦', async () => {
    const { el } = await mountDock({
      mode: 'hidden',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    const root = dock(el)
    expect(root.dataset.mode).toBe('hidden')
    expect(root.style.height).toBe('0px')
    expect(root.getAttribute('aria-hidden')).toBe('true')
    expect(root.hasAttribute('inert')).toBe(true)
    expect(el.querySelector('[data-testid="dock-body"]')).toBeNull()
  })

  it('compact：高度精确 32，标签与内容区隐藏', async () => {
    const { el } = await mountDock({
      mode: 'compact',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    const root = dock(el)
    expect(root.dataset.mode).toBe('compact')
    expect(root.style.height).toBe('32px')
    expect(root.getAttribute('aria-hidden')).toBeNull()
    expect(root.hasAttribute('inert')).toBe(false)
    expect(el.querySelector('[data-testid="dock-tab-terminal"]')).toBeNull()
    expect(el.querySelector('[data-testid="dock-body"]')).toBeNull()
    expect(el.querySelector('[data-testid="dock-hint"]')).not.toBeNull()
  })

  it('expanded：高度 200，内容槽与三个标签可见', async () => {
    const { el } = await mountDock({
      mode: 'expanded',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    const root = dock(el)
    expect(root.dataset.mode).toBe('expanded')
    expect(root.style.height).toBe('200px')
    expect(root.dataset.dockHeight).toBe('200')
    expect(el.querySelector('[data-testid="dock-body"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="dock-tab-terminal"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="dock-tab-logs"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="dock-tab-queue"]')).not.toBeNull()
    expect(el.querySelector('[role="tabpanel"]')?.textContent)
      .toContain('terminal / logs / run queue')
  })
})

describe('DockHost — 高度保护（由 shellLayout 计算，不由 CSS 硬压）', () => {
  it('1024×600 展开被拒：保持 32，并显示「窗口高度不足」', async () => {
    const { el } = await mountDock({
      mode: 'expanded',
      containerWidth: 1024,
      containerHeight: 600,
      topbarHeight: 48,
    })
    await nextTick()
    const root = dock(el)
    expect(root.dataset.mode).toBe('compact')
    expect(root.style.height).toBe('32px')
    expect(root.dataset.refused).toBe('true')
    expect(el.querySelector('[data-testid="dock-refused"]')?.textContent)
      .toContain('too small')
    expect(el.querySelector('[data-testid="dock-body"]')).toBeNull()
  })

  it('1024×680 展开被压缩到 152，并标注「高度受限」', async () => {
    const { el } = await mountDock({
      mode: 'expanded',
      containerWidth: 1024,
      containerHeight: 680,
      topbarHeight: 48,
    })
    await nextTick()
    const root = dock(el)
    expect(root.dataset.mode).toBe('expanded')
    expect(root.style.height).toBe('152px')
    expect(root.dataset.compressed).toBe('true')
    expect(el.querySelector('[data-testid="dock-compressed"]')?.textContent)
      .toContain('Height limited')
    expect(el.querySelector('[data-testid="dock-body"]')).not.toBeNull()
  })
})

describe('DockHost — 交互与 ARIA', () => {
  it('头部切换在 compact ↔ expanded 之间', async () => {
    const { el, onMode } = await mountDock({
      mode: 'compact',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    el.querySelector<HTMLElement>('[data-testid="dock-toggle"]')!.click()
    expect(onMode).toHaveBeenCalledWith('expanded')
  })

  it('展开态点击头部回到 compact；展开被拒时点击也回 compact', async () => {
    const expanded = await mountDock({
      mode: 'expanded',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    expanded.el.querySelector<HTMLElement>('[data-testid="dock-toggle"]')!.click()
    expect(expanded.onMode).toHaveBeenCalledWith('compact')

    const refused = await mountDock({
      mode: 'expanded',
      containerWidth: 1024,
      containerHeight: 600,
      topbarHeight: 48,
    })
    await nextTick()
    refused.el.querySelector<HTMLElement>('[data-testid="dock-toggle"]')!.click()
    expect(refused.onMode).toHaveBeenCalledWith('compact')
  })

  it('关闭按钮直接到 hidden', async () => {
    const { el, onMode } = await mountDock({
      mode: 'expanded',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    el.querySelector<HTMLElement>('[data-testid="dock-close"]')!.click()
    expect(onMode).toHaveBeenCalledWith('hidden')
  })

  it('三个标签可切换且同步 aria-selected', async () => {
    const { el, onTab } = await mountDock({
      mode: 'expanded',
      tab: 'terminal',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    expect(el.querySelector('[data-testid="dock-tab-terminal"]')?.getAttribute('aria-selected')).toBe('true')
    expect(el.querySelector('[data-testid="dock-tab-logs"]')?.getAttribute('aria-selected')).toBe('false')

    el.querySelector<HTMLElement>('[data-testid="dock-tab-logs"]')!.click()
    expect(onTab).toHaveBeenCalledWith('logs')

    el.querySelector<HTMLElement>('[data-testid="dock-tab-queue"]')!.click()
    expect(onTab).toHaveBeenCalledWith('queue')
  })

  it('aria-expanded / aria-keyshortcuts / aria-controls 正确', async () => {
    const { el } = await mountDock({
      mode: 'expanded',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    const toggle = el.querySelector<HTMLElement>('[data-testid="dock-toggle"]')!
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
    expect(toggle.getAttribute('aria-controls')).toBe('dock-host-body')
    expect(toggle.getAttribute('aria-keyshortcuts')).toBe('Control+J')
    expect(el.querySelector('[data-testid="dock-body"]')?.id).toBe('dock-host-body')
  })

  it('自定义快捷键提示与 ARIA 同步', async () => {
    const { el } = await mountDock({
      mode: 'compact',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
      shortcutHint: '⌘J 展开/收起',
      ariaKeyshortcuts: 'Meta+J',
    })
    await nextTick()
    expect(el.querySelector('[data-testid="dock-hint"]')?.textContent).toContain('⌘J')
    expect(el.querySelector('[data-testid="dock-toggle"]')?.getAttribute('aria-keyshortcuts')).toBe('Meta+J')
  })

  it('项目 / 分支 / 运行中 / 连接态按信号显示', async () => {
    const { el } = await mountDock({
      mode: 'compact',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
      project: 'Marguerite',
      branch: 'master',
      runningCount: 2,
      connection: 'ready',
    })
    await nextTick()
    expect(el.querySelector('[data-testid="dock-project"]')?.textContent).toContain('Marguerite')
    expect(el.querySelector('[data-testid="dock-branch"]')?.textContent).toContain('master')
    expect(el.querySelector('[data-testid="dock-running"]')?.textContent).toContain('2')
    expect(el.querySelector('[data-testid="dock-connection"]')?.textContent).toContain('Connected')
    // 有运行中任务时不显示「未开始」空态。
    expect(el.querySelector('[data-testid="dock-idle"]')).toBeNull()
  })

  it('零任务时显示可读的「未开始」空态，而不是一片空白', async () => {
    const { el } = await mountDock({
      mode: 'compact',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
      runningCount: 0,
      connection: 'ready',
    })
    await nextTick()
    const idle = el.querySelector('[data-testid="dock-idle"]')
    expect(idle).not.toBeNull()
    expect(idle?.textContent).toContain('Not started')
    expect(idle?.getAttribute('title')).toContain('Ctrl+J')
  })

  it('上拉入口：可见按钮带 aria-controls / aria-keyshortcuts，点击 emit open-pull-up', async () => {
    const el = document.createElement('div')
    document.body.appendChild(el)
    const onPullUp = vi.fn()
    const app = createApp(DockHost, {
      mode: 'compact',
      containerWidth: 1440,
      containerHeight: 900,
      topbarHeight: 52,
      pullUpShortcutHint: '⌘⇧J 上拉',
      pullUpAriaKeyshortcuts: 'Meta+Shift+J',
      'onOpen-pull-up': onPullUp,
    })
    app.use(i18n)
    app.mount(el)
    apps.push(app)
    await nextTick()
    const button = el.querySelector<HTMLElement>('[data-testid="dock-pullup"]')!
    expect(button).not.toBeNull()
    expect(button.getAttribute('aria-controls')).toBe('shell-bottom-sheet')
    expect(button.getAttribute('aria-keyshortcuts')).toBe('Meta+Shift+J')
    expect(button.getAttribute('aria-expanded')).toBe('false')
    button.click()
    expect(onPullUp).toHaveBeenCalledTimes(1)
  })

  it('窄容器隐藏快捷键提示，避免与关闭按钮互压', async () => {
    const { el } = await mountDock({
      mode: 'compact',
      containerWidth: 640,
      containerHeight: 900,
      topbarHeight: 52,
    })
    await nextTick()
    expect(dock(el).classList.contains('is-narrow')).toBe(true)
    expect(el.querySelector('[data-testid="dock-hint"]')).not.toBeNull()
    expect(dock(el).classList.contains('is-narrow')).toBe(true)
  })
})
