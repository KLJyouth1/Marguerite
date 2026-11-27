// @vitest-environment happy-dom
// ReviewReportView 的契约测试：本视图只消费 review.diff / review.applyFix 两个
// RPC 方法。这里守住七件事：
//   1. ?session= → 透传 review.diff；无 session → 不发注定失败的 RPC，直接进入
//      「没有可审查的改动」空态（2026-11-02 A6 失败归因收口）；
//   2. 报告区块：统计四格 + issue 清单（file:line / rule / message / severity 文案键）；
//   3. 加载态：拉取期间生成按钮禁用并显示 review.loading；
//   4. 三态归因：网关断开 → review.state.gateway*；files_changed=0 → noChanges；
//      其余失败 → noResult。绝不把它们合并成一句「请确认网关已连接」；
//   5. 审查成功且 issues 为空 → 「审查通过」空态，而不是失败；
//   6. review.applyFix：载荷 { session, ids:[id] }；成功反馈 review.applied 并
//      自动重拉 review.diff；skipped 反馈 review.skipped + 原因且**不**重拉；
//      失败反馈 review.failed；提交中按钮禁用防重复；
//   7. 无 fix_patch 的 issue 只显示 review.noFix，不出「一键修」按钮。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const rpcMocks = vi.hoisted(() => ({
  call: vi.fn(),
  state: 'connected' as string | undefined,
  waitForConnection: vi.fn(async () => {
    rpcMocks.state = 'connected'
  }),
}))

// route.query 是本视图唯一的路由输入：用可变对象让每个用例自己决定带不带 session。
const routeState = vi.hoisted(() => ({
  query: {} as Record<string, unknown>,
}))

const routerMock = vi.hoisted(() => ({
  push: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpcMocks }))

vi.mock('vue-router', () => ({
  useRoute: () => routeState,
  useRouter: () => ({ push: routerMock.push }),
}))

const messages: Record<string, string> = {
  'review.title': 'Review report',
  'review.subtitle': 'Structured diff review',
  'review.generate': 'Generate report',
  'review.loading': 'Loading…',
  'review.export': 'Export markdown',
  'review.stat.files': 'files changed',
  'review.stat.additions': 'additions',
  'review.stat.deletions': 'deletions',
  'review.stat.issues': 'issues',
  'review.failed': 'Review action failed',
  'review.severity.error': 'Error',
  'review.severity.warn': 'Warning',
  'review.severity.info': 'Info',
  'review.applyFix': 'Apply fix',
  'review.noFix': 'No fix available',
  'review.applied': 'Fix applied',
  'review.skipped': 'Fix skipped',
  'review.state.gatewayTitle': 'Gateway not connected',
  'review.state.gatewayBody': 'Review needs the local gateway.',
  'review.state.openSettings': 'Open connection settings',
  'review.state.retry': 'Retry',
  'review.state.noChangesTitle': 'Nothing to review',
  'review.state.noChangesBody': 'No task is selected, or it has not written files yet.',
  'review.state.openTasks': 'Open task history',
  'review.state.noResultTitle': 'No review result',
  'review.state.noResultBody': 'The gateway is connected, but review returned no usable data.',
  'review.state.openEngine': 'Engine health',
  'review.state.passedTitle': 'Review passed',
  'review.state.passedBody': 'No rule matched this changeset.',
  'review.picker.label': 'Task',
  'review.picker.placeholder': 'Select a task to review',
  'review.picker.loading': 'Loading tasks…',
}

vi.mock('vue-i18n', async (importOriginal) => {
  const actual = await importOriginal<typeof import('vue-i18n')>()
  return {
    ...actual,
    useI18n: () => ({
      t: (key: string, params?: Record<string, unknown>) => {
        const raw = messages[key] ?? key
        if (!params) return raw
        return raw.replace(/\{(\w+)\}/g, (_match, name: string) => String(params[name] ?? ''))
      },
    }),
  }
})

import ReviewReportView from './ReviewReportView.vue'

let app: App<Element> | null = null

