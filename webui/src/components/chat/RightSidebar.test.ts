// @vitest-environment happy-dom
// 右侧检查器：① 文件树以「当前工作区」为根；② 证据轴可展开入参/出参；
// ③ M1 收敛为四个主标签（上下文 / 文件 / 改动 / 证据）+「更多」次级标签。
import { createApp, h, nextTick, ref, type App } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'

import i18n from '@/i18n'
import RightSidebar, {
  type RsSubagent,
  type RsTask,
  type RsTabId,
} from './RightSidebar.vue'
import { useRpcStore } from '@/stores/rpc'
import { sideChatStorageKey } from '@/composables/chat/useSideChatSession'
import { SHELL_RIGHT_STORAGE_KEY } from '@/stores/shellLayout'

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(instance => instance.unmount())
  document.body.innerHTML = ''
  localStorage.removeItem('marguerite-right-sidebar-tabs')
  localStorage.removeItem(SHELL_RIGHT_STORAGE_KEY)
  localStorage.removeItem(sideChatStorageKey('agent:main:webchat:main'))
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

/** 让 computed / watcher / promise 链跑完（happy-dom 没有真实的宏任务队列）。 */
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0))

interface MountOpts {
  tasks?: RsTask[]
  tasksError?: string
  runStatus?: string
  subagents?: RsSubagent[]
  focusSubagentKey?: string
  focusTab?: RsTabId
  focusSeq?: number
  keepStoredTabs?: boolean
  rootPath?: string
  sessionKey?: string
  streaming?: boolean
  modal?: boolean
  contextStatus?: { contextTokens: number; contextWindowTokens: number; tier?: string } | null
  workbenchAvailable?: boolean
  onOpenWorkbench?: () => void
  toggleVisible?: boolean
  open?: boolean
  /** 用可响应 open 的宿主挂载：Esc 关闭后 prop 会真的变 false（测回焦）。 */
  closable?: boolean
  /** sandbox.path.list 返回的条目 */
  entries?: Array<{ name: string; path: string; kind: 'directory' | 'file'; selectable?: boolean; hidden?: boolean }>
  /** workspace.status 返回的默认根（仅在未传 rootPath 时用到） */
  defaultRoot?: string
}

function mount(opts: MountOpts = {}) {
  i18n.global.locale.value = 'en'
  if (!opts.keepStoredTabs) {
    localStorage.removeItem('marguerite-right-sidebar-tabs')
    localStorage.removeItem(SHELL_RIGHT_STORAGE_KEY)
  }
  const el = document.createElement('div')
  document.body.appendChild(el)

  const pinia = createPinia()
  setActivePinia(pinia)

  const entries = opts.entries ?? [
    { name: 'src', path: '/proj/src', kind: 'directory' as const },
    { name: 'README.md', path: '/proj/README.md', kind: 'file' as const },
  ]
  const call = vi.fn(async (method: string, _params?: Record<string, unknown>) => {
    if (method === 'workspace.status') return { root: opts.defaultRoot ?? '/data/workspace' }
    if (method === 'sandbox.path.list') return { entries }
    return {}
  })
  // 先拿到 store 并替换 RPC，再把组件挂上去：组件 setup 里拿到的是同一个实例。
  const rpc = useRpcStore()
  ;(rpc as unknown as { call: typeof call }).call = call
  ;(rpc as unknown as { supportsMethod: (m: string) => boolean }).supportsMethod = () => true
  // 侧聊天标签会在挂载时订阅事件并拉一次审批快照；两者都必须被隔离。
  ;(rpc as unknown as {
    on: (event: string, handler: (payload: unknown, meta?: unknown) => void) => () => void
  }).on = () => () => {}
  vi.stubGlobal('fetch', vi.fn(async (_input: unknown, init?: RequestInit) => ({
    ok: true,
    status: 200,
    json: async () => (init?.method === 'POST'
      ? { resolved: true, approved: true, resolution: 'approved' }
      : { pending: [] }),
  })))

  const componentProps = {
    modal: opts.modal ?? false,
    tasks: opts.tasks ?? [],
    tasksError: opts.tasksError,
    runStatus: opts.runStatus,
    subagents: opts.subagents ?? [],
    focusSubagentKey: opts.focusSubagentKey,
    focusSeq: opts.focusSeq ?? (opts.focusSubagentKey ? 1 : 0),
    focusTab: opts.focusTab,
    artifacts: [],
    changes: [],
    contextStatus: opts.contextStatus ?? null,
    workbenchAvailable: opts.workbenchAvailable ?? false,
    toggleVisible: opts.toggleVisible,
    onOpenWorkbench: opts.onOpenWorkbench,
    rootPath: opts.rootPath,
    sessionKey: opts.sessionKey,
    streaming: opts.streaming ?? false,
  }
  const openState = ref(true)
  const instance = opts.closable
    ? createApp({
        render: () => h(RightSidebar, {
          ...componentProps,
          open: openState.value,
          onClose: () => { openState.value = false },
        }),
      })
    : createApp(RightSidebar, { open: opts.open ?? true, ...componentProps })
  apps.push(instance)
  instance.use(pinia)
  instance.use(i18n)
  instance.mount(el)

  return { el, call }
}

