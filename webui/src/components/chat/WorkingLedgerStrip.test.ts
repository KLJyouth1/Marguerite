// @vitest-environment happy-dom

import { afterEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'

import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import type { WorkingLedgerData, WorkingLedgerSnapshot } from '@/composables/chat/useWorkingLedger'
import WorkingLedgerStrip from './WorkingLedgerStrip.vue'

const apps: App<Element>[] = []

function snapshot(overrides: Partial<WorkingLedgerData> = {}): WorkingLedgerSnapshot {
  return {
    session: 's1',
    turnSeq: 1,
    atMs: 0,
    rendered: '',
    ledger: {
      passTier: 'loop',
      status: 'gate_passed',
      goal: '修复 src/lib.rs 的空指针',
      core: ['完成声明须有可核验证据'],
      verified: [{ checker: 'completion_gate', summary: '最终回复含实质内容', coverage: '最终回复' }],
      open: [],
      next: null,
      coverage: null,
      ...overrides,
    },
  }
}

async function mountStrip(ledger: WorkingLedgerSnapshot | null): Promise<HTMLElement> {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    setup: () => () => h(WorkingLedgerStrip, { ledger }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await nextTick()
  return host
}

function text(host: HTMLElement, testId: string): string {
  return host.querySelector(`[data-testid="${testId}"]`)?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
}

async function useChinese(): Promise<void> {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('WorkingLedgerStrip', () => {
  it('renders nothing without a ledger (fast turns, new sessions)', async () => {
    const host = await mountStrip(null)
    expect(host.querySelector('[data-testid="working-ledger"]')).toBeNull()
  })

  it('stays collapsed with status and check count, then expands into five slots', async () => {
    await useChinese()
    const host = await mountStrip(snapshot())

    const strip = host.querySelector('[data-testid="working-ledger"]')
    expect(strip?.getAttribute('data-status')).toBe('gate_passed')
    expect(host.querySelector('[data-testid="working-ledger-panel"]')).toBeNull()
    expect(text(host, 'working-ledger-status')).toBe('门禁通过')
    expect(text(host, 'working-ledger-tier')).toBe('深研档')
    expect(text(host, 'working-ledger-verified-count')).toBe('核验 1 项')
    expect(host.querySelector('[data-testid="working-ledger-open"]')).toBeNull()

    const toggle = host.querySelector<HTMLButtonElement>('[data-testid="working-ledger-toggle"]')
    expect(toggle?.getAttribute('aria-expanded')).toBe('false')
    toggle?.click()
    await nextTick()

    expect(toggle?.getAttribute('aria-expanded')).toBe('true')
    const panel = host.querySelector<HTMLElement>('[data-testid="working-ledger-panel"]')
    expect(panel?.id).toBe(toggle?.getAttribute('aria-controls'))
    expect(text(host, 'working-ledger-goal')).toBe('修复 src/lib.rs 的空指针')
    expect(panel?.textContent).toContain('完成声明须有可核验证据')
    expect(panel?.textContent).toContain('completion_gate')
    expect(text(host, 'working-ledger-next')).toBe('无')
    // 门禁放行必须自带「不等于已核验」的说明。
    expect(text(host, 'working-ledger-note')).toContain('门禁放行不等于独立核验')
  })

  it('shows contract coverage, open items and the next step once a contract exists', async () => {
    await useChinese()
    const host = await mountStrip(
      snapshot({
        status: 'partial',
        coverage: { verified: 1, required: 3 },
        open: ['测试结果：缺少独立复核'],
        next: '补齐证据：测试结果',
      }),
    )

    expect(text(host, 'working-ledger-status')).toBe('部分核验')
    expect(text(host, 'working-ledger-coverage')).toBe('验收点 1/3')
    expect(text(host, 'working-ledger-open')).toBe('未解 1')
    // 有契约覆盖时不再显示「核验 n 项」这个较弱的计数。
    expect(host.querySelector('[data-testid="working-ledger-verified-count"]')).toBeNull()

    host.querySelector<HTMLButtonElement>('[data-testid="working-ledger-toggle"]')?.click()
    await nextTick()
    expect(text(host, 'working-ledger-next')).toBe('补齐证据：测试结果')
    expect(host.querySelector('[data-testid="working-ledger-note"]')).toBeNull()
  })

  it('labels a blocked turn as blocked', async () => {
    await useChinese()
    const host = await mountStrip(
      snapshot({ status: 'blocked', verified: [], open: ['声称的产物未通过核验'], next: '修正未通过核验的产物' }),
    )
    expect(host.querySelector('[data-testid="working-ledger"]')?.getAttribute('data-status')).toBe('blocked')
    expect(text(host, 'working-ledger-status')).toBe('被阻断')
    expect(text(host, 'working-ledger-open')).toBe('未解 1')
    expect(host.querySelector('[data-testid="working-ledger-verified-count"]')).toBeNull()
  })

  it('collapses again on a second click', async () => {
    await useChinese()
    const host = await mountStrip(snapshot())
    const toggle = host.querySelector<HTMLButtonElement>('[data-testid="working-ledger-toggle"]')
    toggle?.click()
    await nextTick()
    expect(host.querySelector('[data-testid="working-ledger-panel"]')).not.toBeNull()
    toggle?.click()
    await nextTick()
    expect(host.querySelector('[data-testid="working-ledger-panel"]')).toBeNull()
  })
})