const flush = () => new Promise<void>((resolve) => setTimeout(resolve, 0))

/** review.diff 的默认报告载荷（两条 issue：i1 可修，i2 不可修）。 */
function reportPayload(overrides: Record<string, unknown> = {}) {
  return {
    session: 'agent:main:webchat:r1',
    stats: { files_changed: 2, additions: 12, deletions: 3, issues: 2 },
    issues: [
      {
        id: 'i1',
        file: 'src/a.ts',
        line: 10,
        severity: 'error',
        rule: 'null-deref',
        message: '可能空引用',
        suggestion: '加判空',
        fix_patch: '--- a/src/a.ts\n+++ b/src/a.ts',
      },
      {
        id: 'i2',
        file: 'src/b.ts',
        line: 22,
        severity: 'warn',
        rule: 'unused-var',
        message: '未使用变量',
      },
    ],
    ...overrides,
  }
}

async function mountView(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(ReviewReportView)
  app.mount(el)
  await flush()
  await flush()
  await nextTick()
  return el
}

/** 只统计 review.diff 调用：本视图现在还会读 sessions.list（任务选择器）。 */
function reviewCalls(): unknown[][] {
  return rpcMocks.call.mock.calls.filter(([method]) => method === 'review.diff')
}

function clickButton(el: HTMLElement, text: string): void {
  const btn = [...el.querySelectorAll('button')].find((b) => b.textContent?.includes(text))
  if (!btn) throw new Error(`找不到按钮: ${text}`)
  btn.click()
}

function issueItems(el: HTMLElement): HTMLElement[] {
  return [...el.querySelectorAll<HTMLElement>('.review-list .review-item')]
}

