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

describe('ChatComposerContextBar work location disclosure', () => {
  it('shows one chip with the current location instead of three always-on buttons', async () => {
    const el = mount({})
    await nextTick()

    const trigger = el.querySelector('[data-testid="ccc-location-trigger"]') as HTMLButtonElement | null
    expect(trigger).not.toBeNull()
    expect(trigger?.textContent).toContain(i18n.global.t('chat.context.locationLocal'))
    // 落地态不得常驻三枚位置按钮：它们把上下文条撑成第二行。
    expect(el.querySelectorAll('.ccc-location__item').length).toBe(0)
  })

  it('keeps the workspace chip as the first chip so existing contracts hold', async () => {
    const el = mount({ workspace: null, workspaceStatus: 'none', canChooseProject: false })
    await nextTick()
    expect(chipText(el)).toBe(i18n.global.t('chat.context.noWorkspace'))
  })

  it('opens a menu that still reports cloud as unavailable with its reason', async () => {
    const el = mount({})
    await nextTick()

    const trigger = el.querySelector('[data-testid="ccc-location-trigger"]') as HTMLButtonElement
    trigger.click()
    await nextTick()

    const options = el.querySelectorAll('[data-testid^="ccc-location-option-"]')
    expect(options.length).toBe(3)

    const cloud = el.querySelector('[data-testid="ccc-location-option-cloud"]') as HTMLButtonElement
    expect(cloud.disabled).toBe(true)
    expect(cloud.textContent).toContain(i18n.global.t('chat.context.locationNotConnected'))

    const local = el.querySelector('[data-testid="ccc-location-option-local"]') as HTMLButtonElement
    expect(local.disabled).toBe(false)
    expect(local.getAttribute('aria-current')).toBe('true')
  })

  it('closes the location menu on Escape', async () => {
    const el = mount({})
    await nextTick()

    const trigger = el.querySelector('[data-testid="ccc-location-trigger"]') as HTMLButtonElement
    trigger.click()
    await nextTick()
    expect(el.querySelector('[data-testid="ccc-location-option-local"]')).not.toBeNull()

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await nextTick()
    expect(el.querySelector('[data-testid="ccc-location-option-local"]')).toBeNull()
  })
})