// @vitest-environment happy-dom
// 缺陷 #21c 回归：会话已 RPC 绑定工作区（workspaceId=ws-…），但 `projectWorkspace` 快照
// 是延迟字段（deferred_fields），到达前 activeWorkspace=null、status='unknown'/'resolving'。
// 上下文条旧实现只看 `workspace?.name`，把「已绑定但快照未到」误显示成「未绑定工作区 /
// 选择工作区」。绑定态必须以 workspaceStatus 为权威，name 缺失不等于未绑定。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it } from 'vitest'
import i18n from '@/i18n'
import ChatComposerContextBar from './ChatComposerContextBar.vue'

let app: App<Element> | null = null

function mount(props: Record<string, unknown> = {}) {
  i18n.global.locale.value = 'en'
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(ChatComposerContextBar, props)
  app.use(i18n)
  app.mount(el)
  return el
}

const chipText = (el: HTMLElement) =>
  el.querySelector('.ccc-chip__text')?.textContent?.trim() ?? ''

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

describe('ChatComposerContextBar workspace binding (#21c)', () => {
  it('does not claim "No workspace" when bound but the snapshot is deferred (unknown)', async () => {
    const el = mount({
      workspace: null,
      workspaceStatus: 'unknown',
      canChooseProject: false,
      statusMessage: i18n.global.t('workspaces.activeProjectBlocksSending'),
    })
    await nextTick()
    const text = chipText(el)
    expect(text).not.toBe(i18n.global.t('chat.context.noWorkspace'))
    expect(text).toContain('could not be verified')
  })

  it('shows a checking placeholder for a bound resolving session, not "Choose workspace"', async () => {
    const el = mount({
      workspace: null,
      workspaceStatus: 'resolving',
      canChooseProject: true,
    })
    await nextTick()
    const text = chipText(el)
    expect(text).not.toBe(i18n.global.t('chat.context.chooseWorkspace'))
    expect(text).toBe(i18n.global.t('workspaces.activeProjectResolving'))
  })

  it('falls back to the path basename when a bound workspace has an empty name', async () => {
    const el = mount({
      workspace: { id: 'ws-9812eb699e7af57c', name: '', path: 'D:/repos/proj' },
      workspaceStatus: 'ready',
      canChooseProject: false,
    })
    await nextTick()
    expect(chipText(el)).toBe('proj')
    expect(chipText(el)).not.toBe(i18n.global.t('chat.context.noWorkspace'))
  })

  it('still shows "No workspace" when truly unbound (status none)', async () => {
    const el = mount({ workspace: null, workspaceStatus: 'none', canChooseProject: false })
    await nextTick()
    expect(chipText(el)).toBe(i18n.global.t('chat.context.noWorkspace'))
  })

  it('still shows "Choose workspace" when truly unbound and choosable', async () => {
    const el = mount({ workspace: null, workspaceStatus: 'none', canChooseProject: true })
    await nextTick()
    expect(chipText(el)).toBe(i18n.global.t('chat.context.chooseWorkspace'))
  })

  it('shows the workspace name when bound and resolved', async () => {
    const el = mount({
      workspace: { id: 'ws-1', name: 'Project A', path: 'D:/repos/project-a' },
      workspaceStatus: 'ready',
      canChooseProject: false,
    })
    await nextTick()
    expect(chipText(el)).toBe('Project A')
  })
})