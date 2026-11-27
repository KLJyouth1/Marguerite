// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import TopbarStatusBand from './TopbarStatusBand.vue'

const apps: App[] = []

interface BandProps {
  connection?: 'ready' | 'connecting' | 'not_ready' | 'disconnected'
  model?: string | null
  runningCount?: number | null
  approvalCount?: number | null
  containerWidth?: number
  embedded?: boolean
  showModel?: boolean
}

function mountBand(props: BandProps = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const spies = {
    connection: vi.fn(),
    model: vi.fn(),
    running: vi.fn(),
    approvals: vi.fn(),
    status: vi.fn(),
  }
  const app = createApp(TopbarStatusBand, {
    ...props,
    onOpenConnection: spies.connection,
    onOpenModel: spies.model,
    onFilterRunning: spies.running,
    onOpenApprovals: spies.approvals,
    onOpenStatus: spies.status,
  })
  app.use(i18n)
  app.mount(el)
  apps.push(app)
  return { el, spies }
}

function band(el: HTMLElement): HTMLElement {
  return el.querySelector<HTMLElement>('[data-testid="topbar-status-band"]')!
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
  i18n.global.locale.value = 'en'
})

describe('TopbarStatusBand — 四件事与零信号', () => {
  it('full（容器 1180）：连接 + 模型 + 运行 + 审批全部可见', async () => {
    const { el } = await mountBand({
      connection: 'ready',
      model: 'DeepSeek V4.1 Flash',
      runningCount: 2,
      approvalCount: 2,
      containerWidth: 1180,
    })
    await nextTick()
    const root = band(el)
    expect(root.dataset.tier).toBe('full')
    expect(root.style.height).toBe('52px')
    expect(el.querySelector('[data-testid="status-band-connection"] .status-band__label')?.textContent)
      .toContain('Connected')
    expect(el.querySelector('[data-testid="status-band-model"]')?.textContent)
      .toContain('DeepSeek V4.1 Flash')
    expect(el.querySelector('[data-testid="status-band-running"]')?.textContent).toContain('2')
    expect(el.querySelector('[data-testid="status-band-approvals"]')?.textContent).toContain('2')
    expect(el.querySelector('[data-testid="status-band-summary"]')).toBeNull()
    expect(root.dataset.runningCount).toBe('2')
    expect(root.dataset.approvalCount).toBe('2')
  })

  it('计数数字是独立节点（标签与数字可分别设字号/字色）', async () => {
    const { el } = await mountBand({
      runningCount: 2,
      approvalCount: 3,
      containerWidth: 1180,
    })
    await nextTick()
    for (const [testid, expected] of [
      ['status-band-running', '2'],
      ['status-band-approvals', '3'],
    ] as const) {
      const num = el.querySelector<HTMLElement>(`[data-testid="${testid}"] .status-band__num`)
      const label = el.querySelector<HTMLElement>(`[data-testid="${testid}"] .status-band__label`)
      expect(num, `${testid} 应有 .status-band__num`).not.toBeNull()
      expect(num!.textContent).toBe(expected)
      expect(label!.textContent).not.toContain(expected)
      // 标签紧挨数字，且标签本身不是空串（文案模板取 `{count}` 前半段）。
      expect(num!.previousElementSibling).toBe(label)
      expect((label!.textContent ?? '').trim().length).toBeGreaterThan(0)
    }
  })

  it('零信号：运行 0 / 审批 0 时不渲染空徽标', async () => {
    const { el } = await mountBand({ containerWidth: 1180 })
    await nextTick()
    expect(el.querySelector('[data-testid="status-band-running"]')).toBeNull()
    expect(el.querySelector('[data-testid="status-band-approvals"]')).toBeNull()
    expect(el.querySelector('[data-testid="status-band-summary"]')).toBeNull()
  })

  it('未配置模型时显示「—」，不编造模型名', async () => {
    const { el } = await mountBand({ model: '   ', containerWidth: 1180 })
    await nextTick()
    expect(el.querySelector('[data-testid="status-band-model"]')?.textContent)
      .toContain('—')
  })

  it('运行数不可用（null）时显示「—」，不把未知伪装成 0', async () => {
    const { el } = await mountBand({ runningCount: null, containerWidth: 1180 })
    await nextTick()
    const chip = el.querySelector('[data-testid="status-band-running"]')
    expect(chip).not.toBeNull()
    expect(chip?.textContent).toContain('—')
    expect(band(el).dataset.runningCount).toBe('—')
  })

  it('审批数未知时 chip 保持中性，不把「未知」画成阻塞红色', async () => {
    const { el } = await mountBand({ approvalCount: null, containerWidth: 1180 })
    await nextTick()
    const chip = el.querySelector<HTMLElement>('[data-testid="status-band-approvals"]')
    expect(chip).not.toBeNull()
    expect(chip?.classList.contains('status-band__chip--unknown')).toBe(true)
    expect(chip?.textContent).toContain('—')
    expect(band(el).dataset.approvalCount).toBe('—')
  })

  it('嵌入真实顶栏时不再自带整档高度，只作为顶栏右侧的 chip 行', async () => {
    const { el } = await mountBand({ embedded: true, containerWidth: 1180 })
    await nextTick()
    const root = band(el)
    expect(root.classList.contains('status-band--embedded')).toBe(true)
    expect(root.style.height).toBe('')
  })
})

