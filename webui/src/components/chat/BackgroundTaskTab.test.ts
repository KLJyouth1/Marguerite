// @vitest-environment happy-dom
import { createApp, h, nextTick, ref, type App } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import i18n from '@/i18n'
import BackgroundTaskTab from './BackgroundTaskTab.vue'
import RightSidebar from './RightSidebar.vue'
import type {
  OrchestrationMember,
  OrchestrationRun,
  OrchestrationToolRow,
} from '@/composables/chat/useOrchestrationRuns'
import type { TaskGate, TaskStep } from '@/types/rpc'
import { useTaskWorkspaceStore } from '@/composables/task/useTaskWorkspace'
import { useRpcStore } from '@/stores/rpc'
import { SHELL_RIGHT_STORAGE_KEY } from '@/stores/shellLayout'

const TABS_KEY = 'marguerite-right-sidebar-tabs'
const apps: App[] = []

function runFixture(overrides: Partial<OrchestrationRun> = {}): OrchestrationRun {
  return {
    runId: 'run-1',
    form: 'swarm',
    goal: 'rewrite the panel',
    status: 'running',
    startedAtMs: 1000,
    endedAtMs: null,
    memberEstimate: 0,
    members: [],
    synthesizing: false,
    reply: '',
    error: '',
    notice: null,
    ...overrides,
  }
}

function memberFixture(overrides: Partial<OrchestrationMember> = {}): OrchestrationMember {
  return {
    id: 'm1',
    role: 'coder',
    roleLabel: 'Coder',
    task: '',
    status: 'running',
    startedAtMs: 2000,
    elapsedMs: null,
    summary: '',
    tools: [],
    ...overrides,
  }
}

function toolFixture(overrides: Partial<OrchestrationToolRow> = {}): OrchestrationToolRow {
  return {
    id: 'tool-1',
    tool: 'shell_exec',
    argsPreview: '',
    outputPreview: '',
    status: 'running',
    elapsedMs: null,
    at: '12:00:01',
    ...overrides,
  }
}

function stepFixture(overrides: Partial<TaskStep> = {}): TaskStep {
  return {
    id: 's1',
    role: 'research',
    title: 'Gather sources',
    kind: 'Research',
    targetPath: null,
    dependsOn: [],
    status: 'done',
    elapsedMs: 1234,
    ...overrides,
  }
}

function gateFixture(overrides: Partial<TaskGate> = {}): TaskGate {
  return {
    searchValid: true,
    artifactsComplete: false,
    missing: ['report.html'],
    verdict: 'partial',
    ...overrides,
  }
}

function mountTab(props: Record<string, unknown>) {
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(BackgroundTaskTab, props as never)
  app.use(i18n)
  app.mount(root)
  apps.push(app)
  return { app, root }
}

beforeEach(() => {
  setActivePinia(createPinia())
  const rpc = useRpcStore()
  ;(rpc as unknown as {
    call: (method: string, params?: Record<string, unknown>) => Promise<unknown>
  }).call = async () => ({})
  ;(rpc as unknown as {
    on: (event: string, handler: (...args: unknown[]) => void) => () => void
  }).on = () => () => {}
  i18n.global.locale.value = 'en'
  i18n.global.mergeLocaleMessage('en', {
    chat: {
      // RightSidebar 的「更多」入口标签（正式文案随 locale 步骤进 en.json；
      // 这里先合并，保证接线测试不依赖施工顺序）。
      rightSidebar: { tabs: { bgTasks: 'Background tasks' } },
      bgTasks: {
        runsHeading: 'Runs',
        pipelineHeading: 'Pipeline',
        artifactsHeading: 'Artifacts',
        changesHeading: 'Changes',
        empty: 'No background tasks yet.',
        artifactsEmpty: 'No artifacts yet.',
        changesEmpty: 'No changes yet.',
        runRunning: 'Running {s}s',
        runCompleted: 'Done',
        runFailed: 'Failed',
        runPartial: 'Done with {n} failed',
        runProgressLabel: '{done}/{total}',
        taskStatus: { running: 'Running', completed: 'Done', partial: 'Partial', failed: 'Failed' },
        stepStatus: { pending: 'Pending', in_progress: 'In progress', done: 'Done', failed: 'Failed' },
        gate: { pass: 'Gate pass', partial: 'Gate partial', fail: 'Gate fail' },
      },
    },
  })
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  localStorage.removeItem(TABS_KEY)
  localStorage.removeItem(SHELL_RIGHT_STORAGE_KEY)
  vi.unstubAllGlobals()
})