function tabLabels(el: HTMLElement): string[] {
  return Array.from(el.querySelectorAll('.rs-tab')).map(tab => tab.textContent?.trim() ?? '')
}

async function openTab(el: HTMLElement, label: string) {
  const tab = Array.from(el.querySelectorAll<HTMLElement>('.rs-tab'))
    .find(item => item.textContent?.trim().startsWith(label))
  expect(tab, `tab ${label}`).toBeTruthy()
  tab!.click()
  await nextTick()
  await flush()
  await nextTick()
}

async function openFromMore(el: HTMLElement, label: string) {
  el.querySelector<HTMLElement>('[data-testid="rs-more-trigger"]')!.click()
  await nextTick()
  const item = Array.from(el.querySelectorAll<HTMLElement>('.rs-tabs__add-menu [role="menuitem"]'))
    .find(entry => entry.textContent?.trim().startsWith(label))
  expect(item, `more menu item ${label}`).toBeTruthy()
  item!.click()
  await nextTick()
  await flush()
}

describe('RightSidebar · 工作区树', () => {
  it('uses the bound project path as the explorer root', async () => {
    const { el, call } = mount({ rootPath: 'D:/work/proj' })
    await openTab(el, 'Files')

    const list = call.mock.calls.find(c => c[0] === 'sandbox.path.list')
    expect(list?.[1]).toEqual({ path: 'D:/work/proj' })
    expect(el.querySelectorAll('.fx__name')).toHaveLength(2)
    expect(el.querySelector('.fx__root')?.textContent?.trim()).toBe('proj')
  })

  it('falls back to workspace.status root when no project is bound', async () => {
    const { el, call } = mount({ defaultRoot: 'C:/Users/me/AppData/Local/Marguerite' })
    await openTab(el, 'Files')

    expect(call.mock.calls.some(c => c[0] === 'workspace.status')).toBe(true)
    const list = call.mock.calls.find(c => c[0] === 'sandbox.path.list')
    expect(list?.[1]).toEqual({ path: 'C:/Users/me/AppData/Local/Marguerite' })
  })
})