describe('TopbarStatusBand — compact / ultra 降级', () => {
  it('compact（容器 764）：模型只留图标，任务 + 审批合并为状态 N', async () => {
    const { el } = await mountBand({
      runningCount: 2,
      approvalCount: 2,
      containerWidth: 764,
    })
    await nextTick()
    const root = band(el)
    expect(root.dataset.tier).toBe('compact')
    expect(root.style.height).toBe('48px')
    // 连接保留文字
    expect(el.querySelector('[data-testid="status-band-connection"] .status-band__label')?.textContent)
      .toContain('Connected')
    // 模型按钮在，文字不在
    expect(el.querySelector('[data-testid="status-band-model"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="status-band-model"] .status-band__label')).toBeNull()
    // 独立运行/审批 chip 隐藏，合并为状态 N
    expect(el.querySelector('[data-testid="status-band-running"]')).toBeNull()
    expect(el.querySelector('[data-testid="status-band-approvals"]')).toBeNull()
    const summary = el.querySelector<HTMLElement>('[data-testid="status-band-summary"]')
    expect(summary).not.toBeNull()
    expect(summary?.textContent).toContain('4')
    expect(summary?.dataset.approvalCount).toBeUndefined() // 计数在根节点的 data 上
    expect(root.dataset.approvalCount).toBe('2')
  })

  it('compact 下运行数未知时，合并徽标同样显示「—」而不是 0', async () => {
    const { el } = await mountBand({ runningCount: null, containerWidth: 764 })
    await nextTick()
    const summary = el.querySelector<HTMLElement>('[data-testid="status-band-summary"]')
    expect(summary).not.toBeNull()
    expect(summary?.textContent).toContain('—')
    expect(summary?.getAttribute('aria-label')).toContain('—')
  })

  it('showModel=false：聊天路由已常驻模型指示时，顶栏不再重复渲染模型 chip', async () => {
    const { el } = await mountBand({
      model: 'deepseek-v4-flash · deepseek',
      showModel: false,
      containerWidth: 764,
    })
    await nextTick()
    expect(el.querySelector('[data-testid="status-band-model"]')).toBeNull()
    expect(el.querySelector('[data-testid="status-band-connection"]')).not.toBeNull()
  })

  it('ultra（容器 390）：连接只留点、模型隐藏、状态徽标保留审批计数', async () => {
    const { el } = await mountBand({
      runningCount: 0,
      approvalCount: 3,
      containerWidth: 390,
    })
    await nextTick()
    const root = band(el)
    expect(root.dataset.tier).toBe('ultra')
    expect(root.style.height).toBe('40px')
    expect(el.querySelector('[data-testid="status-band-connection"] .status-band__label')).toBeNull()
    expect(el.querySelector('[data-testid="status-band-model"]')).toBeNull()
    const summary = el.querySelector<HTMLElement>('[data-testid="status-band-summary"]')
    expect(summary).not.toBeNull()
    expect(summary?.classList.contains('is-blocking')).toBe(true)
    expect(root.dataset.approvalCount).toBe('3')
  })
})

describe('TopbarStatusBand — 交互', () => {
  it('四个状态与合并状态各自 emit', async () => {
    const { el, spies } = await mountBand({
      runningCount: 1,
      approvalCount: 1,
      containerWidth: 1180,
    })
    await nextTick()
    el.querySelector<HTMLElement>('[data-testid="status-band-connection"]')!.click()
    el.querySelector<HTMLElement>('[data-testid="status-band-model"]')!.click()
    el.querySelector<HTMLElement>('[data-testid="status-band-running"]')!.click()
    el.querySelector<HTMLElement>('[data-testid="status-band-approvals"]')!.click()
    expect(spies.connection).toHaveBeenCalledTimes(1)
    expect(spies.model).toHaveBeenCalledTimes(1)
    expect(spies.running).toHaveBeenCalledTimes(1)
    expect(spies.approvals).toHaveBeenCalledTimes(1)
  })

  it('compact 下合并状态 emit open-status', async () => {
    const { el, spies } = await mountBand({
      runningCount: 1,
      approvalCount: 1,
      containerWidth: 764,
    })
    await nextTick()
    el.querySelector<HTMLElement>('[data-testid="status-band-summary"]')!.click()
    expect(spies.status).toHaveBeenCalledTimes(1)
  })
})

describe('TopbarStatusBand — 容器宽实测（ResizeObserver）', () => {
  it('未传 containerWidth 时按元素实测宽切档位', async () => {
    class MockResizeObserver {
      static instances: MockResizeObserver[] = []
      callback: ResizeObserverCallback
      constructor(callback: ResizeObserverCallback) {
        this.callback = callback
        MockResizeObserver.instances.push(this)
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal('ResizeObserver', MockResizeObserver)

    const { el } = await mountBand({ runningCount: 1, approvalCount: 0 })
    await nextTick()
    const root = band(el)
    expect(root.dataset.tier).toBe('ultra') // 初始宽 0

    Object.defineProperty(root, 'clientWidth', { configurable: true, value: 764 })
    MockResizeObserver.instances[0]!.callback([], MockResizeObserver.instances[0] as unknown as ResizeObserver)
    await nextTick()
    expect(root.dataset.tier).toBe('compact')

    Object.defineProperty(root, 'clientWidth', { configurable: true, value: 1180 })
    MockResizeObserver.instances[0]!.callback([], MockResizeObserver.instances[0] as unknown as ResizeObserver)
    await nextTick()
    expect(root.dataset.tier).toBe('full')
  })
})