describe('BackgroundTaskTab · run cards', () => {
  it('shows an honest empty state when nothing is running', () => {
    const { root } = mountTab({ runs: [], artifacts: [], changes: [] })
    const empty = root.querySelector('[data-testid="bg-tasks-empty"]')
    expect(empty?.textContent).toContain('No background tasks yet.')
    expect(root.querySelectorAll('[data-testid^="bg-task-run"], .bg-task').length).toBe(0)
  })

  it('running badge ticks from the parent-provided now (no own interval)', async () => {
    const root = document.createElement('div')
    document.body.appendChild(root)
    const now = ref(43000)
    const app = createApp({
      render: () => h(BackgroundTaskTab, {
        runs: [runFixture()], now: now.value, artifacts: [], changes: [],
      }),
    })
    app.use(i18n)
    app.mount(root)
    apps.push(app)
    const badge = root.querySelector('[data-testid="bg-task-status"]')
    expect(badge?.textContent).toContain('Running 42s')
    now.value = 103000
    await nextTick()
    expect(root.querySelector('[data-testid="bg-task-status"]')?.textContent).toContain('Running 102s')
  })

  it('completed runs report the true total from endedAtMs, not the wall clock', () => {
    const { root } = mountTab({
      runs: [runFixture({ status: 'completed', endedAtMs: 21000 })],
      now: 999000,
    })
    expect(root.querySelector('[data-testid="bg-task-status"]')?.textContent).toContain('Done 20s')
  })

  it('completed-with-errors runs are surfaced as partial, not green', () => {
    const { root } = mountTab({
      runs: [runFixture({
        status: 'completed',
        endedAtMs: 9000,
        members: [
          { id: 'm1', role: 'r', roleLabel: 'R', task: '', status: 'ok', startedAtMs: 0, elapsedMs: 1, summary: '', tools: [] },
          { id: 'm2', role: 'r', roleLabel: 'R', task: '', status: 'error', startedAtMs: 0, elapsedMs: 1, summary: '', tools: [] },
        ],
      })],
      now: 5000,
    })
    expect(root.querySelector('[data-testid="bg-task-status"]')?.textContent).toContain('Done with 1 failed')
  })

  it('D11 honesty: untruthful denominator stays indeterminate (no percent, no aria values)', () => {
    const { root } = mountTab({
      runs: [runFixture({
        memberEstimate: 4,
        members: [
          { id: 'm1', role: 'r', roleLabel: 'R', task: '', status: 'ok', startedAtMs: 0, elapsedMs: 1, summary: '', tools: [] },
          { id: 'm2', role: 'r', roleLabel: 'R', task: '', status: 'running', startedAtMs: 0, elapsedMs: null, summary: '', tools: [] },
        ],
      })],
      now: 5000,
    })
    const track = root.querySelector('[role="progressbar"]')
    expect(track).toBeTruthy()
    expect(track?.getAttribute('aria-valuenow')).toBeNull()
    expect(root.querySelector('.bg-task__fill')).toBeNull()
    expect(root.querySelector('.bg-task__meter')?.getAttribute('data-progress')).toBe('indeterminate')
  })

  it('truthful denominator renders determinate fill and ratio', () => {
    const { root } = mountTab({
      runs: [runFixture({
        memberEstimate: 2,
        members: [
          { id: 'm1', role: 'r', roleLabel: 'R', task: '', status: 'ok', startedAtMs: 0, elapsedMs: 1, summary: '', tools: [] },
          { id: 'm2', role: 'r', roleLabel: 'R', task: '', status: 'running', startedAtMs: 0, elapsedMs: null, summary: '', tools: [] },
        ],
      })],
      now: 5000,
    })
    const track = root.querySelector('[role="progressbar"]')
    expect(track?.getAttribute('aria-valuenow')).toBe('50')
    expect(root.querySelector<HTMLElement>('.bg-task__fill')?.style.width).toBe('50%')
    expect(root.querySelector('.bg-task__ratio')?.textContent).toBe('1/2')
  })

  it('missing time fields stay — and never render a fake zero elapsed or last activity', () => {
    const missingStart = runFixture({ startedAtMs: undefined as unknown as number })
    const missingActivity = runFixture({ startedAtMs: 0, members: [] })
    const terminalWithoutEnd = runFixture({
      status: 'completed',
      startedAtMs: 0,
      endedAtMs: null,
      members: [memberFixture({ startedAtMs: 0, status: 'ok', tools: [toolFixture({ at: '' })] })],
    })
    const { root } = mountTab({
      runs: [missingStart, missingActivity, terminalWithoutEnd],
      now: 999000,
    })
    const rows = Array.from(root.querySelectorAll('.bg-task'))
    const elapsed = rows.map(row => row.querySelector('[data-testid="bg-run-elapsed"]'))
    for (const cell of elapsed) {
      expect(cell?.textContent).toBe('—')
      expect(cell?.getAttribute('data-empty')).toBe('true')
      expect(cell?.hasAttribute('data-seconds')).toBe(false)
    }
    const activity = rows.map(row => row.querySelector('[data-testid="bg-run-last-activity"]'))
    expect(activity[0]?.textContent).toContain('—')
    expect(activity[0]?.getAttribute('data-source')).toBe('none')
    expect(activity[1]?.getAttribute('data-source')).toBe('none')
    // startedAtMs=0 is an absent epoch sentinel, not a displayable 1970 activity.
    expect(activity[1]?.textContent).toBe('—')
    expect(activity[2]?.getAttribute('data-source')).toBe('none')
    expect(root.textContent).not.toContain('0s')
  })

  it('uses real ended/tool/started activity timestamps without inventing heartbeat', () => {
    const started = runFixture({ startedAtMs: 1700000000000 })
    const withTool = runFixture({
      startedAtMs: 1000,
      members: [memberFixture({ tools: [toolFixture({ at: '12:00:02' })] })],
    })
    const ended = runFixture({ endedAtMs: 1700000005000 })
    const { root } = mountTab({ runs: [started, withTool, ended], now: 1700000010000 })
    const cells = root.querySelectorAll('[data-testid="bg-run-last-activity"]')
    expect(cells[0].getAttribute('data-source')).toBe('started')
    expect(cells[0].getAttribute('data-at-ms')).toBe('1700000000000')
    expect(cells[1].getAttribute('data-source')).toBe('tool')
    expect(cells[1].textContent).toBe('12:00:02')
    expect(cells[2].getAttribute('data-source')).toBe('ended')
    expect(cells[2].getAttribute('data-at-ms')).toBe('1700000005000')
    expect(root.querySelector('[data-testid="bg-tasks-tab"]')?.textContent).not.toMatch(/heartbeat/i)
  })

  it('current step prefers the newest running tool, then the running member, else —', () => {
    const toolRun = runFixture({
      members: [
        memberFixture({
          id: 'm1', roleLabel: 'Coder', tools: [
            toolFixture({ id: 'old', tool: 'read_file', status: 'ok', at: '12:00:00' }),
            toolFixture({ id: 'new', tool: 'shell_exec', status: 'running', at: '12:00:01' }),
          ],
        }),
        memberFixture({ id: 'm2', roleLabel: 'Reviewer', status: 'running', tools: [] }),
      ],
    })
    const memberRun = runFixture({ members: [memberFixture({ id: 'm2', roleLabel: 'Reviewer' })] })
    const idleRun = runFixture({ members: [memberFixture({ status: 'ok' })] })
    const { root } = mountTab({ runs: [toolRun, memberRun, idleRun], now: 5000 })
    const cells = root.querySelectorAll('[data-testid="bg-run-current-step"]')
    expect(cells[0].getAttribute('data-kind')).toBe('tool')
    expect(cells[0].textContent).toContain('shell_exec')
    expect(cells[0].textContent).toContain('Coder')
    expect(cells[1].getAttribute('data-kind')).toBe('member')
    expect(cells[1].textContent).toContain('Reviewer')
    expect(cells[1].textContent).toContain('running')
    expect(cells[2].getAttribute('data-kind')).toBe('none')
    expect(cells[2].textContent).toBe('—')
  })

  it('blockedOn absent / empty / present are distinct; null clears and error has three states', () => {
    const absent = runFixture({ members: [memberFixture()] })
    const cleared = runFixture({ members: [Object.assign(memberFixture({ id: 'm0' }), { blockedOn: null })] })
    const empty = runFixture({ members: [Object.assign(memberFixture(), { blockedOn: {} })] })
    const present = runFixture({
      members: [Object.assign(memberFixture({ roleLabel: 'Approver' }), {
        blockedOn: { code: 'await_approval', params: { action: 'write_file' } },
      })],
    })
    const runLevel = runFixture({ runId: 'run-blocked' })
    Object.assign(runLevel, { blockedOn: { code: 'resource', params: { reason: 'gpu' } } })
    const errors = [
      runFixture({ runId: 'err-absent', error: undefined as unknown as string }),
      runFixture({ runId: 'err-empty', error: '   ' }),
      runFixture({ runId: 'err-present', error: 'worker failed' }),
    ]
    const { root } = mountTab({ runs: [absent, cleared, empty, present, runLevel, ...errors], now: 5000 })
    const blocked = root.querySelectorAll('[data-testid="bg-run-blocked"]')
    expect(blocked[0].getAttribute('data-state')).toBe('absent')
    expect(blocked[1].getAttribute('data-state')).toBe('absent')
    expect(blocked[2].getAttribute('data-state')).toBe('empty')
    expect(blocked[2].textContent).toContain('—')
    expect(blocked[3].getAttribute('data-state')).toBe('present')
    expect(blocked[3].textContent).toContain('Approver')
    expect(blocked[3].textContent).toContain('Waiting for approval: write_file')
    expect(root.querySelector('[data-testid="bg-task-run-blocked"] [data-testid="bg-run-blocked"]')?.textContent)
      .toContain('Waiting for resources: gpu')

    const errorCell = (runId: string) => root
      .querySelector(`[data-testid="bg-task-${runId}"] [data-testid="bg-run-error"]`)
    expect(errorCell('err-absent')?.getAttribute('data-state')).toBe('absent')
    expect(errorCell('err-absent')?.textContent).toContain('—')
    expect(errorCell('err-empty')?.getAttribute('data-state')).toBe('empty')
    expect(errorCell('err-empty')?.textContent).toContain('—')
    expect(errorCell('err-present')?.getAttribute('data-state')).toBe('present')
    expect(errorCell('err-present')?.textContent).toContain('worker failed')
  })
})