describe('RightSidebar · 四个主标签 + 更多', () => {
  it('always renders exactly four primary tabs and a More trigger', () => {
    const { el } = mount()
    expect(tabLabels(el)).toEqual(['Context', 'Files', 'Changes', 'Evidence'])
    expect(el.querySelector('[data-testid="rs-more-trigger"]')).toBeTruthy()
    // 主标签不可关闭
    expect(el.querySelector('.rs-tab__close')).toBeNull()
  })

  it('More lists secondary axes and opens one as a fifth, closable chip', async () => {
    const { el } = mount()
    el.querySelector<HTMLElement>('[data-testid="rs-more-trigger"]')!.click()
    await nextTick()
    const items = Array.from(el.querySelectorAll<HTMLElement>('.rs-tabs__add-menu [role="menuitem"]'))
      .map(item => item.textContent?.trim())
    expect(items).toEqual(['Subagents', 'Artifacts', 'Side chat', 'Background tasks'])

    Array.from(el.querySelectorAll<HTMLElement>('.rs-tabs__add-menu [role="menuitem"]'))
      .find(item => item.textContent?.includes('Artifacts'))!
      .click()
    await nextTick()
    expect(tabLabels(el)).toHaveLength(5)
    expect(tabLabels(el)[4]).toContain('Artifacts')

    el.querySelector<HTMLElement>('.rs-tab--active .rs-tab__close')!.click()
    await nextTick()
    expect(tabLabels(el)).toEqual(['Context', 'Files', 'Changes', 'Evidence'])
  })

  it('switching primary tabs writes the shell store right tab', async () => {
    const { el } = mount()
    await openTab(el, 'Changes')
    expect(el.querySelector('.rs-tab--active')?.textContent).toContain('Changes')
    expect(JSON.parse(localStorage.getItem(SHELL_RIGHT_STORAGE_KEY)!)?.tab).toBe('changes')
  })

  it('persists open secondary tabs across remounts', async () => {
    const first = mount()
    await openFromMore(first.el, 'Subagents')
    expect(tabLabels(first.el)).toHaveLength(5)

    const second = mount({ keepStoredTabs: true })
    expect(tabLabels(second.el)).toHaveLength(5)
    expect(tabLabels(second.el)[4]).toContain('Subagents')
  })
})

describe('RightSidebar · 面板宽度', () => {
  it('overlay 模式下升级为带遮罩的模态抽屉', () => {
    const { el } = mount({ modal: true })
    const panel = el.querySelector<HTMLElement>('.rs-panel')
    expect(panel?.getAttribute('role')).toBe('dialog')
    expect(panel?.getAttribute('aria-modal')).toBe('true')
    expect(el.querySelector('[data-testid="rs-scrim"]')).toBeTruthy()
    expect(el.querySelector('.rs-panel [role="separator"]')).toBeNull()
  })

  it('并排模式下没有遮罩，仍保留可访问的分割线', () => {
    const { el } = mount()
    expect(el.querySelector('[data-testid="rs-scrim"]')).toBeNull()
    expect(el.querySelector('.rs-panel')?.getAttribute('role')).toBe('complementary')
    expect(el.querySelector('.rs-panel [role="separator"]')).toBeTruthy()
  })

  it('Esc 关闭模态抽屉后焦点回到可见宿主，不落在 body', async () => {
    mount({ modal: true, closable: true })
    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
      cancelable: true,
    }))
    await nextTick()
    await flush()
    await nextTick()

    expect(document.activeElement).not.toBe(document.body)
    expect(document.activeElement?.getAttribute('data-testid')).toBe('rs-toggle')
  })

  const panelWidth = (el: HTMLElement): number =>
    Number.parseFloat(el.querySelector<HTMLElement>('.rs-panel')!.style.getPropertyValue('--rs-panel-w'))

  it('会话列与面板之间有可访问的垂直分割线（300–420）', async () => {
    const { el } = mount()
    const sep = el.querySelector<HTMLElement>('.rs-panel [role="separator"]')
    expect(sep, '分割线必须挂在面板上（贴会话列一侧）').toBeTruthy()
    expect(sep!.getAttribute('aria-orientation')).toBe('vertical')
    expect(sep!.getAttribute('aria-valuemin')).toBe('300')
    expect(sep!.getAttribute('aria-valuemax')).toBe('420')
  })

  it('宽度受控：默认 340，且落在 300–420', async () => {
    const { el } = mount()
    const width = panelWidth(el)
    expect(Number.isFinite(width)).toBe(true)
    expect(width).toBeGreaterThanOrEqual(300)
    expect(width).toBeLessThanOrEqual(420)
    const sep = el.querySelector('[role="separator"]')!
    expect(Number(sep.getAttribute('aria-valuenow'))).toBe(width)
  })

  it('拖拽分割线改宽，松手写入 localStorage', async () => {
    const { el } = mount()
    const before = panelWidth(el)
    const sep = el.querySelector<HTMLElement>('[role="separator"]')!

    sep.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, cancelable: true, clientX: 900, button: 0 }))
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: 860 }))
    await nextTick()
    const after = panelWidth(el)
    expect(after).toBeGreaterThan(before)
    expect(after).toBeLessThanOrEqual(420)
    expect(el.querySelector('.rs-panel')!.classList.contains('is-resizing')).toBe(true)

    window.dispatchEvent(new MouseEvent('pointerup', { clientX: 860 }))
    await nextTick()
    expect(el.querySelector('.rs-panel')!.classList.contains('is-resizing')).toBe(false)
    expect(localStorage.getItem('marguerite.layout.rightPanelWidth')).toBe(String(after))
  })

  it('键盘 → 让面板变窄 24px 并落盘', async () => {
    const { el } = mount()
    const before = panelWidth(el)
    const sep = el.querySelector<HTMLElement>('[role="separator"]')!
    sep.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }))
    await nextTick()
    const after = panelWidth(el)
    expect(after).toBe(Math.max(300, before - 24))
    expect(localStorage.getItem('marguerite.layout.rightPanelWidth')).toBe(String(after))
  })
})