beforeEach(() => {
  routeState.query = { session: 'agent:main:webchat:r1' }
  rpcMocks.state = 'connected'
  routerMock.push.mockReset()
  rpcMocks.waitForConnection.mockReset()
  rpcMocks.waitForConnection.mockImplementation(async () => {
    rpcMocks.state = 'connected'
  })
  rpcMocks.call.mockReset()
  rpcMocks.call.mockImplementation(async (method: string) => {
    if (method === 'review.diff') return reportPayload()
    if (method === 'sessions.list') {
      return {
        sessions: [
          { key: 'agent:main:webchat:r1', title: 'Review target' },
          { key: 'agent:main:webchat:r2', title: 'Another task' },
        ],
      }
    }
    return {}
  })
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('ReviewReportView', () => {
  it('挂载即拉 review.diff（透传 ?session=）并渲染报告区块：统计 + issue 清单', async () => {
    const el = await mountView()

    expect(rpcMocks.call).toHaveBeenCalledWith('review.diff', {
      session: 'agent:main:webchat:r1',
    })
    // 统计四格
    expect(el.querySelector('.review-stats')?.textContent).toContain('12')
    expect(el.querySelector('.review-stats')?.textContent).toContain('additions')
    expect(el.querySelector('.review-stats')?.textContent).toContain('3')
    // issue 清单：file:line / rule / message / suggestion / severity 文案键
    const items = issueItems(el)
    expect(items).toHaveLength(2)
    expect(items[0].textContent).toContain('src/a.ts:10')
    expect(items[0].textContent).toContain('null-deref')
    expect(items[0].textContent).toContain('可能空引用')
    expect(items[0].textContent).toContain('加判空')
    expect(items[0].querySelector('.review-sev.is-error')?.textContent?.trim()).toBe('Error')
    expect(items[1].querySelector('.review-sev.is-warn')?.textContent?.trim()).toBe('Warning')
  })

  it('无 session：不发注定失败的 RPC，直接进入「没有可审查的改动」空态', async () => {
    routeState.query = {}
    const el = await mountView()

    expect(reviewCalls()).toHaveLength(0)
    expect(el.querySelector('[data-testid="review-no-changes"]')).toBeTruthy()
    expect(el.textContent).toContain('Nothing to review')
    expect(el.querySelector('.review-list')).toBeNull()
    expect(el.querySelector('.review-stats')).toBeNull()
    expect(el.querySelector('[role="alert"]')).toBeNull()
  })

  it('冷启动 connecting 不算「网关未连接」：等待握手后归因为无改动空态', async () => {
    routeState.query = {}
    rpcMocks.state = 'connecting'
    const el = await mountView()

    expect(rpcMocks.waitForConnection).toHaveBeenCalled()
    expect(reviewCalls()).toHaveLength(0)
    expect(el.querySelector('[data-testid="review-no-changes"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="review-gateway"]')).toBeNull()
  })

  it('网关断开：显示「网关未连接」并给出连接设置动作，而不是泛化成无改动', async () => {
    rpcMocks.call.mockRejectedValue(new Error('Cannot call review.diff: not connected (state: disconnected)'))
    rpcMocks.state = 'disconnected'
    const el = await mountView()

    const alert = el.querySelector('[role="alert"]')
    expect(alert, '网关失败必须可见（role=alert）').toBeTruthy()
    expect(el.textContent).toContain('Gateway not connected')
    expect(el.querySelector('[data-testid="review-gateway"]')).toBeTruthy()
    clickButton(el, 'Open connection settings')
    expect(routerMock.push).toHaveBeenCalledWith('/settings')
  })

  it('网关已连接但审查失败：归因为「没有拿到审查结果」，可重试并查看引擎健康', async () => {
    rpcMocks.call.mockRejectedValue(new Error('gateway offline'))
    const el = await mountView()

    expect(el.textContent).toContain('No review result')
    expect(el.querySelector('[data-testid="review-no-result"]')).toBeTruthy()
    expect(el.querySelector('.review-list')).toBeNull()
    expect(el.querySelector('.review-stats')).toBeNull()
    clickButton(el, 'Engine health')
    expect(routerMock.push).toHaveBeenCalledWith('/engine')
  })

  it('任务没有文件改动（files_changed=0）：归因为无改动空态，不是失败', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') {
        return reportPayload({ stats: { files_changed: 0, additions: 0, deletions: 0, issues: 0 }, issues: [] })
      }
      return {}
    })
    const el = await mountView()

    expect(el.querySelector('[data-testid="review-no-changes"]')).toBeTruthy()
    expect(el.textContent).toContain('Nothing to review')
    expect(el.querySelector('.review-list')).toBeNull()
    expect(el.querySelector('[role="alert"]')).toBeNull()
  })

  it('审查成功且 issues 为空：显示「审查通过」空态，导出按钮禁用', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') {
        return reportPayload({ stats: { files_changed: 1, additions: 3, deletions: 0, issues: 0 }, issues: [] })
      }
      return {}
    })
    const el = await mountView()

    expect(el.querySelector('[data-testid="review-passed"]')?.textContent).toContain('Review passed')
    expect(issueItems(el)).toHaveLength(0)
    const exportBtn = [...el.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Export markdown'),
    )!
    expect(exportBtn.disabled).toBe(true)
  })

  it('生成按钮加载态：拉取期间禁用并显示 review.loading，完成后恢复', async () => {
    let release!: (v: unknown) => void
    rpcMocks.call.mockImplementation(
      (method: string) =>
        new Promise((resolve) => {
          if (method === 'review.diff') {
            release = () => resolve(reportPayload())
          } else {
            resolve({})
          }
        }),
    )
    const el = await mountView()
    // 挂载触发的首次加载仍在挂起：生成按钮应处于加载态
    const generateBtn = [...el.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Loading…'),
    )!
    expect(generateBtn).toBeTruthy()
    expect(generateBtn.disabled).toBe(true)

    release(undefined)
    await flush()
    await flush()
    const restored = [...el.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Generate report'),
    )!
    expect(restored.disabled).toBe(false)
  })

  it('无 fix_patch 的 issue 只显示 review.noFix，不出一键修按钮', async () => {
    const el = await mountView()

    const items = issueItems(el)
    expect(items[0].querySelector('.review-fix')).toBeTruthy()
    expect(items[0].querySelector('.review-nofix')).toBeNull()
    expect(items[1].querySelector('.review-nofix')?.textContent).toContain('No fix available')
    expect(items[1].querySelector('.review-fix')).toBeNull()
  })

  it('applyFix 成功：载荷 { session, ids:[id] }，并自动重拉 review.diff 刷新报告', async () => {
    const el = await mountView()
    expect(reviewCalls()).toHaveLength(1)

    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') return reportPayload()
      if (method === 'review.applyFix') return { applied: ['i1'], skipped: [], failed: [] }
      return {}
    })
    clickButton(el, 'Apply fix')
    await flush()
    await flush()

    expect(rpcMocks.call).toHaveBeenCalledWith('review.applyFix', {
      session: 'agent:main:webchat:r1',
      ids: ['i1'],
    })
    // applied=true 时会 await load() 重拉最新报告；成功提示必须在重拉后恢复，
    // 不能被 load() 开头的 applyNote 清空操作抹掉。
    expect(el.querySelector('.review-note')?.textContent).toContain('Fix applied')
    expect(rpcMocks.call).toHaveBeenCalledWith('review.diff', {
      session: 'agent:main:webchat:r1',
    })
    expect(reviewCalls()).toHaveLength(2)
  })

  it('applyFix skipped：反馈 review.skipped + 原因，且不重拉 review.diff', async () => {
    const el = await mountView()
    expect(reviewCalls()).toHaveLength(1)

    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.applyFix') {
        return { applied: [], skipped: [{ id: 'i1', reason: 'file changed since review' }], failed: [] }
      }
      return {}
    })
    clickButton(el, 'Apply fix')
    await flush()
    await flush()

    const note = el.querySelector('.review-note')?.textContent ?? ''
    expect(note).toContain('Fix skipped')
    expect(note).toContain('file changed since review')
    // skipped 不是 applied：不能触发重拉
    expect(reviewCalls()).toHaveLength(1)
  })

  it('applyFix 失败：反馈 review.failed，不假成功', async () => {
    const el = await mountView()

    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.applyFix') throw new Error('patch rejected')
      return {}
    })
    clickButton(el, 'Apply fix')
    await flush()
    await flush()

    expect(el.querySelector('.review-note')?.textContent).toContain('Review action failed')
  })

  it('applyFix 业务失败（ok:false）：显示后端 error，不读取空 applied 数组', async () => {
    const el = await mountView()

    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.applyFix') return { ok: false, code: 'NOT_FOUND', error: 'issue no longer exists' }
      return {}
    })
    clickButton(el, 'Apply fix')
    await flush()
    await flush()

    expect(el.querySelector('.review-note')?.textContent).toContain('Review action failed')
    expect(el.querySelector('.review-note')?.textContent).toContain('issue no longer exists')
    expect(reviewCalls()).toHaveLength(1)
  })

  it('applyFix 落盘失败（failed[]）：显示真实错误而不是误报 skipped', async () => {
    const el = await mountView()

    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.applyFix') {
        return { ok: true, applied: [], skipped: [], failed: [{ id: 'i1', error: 'permission denied' }] }
      }
      return {}
    })
    clickButton(el, 'Apply fix')
    await flush()
    await flush()

    const note = el.querySelector('.review-note')?.textContent ?? ''
    expect(note).toContain('Review action failed')
    expect(note).toContain('permission denied')
    expect(note).not.toContain('Fix skipped')
    expect(reviewCalls()).toHaveLength(1)
  })

  it('applyFix 提交中：按钮禁用防重复提交，完成后恢复', async () => {
    const el = await mountView()

    let release!: (v: unknown) => void
    rpcMocks.call.mockImplementation(
      (method: string) =>
        new Promise((resolve) => {
          if (method === 'review.applyFix') {
            release = () => resolve({ applied: ['i1'], skipped: [], failed: [] })
          } else {
            resolve(reportPayload())
          }
        }),
    )
    clickButton(el, 'Apply fix')
    await nextTick()

    const fixingBtn = [...el.querySelectorAll('button')].find(
      (b) => b.getAttribute('disabled') !== null && b.textContent?.includes('Apply fix'),
    )
    expect(fixingBtn, '提交中必须禁用按钮').toBeTruthy()

    release(undefined)
    await flush()
    await flush()
    const restored = [...el.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Apply fix'),
    )!
    expect(restored.disabled).toBe(false)
  })

  it('任务选择器：列表来自 sessions.list，当前 ?session= 显示为已选项', async () => {
    const el = await mountView()
    const select = el.querySelector<HTMLSelectElement>('[data-testid="review-session-picker"]')!
    expect(select).toBeTruthy()
    expect(select.disabled).toBe(false)
    expect(rpcMocks.call).toHaveBeenCalledWith('sessions.list', {
      limit: 50,
      view: 'session-list-v1',
    })

    const values = [...select.options].map((opt) => opt.value)
    expect(values).toContain('agent:main:webchat:r1')
    expect(values).toContain('agent:main:webchat:r2')
    expect(select.value).toBe('agent:main:webchat:r1')
    expect(select.options[1].textContent?.trim()).toBe('Review target')
  })

  it('选择任务：更新 ?session= 深链并用新 key 重拉 review.diff', async () => {
    const el = await mountView()
    const select = el.querySelector<HTMLSelectElement>('[data-testid="review-session-picker"]')!

    select.value = 'agent:main:webchat:r2'
    select.dispatchEvent(new Event('change'))
    await flush()
    await flush()

    expect(routerMock.push).toHaveBeenCalledWith({
      path: '/review',
      query: { session: 'agent:main:webchat:r2' },
    })
    expect(rpcMocks.call).toHaveBeenLastCalledWith('review.diff', {
      session: 'agent:main:webchat:r2',
    })
  })

  it('深链 key 不在任务列表：仍作为已选项出现，深链行为不丢', async () => {
    routeState.query = { session: 'agent:main:webchat:deep' }
    const el = await mountView()
    const select = el.querySelector<HTMLSelectElement>('[data-testid="review-session-picker"]')!

    const values = [...select.options].map((opt) => opt.value)
    expect(values).toContain('agent:main:webchat:deep')
    expect(select.value).toBe('agent:main:webchat:deep')
    expect(rpcMocks.call).toHaveBeenCalledWith('review.diff', {
      session: 'agent:main:webchat:deep',
    })
  })

  it('任务列表读取失败：选择器降级为空，深链报告照常渲染', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'sessions.list') throw new Error('list unavailable')
      if (method === 'review.diff') return reportPayload()
      return {}
    })
    const el = await mountView()

    expect(el.querySelector('.review-stats')).toBeTruthy()
    const select = el.querySelector<HTMLSelectElement>('[data-testid="review-session-picker"]')!
    expect(select.disabled).toBe(true)
    expect(select.value).toBe('agent:main:webchat:r1')
  })
})