describe('BackgroundTaskTab · delivery pipeline', () => {
  it('renders shared taskWorkspace steps with honest elapsed and gate verdict', () => {
    const ws = useTaskWorkspaceStore()
    ws.status = 'running'
    ws.steps = [
      stepFixture(),
      stepFixture({ id: 's2', title: 'Write report', status: 'in_progress', elapsedMs: undefined }),
      stepFixture({ id: 's3', title: 'Gate', status: 'pending', elapsedMs: undefined }),
    ]
    ws.gate = gateFixture()
    const { root } = mountTab({ runs: [] })
    const card = root.querySelector('[data-testid="bg-task-pipeline"]')
    expect(card).toBeTruthy()
    expect(card?.getAttribute('data-state')).toBe('running')
    const rows = root.querySelectorAll('[data-testid="bg-step-row"]')
    expect(rows.length).toBe(3)
    const elapsed = root.querySelectorAll('[data-testid="bg-step-elapsed"]')
    expect(elapsed[0].textContent).toBe('1.2s')
    expect(elapsed[1].textContent).toBe('—')
    expect(elapsed[1].getAttribute('data-empty')).toBe('true')
    expect(root.querySelector('[data-testid="bg-pipeline-gate"]')?.textContent).toContain('Gate partial')
    expect(root.querySelector('[data-testid="bg-pipeline-gate"]')?.textContent).toContain('report.html')
  })

  it('idle workspace with no events renders no pipeline card', () => {
    const { root } = mountTab({ runs: [] })
    expect(root.querySelector('[data-testid="bg-task-pipeline"]')).toBeNull()
    expect(root.querySelector('[data-testid="bg-tasks-empty"]')).toBeTruthy()
  })
})