describe('RightSidebar · 上下文主标签', () => {
  it('没有 contextStatus 时如实显示空态，不伪造 0%', () => {
    const { el } = mount()
    expect(el.querySelector('[data-testid="rs-context-empty"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="context-meter"]')).toBeNull()
  })

  it('有 contextStatus 时复用 ChatContextMeter，并列出真实计数', () => {
    const { el } = mount({
      contextStatus: { contextTokens: 42000, contextWindowTokens: 100000, tier: 'watch' },
      tasks: [{ id: 'plan:run-1:s1', kind: 'plan-step', title: '安装依赖', status: 'running' }],
    })
    expect(el.querySelector('[data-testid="context-meter"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="rs-context-facts"]')?.textContent).toContain('1')
  })
})

describe('RightSidebar · 任务轴', () => {
  const tasks: RsTask[] = [
    {
      id: 'plan:run-1:s1',
      kind: 'plan-step',
      title: '安装依赖',
      status: 'done',
      result: '依赖已安装',
    },
    {
      id: 'plan:run-1:s2',
      kind: 'plan-step',
      title: '运行测试',
      status: 'error',
      detail: '断言失败',
      result: '2 failing',
      dependsOn: ['s1'],
    },
    {
      id: 'plan:run-1:s3',
      kind: 'plan-step',
      title: '打包',
      status: 'blocked',
      detail: '上游步骤 s2 失败，已阻塞',
      dependsOn: ['s2'],
    },
    {
      id: 'approval:ap-1',
      kind: 'approval',
      title: 'shell',
      status: 'waiting',
      approvalId: 'ap-1',
      detail: 'rm -rf dist',
    },
  ]

  it('renders real node titles with kind-specific icons and status chips', async () => {
    const { el } = mount({ tasks, focusTab: 'evidence', focusSeq: 1, streaming: true, runStatus: 'partial' })
    await nextTick()
    const titles = Array.from(el.querySelectorAll('.rs-run-row__text')).map(n => n.textContent?.trim())
    expect(titles).toEqual(['安装依赖', '运行测试', '打包', 'shell'])
    expect(el.querySelector('.rs-run-live.is-on')).toBeTruthy()
    expect(el.querySelector('[data-testid="rs-run-state"]')?.textContent).toBe('Partially completed')
    // 每条都带真实状态徽章
    expect(el.querySelectorAll('.rs-task-status')).toHaveLength(4)
  })

  it('marks failed nodes red and blocked nodes as waiting on upstream', async () => {
    const { el } = mount({ tasks, focusTab: 'evidence', focusSeq: 1 })
    await nextTick()
    const failed = el.querySelector('[data-testid="rs-task-error"]')
    expect(failed).toBeTruthy()
    expect(failed!.querySelector('.rs-task-status')?.textContent).toBe('Failed')
    const blocked = el.querySelector('[data-testid="rs-task-blocked"]')
    expect(blocked).toBeTruthy()
    expect(blocked!.querySelector('.rs-task-status')?.textContent).toBe('Waiting on upstream')
    expect(blocked!.textContent).toContain('已阻塞')
    // 依赖边用真实 title 展示
    expect(blocked!.querySelector('[data-testid="rs-task-deps"]')?.textContent).toContain('运行测试')
  })

  it('shows the pending approval id on the waiting node', async () => {
    const { el } = mount({ tasks, focusTab: 'evidence', focusSeq: 1 })
    await nextTick()
    const approval = el.querySelector('[data-testid="rs-task-approval"]')
    expect(approval?.textContent).toContain('ap-1')
  })

  it('auto-expands failed rows and renders their real result', async () => {
    const { el } = mount({ tasks, focusTab: 'evidence', focusSeq: 1 })
    await nextTick()
    const rows = Array.from(el.querySelectorAll('.rs-run-row'))
    expect(rows.map(r => r.getAttribute('aria-expanded'))).toEqual(['false', 'true', null, null])
    const bodies = Array.from(el.querySelectorAll('.rs-run-body'))
    expect(bodies).toHaveLength(1)
    expect(bodies[0].textContent).toContain('2 failing')
  })

  it('toggles a finished row open and closed without losing its content', async () => {
    const { el } = mount({ tasks, focusTab: 'evidence', focusSeq: 1 })
    await nextTick()
    const doneRow = Array.from(el.querySelectorAll<HTMLButtonElement>('.rs-run-row'))[0]
    doneRow.click()
    await nextTick()
    expect(doneRow.getAttribute('aria-expanded')).toBe('true')
    expect(el.querySelectorAll('.rs-run-body')).toHaveLength(2)

    doneRow.click()
    await nextTick()
    expect(doneRow.getAttribute('aria-expanded')).toBe('false')
    expect(el.querySelectorAll('.rs-run-body')).toHaveLength(1)
  })

  it('does not make nodes without a result expandable', async () => {
    const { el } = mount({
      tasks: [{ id: 'plan:run-1:s1', kind: 'plan-step', title: '安装依赖', status: 'done' }],
      focusTab: 'evidence',
      focusSeq: 1,
    })
    await nextTick()
    const row = el.querySelector<HTMLButtonElement>('.rs-run-row')!
    expect(row.disabled).toBe(true)
    expect(row.getAttribute('aria-expanded')).toBeNull()
    expect(el.querySelector('.rs-run-body')).toBeNull()
  })

  it('shows the honest empty state when the session has no planned tasks', async () => {
    const { el } = mount({ tasks: [], focusTab: 'evidence', focusSeq: 1 })
    await nextTick()
    expect(el.querySelector('[data-testid="rs-tasks-empty"]')?.textContent)
      .toContain('This session has no planned tasks')
  })

  it('surfaces a read failure instead of pretending there are no tasks', async () => {
    const { el } = mount({
      tasks: [],
      tasksError: 'plans.list unavailable',
      focusTab: 'evidence',
      focusSeq: 1,
    })
    await nextTick()
    expect(el.querySelector('[data-testid="rs-tasks-error"]')?.textContent)
      .toContain('plans.list unavailable')
  })
})

