// @vitest-environment happy-dom
// 工单 C·SHELL-1（Ekko 式清单化）：会话列表按 今天 / 昨天 / 过去 7 天 / 更早
// 分组；分组头只在桶变化时出现一次；项目任务行不归日期管（留在项目头下）；
// 今天桶内的同名行用行尾 HH:MM 区分。分组头文案优先走 i18n key，key 缺失时
// 兜底英文（绝不渲染裸 key 路径）。
//
// 变异自检：删掉 dateGroupAbove 的桶变化判定 → 每行都出头，序列断言必红；
// 把 isDateGroupable 放宽到项目行 → 项目用例必红。
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import SidebarConversations from './SidebarConversations.vue'
import type { SidebarSection, SidebarSectionRow } from '@/composables/useSessions'

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true) }),
}))

const mountedApps: App<Element>[] = []

function row(
  key: string,
  title: string,
  updatedAt: number,
  overrides: Partial<SidebarSectionRow> = {},
): SidebarSectionRow {
  return {
    rowKind: 'session',
    key,
    title,
    effectiveAgentId: 'main',
    agentName: 'Main',
    sessionKind: 'chat',
    depth: 0,
    runStatus: 'idle',
    runLabel: 'Idle',
    taskAttention: 'none',
    updatedAt,
    hasContractGaps: false,
    ...overrides,
  }
}

/** 本地自然日锚点：N 天前（默认中午，避开与「今天/昨天」边界的时钟抖动）。 */
function at(daysAgo: number, hour = 12, minute = 0): number {
  const d = new Date()
  d.setDate(d.getDate() - daysAgo)
  d.setHours(hour, minute, 0, 0)
  return d.getTime()
}

function baseMessages() {
  return {
    chrome: { searchChats: 'Search tasks' },
    sessions: { filter: { chats: 'Tasks' } },
    shared: {
      sidebar: {
        recentConversations: 'Recent tasks',
        recents: 'Recents',
        noConversations: 'No tasks yet.',
        refresh: 'Refresh',
        enterSelectionMode: 'Select tasks',
        rowActions: 'Actions for {title}',
        pinTask: 'Pin task',
        unpinTask: 'Unpin task',
        statusLabel: '{status}',
        rename: 'Rename',
        delete: 'Delete',
        showMore: 'Show {count} more',
        showLess: 'Show less',
        collapse: 'Collapse',
        expand: 'Expand',
      },
    },
    workspaces: { projects: 'Projects', moreActions: 'Project actions' },
  }
}

/** 六语齐全侧：today/yesterday/last7d 复用既有 key，groupEarlier 为待落盘新 key。 */
function keyedMessages() {
  return {
    ...baseMessages(),
    chat: { daySep: { today: 'TODAY_KEY', yesterday: 'YESTERDAY_KEY' } },
    contentSearch: { last7d: 'WEEK7_KEY' },
    shared: { ...baseMessages().shared, sidebar: { ...baseMessages().shared.sidebar, groupEarlier: 'EARLIER_KEY' } },
  }
}

type TestMessages = ReturnType<typeof keyedMessages>

/** 缺 key 侧：分组头必须落回英文兜底，而不是裸 key 路径。 */
function bareMessages(): TestMessages {
  return baseMessages() as unknown as TestMessages
}

async function mountSidebar(rows: SidebarSectionRow[], messages: TestMessages) {
  const sections: SidebarSection[] = [{ family: 'chats', label: 'Tasks', rows }]
  const noop = vi.fn()
  const host = document.createElement('div')
  document.body.appendChild(host)
  const Root = defineComponent(() => () => h(SidebarConversations, {
    sections,
    error: false,
    loading: false,
    currentKey: '',
    contractDebugEnabled: false,
    searchHint: 'Ctrl+K',
    canManageProjects: false,
    canCreateProjects: false,
    onSelect: noop,
    onNewProject: noop,
    onNewProjectTask: noop,
    onProjectPin: noop,
    onProjectEdit: noop,
    onProjectDeleteHistory: noop,
    onProjectRemove: noop,
    onReorder: noop,
    onSessionPin: noop,
  }))
  const app = createApp(Root)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en: messages } }))
  app.mount(host)
  mountedApps.push(app)
  await nextTick()
  return { host }
}

/** 列表 DOM 序列：分组头记 bucket，会话行记 key，其余（项目头等）忽略。 */
function bodySequence(host: HTMLElement): string[] {
  const sequence: string[] = []
  host.querySelectorAll('.sidebar-group__body > *').forEach(el => {
    if (el.matches('[data-testid="sidebar-date-group"]')) {
      sequence.push(el.getAttribute('data-bucket') ?? '?')
      return
    }
    const sessionKey = el.getAttribute('data-session-key')
    if (sessionKey) sequence.push(sessionKey)
    else if (el.matches('[data-sidebar-zone="projects"]')) sequence.push('project-header')
  })
  return sequence
}