describe('BackgroundTaskTab · artifacts & changes reuse', () => {
  it('lists existing sidebar data with +N −M (no new RPC)', () => {
    const { root } = mountTab({
      runs: [],
      artifacts: [{ name: 'report.html', path: 'D:/ws/out/report.html' }],
      changes: [{ path: 'src/a.ts', additions: 12, deletions: 3, kind: 'modified' }],
    })
    expect(root.querySelector('[data-testid="bg-artifacts-empty"]')).toBeNull()
    expect(root.textContent).toContain('report.html')
    expect(root.querySelector('.bg-tasks__add')?.textContent).toBe('+12')
    expect(root.querySelector('.bg-tasks__del')?.textContent).toBe('-3')
  })

  it('mini empties appear honestly when neither exists', () => {
    const { root } = mountTab({ runs: [], artifacts: [], changes: [] })
    expect(root.querySelector('[data-testid="bg-artifacts-empty"]')?.textContent).toContain('No artifacts yet.')
    expect(root.querySelector('[data-testid="bg-changes-empty"]')?.textContent).toContain('No changes yet.')
  })
})

describe('BackgroundTaskTab · right-sidebar mounting (incl. narrow-screen overlay)', () => {
  const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0))

  async function mountSidebarInOverlay() {
    const el = document.createElement('div')
    document.body.appendChild(el)
    const pinia = createPinia()
    setActivePinia(pinia)
    const rpc = useRpcStore()
    ;(rpc as unknown as {
    call: (method: string, params?: Record<string, unknown>) => Promise<unknown>
  }).call = async () => ({})
    ;(rpc as unknown as { supportsMethod: (m: string) => boolean }).supportsMethod = () => true
    ;(rpc as unknown as {
      on: (event: string, handler: (...args: unknown[]) => void) => () => void
    }).on = () => () => {}
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, status: 200, json: async () => ({}) })))
    const app = createApp(RightSidebar, {
      open: true,
      modal: true,
      tasks: [],
      artifacts: [],
      changes: [],
      bgRuns: [runFixture()],
      bgNow: 43000,
    })
    app.use(pinia)
    app.use(i18n)
    app.mount(el)
    apps.push(app)
    await nextTick()
    // 经「更多」二级入口打开后台任务标签（rs-tabs__add 机制）。
    el.querySelector<HTMLElement>('[data-testid="rs-more-trigger"]')!.click()
    await nextTick()
    const item = Array.from(el.querySelectorAll<HTMLElement>('.rs-tabs__add-menu [role="menuitem"]'))
      .find(entry => entry.textContent?.includes('Background tasks'))
    expect(item, 'bgTasks entry in add menu').toBeTruthy()
    item!.click()
    await flush()
    await nextTick()
    return el
  }

  it('bgTasks opens as a closable secondary chip via the add menu', async () => {
    const el = await mountSidebarInOverlay()
    const active = el.querySelector('.rs-tab--active')
    expect(active?.textContent).toContain('Background tasks')
    expect(el.querySelector('.rs-tab__close')).toBeTruthy()
  })

  it('overlay form keeps the tab usable inside the modal drawer', async () => {
    const el = await mountSidebarInOverlay()
    const panel = el.querySelector<HTMLElement>('.rs-panel')
    expect(panel?.getAttribute('role')).toBe('dialog')
    expect(panel?.getAttribute('aria-modal')).toBe('true')
    expect(el.querySelector('[data-testid="rs-scrim"]')).toBeTruthy()
    const section = el.querySelector('[data-testid="rs-bg-tasks"]')
    expect(section).toBeTruthy()
    expect(section?.querySelector('[data-testid="bg-task-run-1"], .bg-task')).toBeTruthy()
    expect(section?.textContent).toContain('rewrite the panel')
  })

  it('closing the chip returns to a primary tab without leftovers', async () => {
    const el = await mountSidebarInOverlay()
    el.querySelector<HTMLElement>('.rs-tab--active .rs-tab__close')!.click()
    await nextTick()
    expect(el.querySelector('[data-testid="rs-bg-tasks"]')).toBeNull()
    expect(el.querySelectorAll('.rs-tab').length).toBe(4)
  })
})