describe('RightSidebar · 子智能体（更多）', () => {
  const subagents: RsSubagent[] = [
    { key: 'agent:main:subagent:aaaa1111', tone: 'ok', status: 'completed', summary: 'finished the parser', ts: '2026-10-26T10:00:00Z' },
    { key: 'agent:main:subagent:bbbb2222', tone: 'run', status: 'running', summary: '', ts: '2026-10-26T10:05:00Z' },
  ]

  it('lists subagent runs and keeps the running count in the header', async () => {
    const { el } = mount({ subagents })
    await openFromMore(el, 'Subagents')
    expect(el.querySelectorAll('.rs-subagent')).toHaveLength(2)
    expect(el.querySelector('.rs-subagent__summary')?.textContent).toBe('finished the parser')
    expect(el.querySelector('.rs-run-live')?.textContent).toContain('1 running')
  })

  it('opens the axis filtered to the clicked child session and can clear it', async () => {
    const { el } = mount({ subagents, focusSubagentKey: 'agent:main:subagent:aaaa1111' })
    await nextTick()

    expect(el.querySelectorAll('.rs-subagent')).toHaveLength(1)
    expect(el.querySelector('.rs-subagent__key')?.textContent).toContain('aaaa1111')
    const chip = el.querySelector<HTMLButtonElement>('.rs-subagent-filter')
    expect(chip?.textContent).toContain('aaaa1111')

    chip!.click()
    await nextTick()
    expect(el.querySelectorAll('.rs-subagent')).toHaveLength(2)
    expect(el.querySelector('.rs-subagent-filter')).toBeNull()
  })

  it('explains an empty axis without pretending there is data', async () => {
    const { el } = mount({ subagents: [] })
    await openFromMore(el, 'Subagents')
    expect(el.querySelector('.rs-empty')?.textContent).toContain('Subagent runs will appear here')
  })
})

