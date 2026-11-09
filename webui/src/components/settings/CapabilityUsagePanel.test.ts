// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 8; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function mountPanel(payload: unknown, supported = true) {
  vi.resetModules()
  document.body.innerHTML = ''
  const call = vi.fn(async () => payload)
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({
      waitForConnection: vi.fn(async () => {}),
      supportsMethod: vi.fn(() => supported),
      call,
    }),
  }))

  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./CapabilityUsagePanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el, call }
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('CapabilityUsagePanel', () => {
  it('separates "installed" from "actually called" and flags selected-never-called', async () => {
    const { el, call } = await mountPanel({
      ok: true,
      windowDays: 30,
      capabilities: [
        // 最刺眼的一行：路由选中过 2 次，30 天一次没调用
        { id: 'skill:jiaozhen-factcheck', kind: 'skill', title: 'verify-before-claim', calls30d: 0, successes30d: 0, hitRate30d: null, selectionsTotal: 2 },
        { id: 'tool:bash', kind: 'tool', title: 'bash', calls30d: 12, successes30d: 11, hitRate30d: 11 / 12, selectionsTotal: 9 },
      ],
    })

    expect(call).toHaveBeenCalledWith('capability.router.usage', { days: 30 })
    const panel = el.querySelector('[data-testid="capability-usage-panel"]')!
    expect(panel).not.toBeNull()

    // 三个汇总数字：装载 2 / 调用过 1 / 选中但从未调用 1
    const stats = [...el.querySelectorAll('.cap-usage__stat-value')].map(n => n.textContent?.trim())
    expect(stats).toEqual(['2', '1', '1'])

    // 排序必须把「选中 2 次、调用 0 次」排在最前面（用户第一眼就该看到它）
    const firstRow = el.querySelector('.cap-usage__table tbody tr')!
    expect(firstRow.getAttribute('data-idle')).toBe('true')
    expect(firstRow.textContent).toContain('verify-before-claim')
    expect(firstRow.textContent).toContain('2')

    // 明确说出「选中过但一次没调用」，而不是只给个数字让人自己猜
    expect(el.textContent).toContain('Selected but never called')
  })

  it('does not claim "installed but unused" for capabilities that were never selected', async () => {
    const { el } = await mountPanel({
      ok: true,
      windowDays: 30,
      capabilities: [
        // 从未进入候选池：属于"不相关"，不该被算成"装了没用"
        { id: 'skill:never-routed', kind: 'skill', title: 'never-routed', calls30d: 0, selectionsTotal: 0 },
      ],
    })
    const stats = [...el.querySelectorAll('.cap-usage__stat-value')].map(n => n.textContent?.trim())
    expect(stats).toEqual(['1', '0', '0'])
    expect(el.textContent).not.toContain('Selected but never called:')
  })

  it('reports unsupported gateway instead of rendering an empty table', async () => {
    const { el } = await mountPanel({}, false)
    expect(el.querySelector('.cap-usage__table')).toBeNull()
    expect(el.querySelector('.cap-usage__notice')?.textContent).toContain('does not expose')
  })
})