function headerTexts(host: HTMLElement): string[] {
  return [...host.querySelectorAll('[data-testid="sidebar-date-group"]')]
    .map(el => el.textContent?.trim() ?? '')
}

function metaFor(host: HTMLElement, key: string): string {
  const rowEl = host.querySelector(`.sidebar-history-row[data-session-key="${key}"]`)
  expect(rowEl, `row ${key} must render`).not.toBeNull()
  return rowEl!.querySelector('.sidebar-idle-time')?.textContent?.trim() ?? ''
}

afterEach(() => {
  mountedApps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  localStorage.clear()
})

describe('SidebarConversations date grouping (C·SHELL-1)', () => {
  it('inserts one header per calendar bucket, in list order, via i18n keys', async () => {
    const { host } = await mountSidebar([
      row('recents:today-a', '你好', at(0, 9, 5)),
      row('recents:today-b', '你好', at(0, 10, 15)),
      row('recents:yesterday', 'yesterday task', at(1, 12)),
      row('recents:week', 'three day task', at(3, 12)),
      row('recents:earlier', 'old task', at(10, 12)),
    ], keyedMessages())

    expect(headerTexts(host)).toEqual(['TODAY_KEY', 'YESTERDAY_KEY', 'WEEK7_KEY', 'EARLIER_KEY'])
    expect(bodySequence(host)).toEqual([
      'today', 'recents:today-a', 'recents:today-b',
      'yesterday', 'recents:yesterday',
      'week', 'recents:week',
      'earlier', 'recents:earlier',
    ])
  })

  it('same-titled rows inside the today bucket are told apart by their HH:MM', async () => {
    const { host } = await mountSidebar([
      row('recents:dup-a', '你好', at(0, 9, 5)),
      row('recents:dup-b', '你好', at(0, 10, 15)),
    ], keyedMessages())

    expect(metaFor(host, 'recents:dup-a')).toBe('09:05')
    expect(metaFor(host, 'recents:dup-b')).toBe('10:15')
  })

  it('falls back to English labels (never a raw key path) when the keys are absent', async () => {
    const { host } = await mountSidebar([
      row('recents:today', 'today task', at(0, 9)),
      row('recents:yesterday', 'yesterday task', at(1, 9)),
      row('recents:week', 'three day task', at(3, 9)),
      row('recents:earlier', 'old task', at(30, 9)),
    ], bareMessages())

    expect(headerTexts(host)).toEqual(['Today', 'Yesterday', 'Last 7 days', 'Earlier'])
    expect(host.textContent).not.toContain('chat.daySep')
    expect(host.textContent).not.toContain('contentSearch.last7d')
    expect(host.textContent).not.toContain('shared.sidebar.groupEarlier')
  })

  it('keeps project tasks under their workspace header instead of date headers', async () => {
    const { host } = await mountSidebar([
      {
        ...row('workspace:project-a', 'Project A', at(0, 9)),
        rowKind: 'workspace',
        sessionKind: 'workspace',
        workspace: 'D:\\repos\\project-a',
        workspaceId: 'project-a',
      },
      row('agent:main:webchat:project-task', 'Project task', at(0, 10), {
        depth: 1,
        workspaceId: 'project-a',
      }),
      row('recents:ordinary', 'Ordinary task', at(10, 9)),
    ], keyedMessages())

    // 唯一分组头落在普通 recents 行上；项目头与其任务行前不出日期头。
    const sequence = bodySequence(host)
    expect(sequence).toEqual(['project-header', 'agent:main:webchat:project-task', 'earlier', 'recents:ordinary'])
    // 首个 recents 行同时带 recent-start 与 has-date-group-above：scoped 样式
    // 据此把 base.css 的「Recents」伪元素区标签让位给日期头（属性本身保留）。
    const ordinary = host.querySelector('.sidebar-history-row[data-session-key="recents:ordinary"]')
    expect(ordinary?.classList.contains('sidebar-history-row--recent-start')).toBe(true)
    expect(ordinary?.classList.contains('has-date-group-above')).toBe(true)
    expect(ordinary?.getAttribute('data-zone-label')).toBe('Recents')
  })

  it('a missing timestamp groups as Earlier, not Today', async () => {
    const { host } = await mountSidebar([
      row('recents:no-ts', 'no timestamp', 0),
    ], keyedMessages())

    expect(bodySequence(host)).toEqual(['earlier', 'recents:no-ts'])
  })
})