describe('RightSidebar · 侧聊天轴', () => {
  it('keeps the side chat closed by default but exposes an opener', () => {
    const { el } = mount({ sessionKey: 'agent:main:webchat:main' })
    expect(tabLabels(el)).not.toContain('Side chat')
    expect(el.querySelector('[data-testid="side-chat"]')).toBeNull()
    const toggle = el.querySelector<HTMLButtonElement>('[data-testid="rs-sidechat-toggle"]')
    expect(toggle).toBeTruthy()
    expect(toggle!.getAttribute('aria-pressed')).toBe('false')
    expect(toggle!.getAttribute('aria-label')).toBe('Side chat')
  })

  it('opens and focuses the side chat from the header tool button', async () => {
    const { el } = mount({ sessionKey: 'agent:main:webchat:main' })
    el.querySelector<HTMLButtonElement>('[data-testid="rs-sidechat-toggle"]')!.click()
    await nextTick()

    expect(tabLabels(el)).toContain('Side chat')
    expect(el.querySelector('.rs-tab--active')?.textContent).toContain('Side chat')
    expect(el.querySelector<HTMLButtonElement>('[data-testid="rs-sidechat-toggle"]')!
      .getAttribute('aria-pressed')).toBe('true')
    expect(el.querySelector('[data-testid="side-chat"]')).toBeTruthy()
  })

  it('unmounts the side chat when its tab is closed', async () => {
    const { el } = mount({ sessionKey: 'agent:main:webchat:main' })
    el.querySelector<HTMLButtonElement>('[data-testid="rs-sidechat-toggle"]')!.click()
    await nextTick()
    expect(el.querySelector('[data-testid="side-chat"]')).toBeTruthy()

    el.querySelector<HTMLElement>('.rs-tab--active .rs-tab__close')!.click()
    await nextTick()

    expect(el.querySelector('[data-testid="side-chat"]')).toBeNull()
    expect(tabLabels(el)).not.toContain('Side chat')
  })

  it('restores a persisted side chat tab across remounts', async () => {
    localStorage.setItem('marguerite-right-sidebar-tabs', JSON.stringify({
      version: 2,
      openSecondary: ['sideChat'],
      activeSecondary: 'sideChat',
    }))
    const { el } = mount({ keepStoredTabs: true, sessionKey: 'agent:main:webchat:main' })
    await nextTick()

    expect(el.querySelector('.rs-tab--active')?.textContent).toContain('Side chat')
    expect(el.querySelector('[data-testid="side-chat"]')).toBeTruthy()
  })
})

describe('RightSidebar · 工作台升级入口', () => {
  it('工作台占用右槽时隐藏折叠入口，避免再开一个检查器', () => {
    const hidden = mount({ open: false, toggleVisible: false })
    expect(hidden.el.querySelector('[data-testid="rs-toggle"]')).toBeNull()

    const visible = mount({ open: false, toggleVisible: true })
    expect(visible.el.querySelector('[data-testid="rs-toggle"]')).toBeTruthy()
  })

  it('无产物时禁用，并说明原因', () => {
    const { el } = mount({ workbenchAvailable: false })
    const button = el.querySelector<HTMLButtonElement>('[data-testid="rs-workbench-toggle"]')!
    expect(button.disabled).toBe(true)
    expect(button.getAttribute('aria-label')).toContain('No artifact')
  })

  it('有产物时点击发出 openWorkbench', async () => {
    const onOpen = vi.fn()
    const { el } = mount({ workbenchAvailable: true, onOpenWorkbench: onOpen })
    el.querySelector<HTMLButtonElement>('[data-testid="rs-workbench-toggle"]')!.click()
    expect(onOpen).toHaveBeenCalledTimes(1)
  })
})