/** review.baseBranch 的成功载荷（一条 issue，base 审查不承诺补丁）。 */
function basePayload(overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    base: 'release/2.0',
    comparison: 'WORKTREE',
    mergeBase: 'abc1234',
    head: 'def5678',
    session: 'agent:main:webchat:r1',
    reviewedRange: { from: 'abc1234', to: 'def5678' },
    stats: { files_changed: 3, additions: 40, deletions: 5, issues: 1, skipped: 2 },
    issues: [
      {
        id: 'b1', file: 'src/x.ts', line: 7, severity: 'error', rule: 'no-any',
        message: '禁止 any', suggestion: '用具体类型', fix_patch: '',
      },
    ],
    notes: ['resolved via merge-base'],
    ...overrides,
  }
}

describe('ReviewReportView base branch comparison (review.baseBranch)', () => {
  it('透传 base+session，渲染 range / 五格统计（含 skipped）/ issue 清单 / notes', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') return reportPayload()
      if (method === 'review.baseBranch') return basePayload()
      return {}
    })
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="review-base-input"]')!
    input.value = 'release/2.0'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="review-base-compare"]')!.click()
    await flush()
    await flush()

    expect(rpcMocks.call).toHaveBeenCalledWith('review.baseBranch', {
      base: 'release/2.0',
      session: 'agent:main:webchat:r1',
    })
    const range = el.querySelector('[data-testid="review-base-range"]')!
    expect(range.textContent).toContain('release/2.0')
    expect(range.textContent).toContain('WORKTREE')
    expect(range.textContent).toContain('abc1234')
    expect(range.textContent).toContain('def5678')

    const cells = el.querySelectorAll('.review-stats--five .review-stat')
    expect(cells).toHaveLength(5)
    expect(cells[0].querySelector('b')?.textContent).toBe('3')
    expect(cells[1].querySelector('b')?.textContent).toBe('+40')
    expect(cells[2].querySelector('b')?.textContent).toBe('-5')
    expect(cells[3].querySelector('b')?.textContent).toBe('1')
    expect(cells[4].querySelector('b')?.textContent).toBe('2')
    expect(cells[4].textContent).toContain('skipped')

    const baseSection = el.querySelector('[data-testid="review-base-branch"]')!
    const baseItems = baseSection.querySelectorAll('.review-list .review-item')
    expect(baseItems).toHaveLength(1)
    expect(baseItems[0].textContent).toContain('src/x.ts:7')
    expect(baseItems[0].textContent).toContain('no-any')
    expect(baseItems[0].textContent).toContain('禁止 any')
    expect(baseItems[0].querySelector('.review-sev.is-error')?.textContent?.trim()).toBe('Error')
    // base 审查不承诺补丁：只显示 noFix，不出「一键修」按钮。
    expect(baseItems[0].querySelector('.review-nofix')?.textContent).toContain('No fix available')
    expect(baseItems[0].querySelector('.review-fix')).toBeNull()
    expect(el.querySelector('[data-testid="review-base-notes"]')?.textContent).toContain('resolved via merge-base')
    expect(el.querySelector('[data-testid="review-base-error"]')).toBeNull()
  })

  it('ok:false：显示 (code) error 且 role=alert，不渲染 range/统计', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') return reportPayload()
      if (method === 'review.baseBranch') return { ok: false, code: 'NOT_FOUND', error: 'base branch missing', issues: [] }
      return {}
    })
    const el = await mountView()
    el.querySelector<HTMLButtonElement>('[data-testid="review-base-compare"]')!.click()
    await flush()
    await flush()

    const error = el.querySelector('[data-testid="review-base-error"]')!
    expect(error.getAttribute('role')).toBe('alert')
    expect(error.textContent).toContain('(NOT_FOUND) base branch missing')
    expect(el.querySelector('[data-testid="review-base-range"]')).toBeNull()
    expect(el.querySelector('.review-stats--five')).toBeNull()
  })

  it('issues 为空：显示「审查通过」空态，而不是失败', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') return reportPayload()
      if (method === 'review.baseBranch') {
        return basePayload({ issues: [], stats: { files_changed: 1, additions: 2, deletions: 0, issues: 0, skipped: 0 } })
      }
      return {}
    })
    const el = await mountView()
    el.querySelector<HTMLButtonElement>('[data-testid="review-base-compare"]')!.click()
    await flush()
    await flush()

    expect(el.querySelector('[data-testid="review-base-passed"]')?.textContent).toContain('No rule matched')
    const baseSection = el.querySelector('[data-testid="review-base-branch"]')!
    expect(baseSection.querySelectorAll('.review-list .review-item')).toHaveLength(0)
    expect(el.querySelector('[data-testid="review-base-error"]')).toBeNull()
  })

  it('抛错：显示错误消息，不假成功', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'review.diff') return reportPayload()
      if (method === 'review.baseBranch') throw new Error('merge-base unavailable')
      return {}
    })
    const el = await mountView()
    el.querySelector<HTMLButtonElement>('[data-testid="review-base-compare"]')!.click()
    await flush()
    await flush()

    expect(el.querySelector('[data-testid="review-base-error"]')?.textContent).toContain('merge-base unavailable')
    expect(el.querySelector('[data-testid="review-base-range"]')).toBeNull()
  })
})
