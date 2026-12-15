// @vitest-environment happy-dom
/**
 * CodingWorkspace.projects.test.ts — WEB-02：项目列表来自真实 RPC（workspaces.list），
 * 经 codingWorkspaceBridge 注入 rpc store 的 call。
 *
 * 覆盖诚实契约的每个分支：
 * - 成功：渲染真实项目名 / 真实 path，切换项目时 currentDirectory 用真实 path；
 * - 加载中：显式 loading 状态，不渲染假项目；
 * - 调用失败（CALL_FAILED）：显式错误条 + 原始错误文案，绝不渲染成空列表或示例项目；
 * - 未连接（NOT_CONNECTED）：显式「网关未连接」状态；
 * - 方法不可用（METHOD_UNAVAILABLE）：才回退示例项目，且保留 sampleProjectsNotice；
 * - 空台账：如实说明「已连接但没有项目」，与失败态区分；
 * - 宿主传入 projects 时不发 RPC。
 *
 * Run from the webui: `npm run test:unit -- CodingWorkspace.projects`
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import i18n from '@/i18n'
import type { TargetStatus } from './CodingWorkspace.vue'

const h = vi.hoisted(() => ({ call: vi.fn() }))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: h.call }),
}))

import CodingWorkspace from './CodingWorkspace.vue'

const targets: TargetStatus[] = [
  {
    id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui',
    toolchain: 'unchecked', toolchainDetail: 'Not checked yet.',
    checklist: [{ label: 'Node / npm available', done: false }],
    lastBuild: null, lastRun: null,
  },
]

function mountWorkspace(props: Record<string, unknown> = {}) {
  return mount(CodingWorkspace, {
    props: { targets, ...props },
    global: { plugins: [i18n] },
  })
}

beforeEach(() => {
  h.call.mockReset()
})

describe('CodingWorkspace — real project list via workspaces.list (WEB-02)', () => {
  it('renders real projects and uses the real path when switching', async () => {
    h.call.mockResolvedValue({
      workspaces: [
        { id: 'ws-web', name: 'Marguerite WebUI', path: 'D:/repos/marguerite/webui', lastOpenedAt: '2026-12-01T00:00:00Z' },
        { id: 'ws-core', name: 'Marguerite Core', path: 'D:/repos/marguerite/core', lastOpenedAt: '2026-12-05T00:00:00Z' },
      ],
    })
    const wrapper = mountWorkspace()
    expect(h.call).toHaveBeenCalledWith('workspaces.list', undefined)
    await flushPromises()

    // Real names in the switcher; the first project is applied on arrival.
    expect(wrapper.find('[data-testid="project-ws-web"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="project-ws-core"]').text()).toContain('Marguerite Core')
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('D:/repos/marguerite/webui')
    // Real data ⇒ no sample labelling, no loading banner.
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="projects-loading"]').exists()).toBe(false)

    // Switching moves currentDirectory to the real path of the other project.
    await wrapper.find('[data-testid="project-ws-core"]').trigger('click')
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('D:/repos/marguerite/core')
    expect(wrapper.find('[data-testid="terminal-pane"]').text()).toContain('$ cd D:/repos/marguerite/core')
  })

  it('shows an explicit loading state and never fake projects while waiting', async () => {
    h.call.mockImplementation(() => new Promise(() => {}))
    const wrapper = mountWorkspace()
    await flushPromises()
    expect(wrapper.find('[data-testid="projects-loading"]').exists()).toBe(true)
    // The three demo projects must not appear while the real list is pending.
    expect(wrapper.find('[data-testid="project-android"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
  })

  it('a failed call renders the error honestly — not an empty list, not samples', async () => {
    h.call.mockRejectedValue(new Error('gateway timeout (HTTP 500)'))
    const wrapper = mountWorkspace()
    await flushPromises()
    const error = wrapper.find('[data-testid="projects-error"]')
    expect(error.exists()).toBe(true)
    expect(error.text()).toContain('gateway timeout (HTTP 500)')
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="project-android"]').exists()).toBe(false)
  })

  it('a disconnected gateway renders an explicit not-connected state', async () => {
    h.call.mockRejectedValue(new Error('Cannot call workspaces.list: not connected (state: disconnected)'))
    const wrapper = mountWorkspace()
    await flushPromises()
    expect(wrapper.find('[data-testid="projects-not-connected"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="projects-not-connected"]').text()).toContain('not connected')
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="project-android"]').exists()).toBe(false)
  })

  it('falls back to labelled samples only when the method is unavailable', async () => {
    h.call.mockRejectedValue(new Error('Method not found: workspaces.list'))
    const wrapper = mountWorkspace()
    await flushPromises()
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="project-android"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="projects-error"]').exists()).toBe(false)
  })

  it('an empty real ledger is reported as empty, distinct from failure', async () => {
    h.call.mockResolvedValue({ workspaces: [] })
    const wrapper = mountWorkspace()
    await flushPromises()
    expect(wrapper.find('[data-testid="projects-empty"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="projects-error"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
  })

  it('host-supplied projects own the data: no RPC is issued', async () => {
    const wrapper = mountWorkspace({
      projects: [{
        id: 'host-1', name: 'Host App', directory: '/srv/host-app', toolContext: 'web',
        openFile: 'main.ts', openFileContent: '// host', files: [],
      }],
    })
    await flushPromises()
    expect(h.call).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="project-host-1"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="sample-projects-notice"]').exists()).toBe(false)
  })
})
