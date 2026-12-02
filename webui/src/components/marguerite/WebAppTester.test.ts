// @vitest-environment happy-dom
/**
 * WebAppTester.test.ts — 测试流程、断言列表、报告。
 *
 * 核心诚实断言：没有 runner 时绝不产生通过/失败；runner 抛错不编造
 * 报告；runner 返回的未知 id / 非法状态被丢弃或降级。
 *
 * Run: `npm run test:unit -- WebAppTester`（独立 harness，见 review/harness）。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import WebAppTester from './WebAppTester.vue'
import { mapRunnerResults, summarizeResults } from './webAppTester'
import type { AssertionResult, WebAppAssertion } from './webAppTester'

const ASSERTIONS: WebAppAssertion[] = [
  { id: 'nav', label: '页面可以打开', kind: 'navigation', expected: 'HTTP 200' },
  { id: 'title', label: '标题包含 Marguerite', kind: 'element', expected: 'Marguerite' },
  { id: 'console', label: '控制台无报错', kind: 'console' },
]

function mountTester(props: Record<string, unknown> = {}) {
  return mount(WebAppTester, {
    props: { targetUrl: 'http://localhost:4173/', assertions: ASSERTIONS, ...props },
    global: { plugins: [i18n] },
  })
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
})

describe('WebAppTester — 未接线时诚实', () => {
  it('没有 runner：显示未接线说明，运行后断言全部仍是“未跑”，无报告', async () => {
    const wrapper = mountTester()
    expect(wrapper.find('[data-testid="tester-not-wired"]').exists()).toBe(true)
    await wrapper.find('[data-testid="tester-run"]').trigger('click')
    expect(wrapper.find('[data-testid="tester-report"]').exists()).toBe(false)
    for (const a of ASSERTIONS) {
      expect(wrapper.find(`[data-testid="tester-assertion-status-${a.id}"]`).text()).toBe('未跑')
    }
    expect(wrapper.emitted('test-finished')).toEqual([[null]])
  })

  it('没有断言时运行按钮禁用', () => {
    const wrapper = mountTester({ assertions: [] })
    expect(wrapper.find('[data-testid="tester-run"]').attributes('disabled')).toBeDefined()
  })
})

describe('WebAppTester — 注入 runner 后真正跑', () => {
  it('runner 返回 1 通过 1 失败 1 未返回：报告如实汇总，未返回的算未跑', async () => {
    const runner = vi.fn(async () => [
      { id: 'nav', status: 'passed', actual: 'HTTP 200' },
      { id: 'title', status: 'failed', actual: 'Hello', message: '标题不符' },
    ])
    const wrapper = mountTester({ runner })
    await wrapper.find('[data-testid="tester-run"]').trigger('click')
    await flushPromises()
    expect(runner).toHaveBeenCalledTimes(1)
    expect(wrapper.find('[data-testid="tester-assertion-status-nav"]').text()).toBe('通过')
    expect(wrapper.find('[data-testid="tester-assertion-status-title"]').text()).toBe('失败')
    expect(wrapper.find('[data-testid="tester-assertion-status-console"]').text()).toBe('未跑')
    expect(wrapper.find('[data-testid="tester-report-summary"]').text()).toBe(
      '1 通过 · 1 失败 · 0 跳过 · 1 未跑',
    )
    expect(wrapper.find('[data-testid="tester-report-time"]').exists()).toBe(true)
  })

  it('runner 抛错：显示错误，不编造报告，断言回到未跑', async () => {
    const runner = vi.fn(async () => {
      throw new Error('browser driver unreachable (ECONNREFUSED)')
    })
    const wrapper = mountTester({ runner })
    await wrapper.find('[data-testid="tester-run"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="tester-error"]').text()).toContain(
      'browser driver unreachable',
    )
    expect(wrapper.find('[data-testid="tester-report"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="tester-assertion-status-nav"]').text()).toBe('未跑')
  })
})

describe('mapRunnerResults / summarizeResults — 纯函数', () => {
  it('未知 id 丢弃，非法状态降为未跑，重复 id 取第一项', () => {
    const mapped = mapRunnerResults(ASSERTIONS, [
      { id: 'nav', status: 'passed', actual: 'HTTP 200' },
      { id: 'ghost', status: 'passed' },
      { id: 'title', status: 'bogus-state' },
      { id: 'nav', status: 'failed' },
      'not-an-object',
      null,
    ])
    expect(mapped.get('nav')).toEqual({ id: 'nav', status: 'passed', actual: 'HTTP 200', message: undefined })
    expect(mapped.get('title')?.status).toBe('not-run')
    expect(mapped.has('ghost')).toBe(false)
    expect(mapped.size).toBe(2)
  })

  it('非数组输入返回空映射', () => {
    expect(mapRunnerResults(ASSERTIONS, { nope: true }).size).toBe(0)
    expect(mapRunnerResults(ASSERTIONS, null).size).toBe(0)
  })

  it('汇总：pending 不计入通过，只计未跑', () => {
    const mapped = new Map<string, AssertionResult>([
      ['nav', { id: 'nav', status: 'passed' }],
      ['title', { id: 'title', status: 'pending' }],
    ])
    const report = summarizeResults(ASSERTIONS, mapped)
    expect(report.passed).toBe(1)
    expect(report.failed).toBe(0)
    expect(report.skipped).toBe(0)
    expect(report.notRun).toBe(2) // pending + 缺失的 console
  })
})
