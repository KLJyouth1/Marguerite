// @vitest-environment happy-dom
// 项目树 ↔ 编辑器联动守卫：
//   · 双击文件必须发出「在工作台打开」事件（带上绝对路径与会话作用域）；
//   · 右键必须出现真实操作菜单（打开 / 重命名 / 删除 / 复制路径 …）。
import { createApp, defineComponent, h, nextTick, ref, type App } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import i18n from '@/i18n'
import FileExplorerPanel from './FileExplorerPanel.vue'
import { useRpcStore } from '@/stores/rpc'
import { EDITOR_WORKBENCH_OPEN_EVENT, type EditorWorkbenchOpenEventDetail } from '@/workbench/editorItems'

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true) }),
}))

let app: App<Element> | null = null
const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0))

function mount(
  rootPath = 'D:/work/proj',
  scopeId = 'sess-1',
  workspaceStatus: Record<string, unknown> = {
    root: 'D:/work/proj',
    bound: true,
    source: 'bound',
  },
) {
  i18n.global.locale.value = 'en'
  const el = document.createElement('div')
  document.body.appendChild(el)

  const pinia = createPinia()
  setActivePinia(pinia)

  const entries = [
    { name: 'src', path: 'D:/work/proj/src', kind: 'directory' as const },
    { name: 'main.ts', path: 'D:/work/proj/src/main.ts', kind: 'file' as const },
    { name: 'README.md', path: 'D:/work/proj/README.md', kind: 'file' as const },
  ]

  const call = vi.fn(async (method: string, _params?: Record<string, unknown>) => {
    if (method === 'sandbox.path.list') return { entries }
    if (method === 'workspace.status') return workspaceStatus
    return { ok: true }
  })
  const rpc = useRpcStore()
  ;(rpc as unknown as { call: typeof call }).call = call
  ;(rpc as unknown as { supportsMethod: (m: string) => boolean }).supportsMethod = () => true

  app = createApp(FileExplorerPanel, { rootPath, scopeId })
  app.use(pinia)
  app.use(i18n)
  app.mount(el)
  return { el, call }
}

beforeEach(() => {
  document.body.innerHTML = ''
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

describe('FileExplorerPanel', () => {
  it('lists the workspace root and opens a file in the editor on double-click', async () => {
    const { el } = mount()
    await flush()
    await nextTick()

    const rows = Array.from(el.querySelectorAll<HTMLElement>('.fx__row'))
    expect(rows).toHaveLength(3)

    const events: EditorWorkbenchOpenEventDetail[] = []
    const listener = (event: Event) => {
      events.push((event as CustomEvent<EditorWorkbenchOpenEventDetail>).detail)
    }
    window.addEventListener(EDITOR_WORKBENCH_OPEN_EVENT, listener)

    const file = rows.find(row => row.textContent?.includes('README.md'))
    expect(file).toBeTruthy()
    file!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
    await nextTick()

    expect(events).toHaveLength(1)
    expect(events[0].path).toBe('D:/work/proj/README.md')
    expect(events[0].scopeId).toBe('sess-1')
    window.removeEventListener(EDITOR_WORKBENCH_OPEN_EVENT, listener)
  })

  it('shows a real context menu on right-click', async () => {
    const { el } = mount()
    await flush()
    await nextTick()

    const file = Array.from(el.querySelectorAll<HTMLElement>('.fx__row'))
      .find(row => row.textContent?.includes('main.ts'))!
    file.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 40, clientY: 60 }))
    await nextTick()

    const menu = document.body.querySelector('.fx-menu')
    expect(menu).toBeTruthy()
    const labels = Array.from(menu!.querySelectorAll('.fx-menu__item')).map(item => item.textContent?.trim())
    expect(labels).toContain('Open in code editor')
    expect(labels).toContain('Rename')
    expect(labels).toContain('Delete')
    expect(labels).toContain('Copy path')
  })

  it('keeps POSIX separators when creating a file', async () => {
    const { el, call } = mount()
    await flush()
    await nextTick()

    el.querySelectorAll<HTMLButtonElement>('.fx__icon')[1]?.click()
    await nextTick()
    const input = document.body.querySelector<HTMLInputElement>('#fx-name-input')!
    input.value = 'notes.md'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    document.body.querySelector<HTMLFormElement>('.fx-dialog')!
      .dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }))
    await flush()

    expect(call).toHaveBeenCalledWith('workspace.file.write', {
      path: 'D:/work/proj/notes.md',
      content: '',
      projectPath: 'D:/work/proj',
    })
  })

  it('refreshes the real POSIX parent after deleting a root file', async () => {
    const { el, call } = mount()
    await flush()
    await nextTick()

    const file = Array.from(el.querySelectorAll<HTMLElement>('.fx__row'))
      .find(row => row.textContent?.includes('README.md'))!
    file.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }))
    await nextTick()
    const deleteButton = Array.from(document.body.querySelectorAll<HTMLButtonElement>('.fx-menu__item'))
      .find(button => button.textContent?.includes('Delete'))!
    deleteButton.click()
    await flush()
    await flush()

    expect(call).toHaveBeenCalledWith('workspace.file.delete', {
      path: 'D:/work/proj/README.md',
      projectPath: 'D:/work/proj',
      recursive: false,
    })
    const listPaths = call.mock.calls
      .filter(([method]) => method === 'sandbox.path.list')
      .map(([, params]) => (params as { path?: string } | undefined)?.path)
    expect(listPaths[listPaths.length - 1]).toBe('D:/work/proj')
  })

  it('prefers the backend bound root over a stale rootPath prop', async () => {
    // 真缺陷回归：选完目录但草稿还没发首条消息时，会话元数据（props.rootPath）仍是旧 root；
    // 后端 workspace.status 已 bound=true 并给出权威 root，侧栏必须以它为准。
    const { el, call } = mount('D:/old/proj', 'sess-1', {
      root: 'D:/new/proj',
      bound: true,
      source: 'bound',
    })
    await flush()
    await flush()

    expect(el.querySelector('.fx__root')?.getAttribute('title')).toBe('D:/new/proj')
    const listPaths = call.mock.calls
      .filter(([method]) => method === 'sandbox.path.list')
      .map(([, params]) => (params as { path?: string } | undefined)?.path)
    expect(listPaths[listPaths.length - 1]).toBe('D:/new/proj')
  })

  it('follows a new rootPath prop after the user picks a project directory', async () => {
    // 选目录成功后 ChatView 会把 activeWorkspace.path 换成新目录 → props.rootPath 变化；
    // 侧栏必须重新解析 root 并列出新目录，而不是停在旧 root。
    i18n.global.locale.value = 'en'
    const el = document.createElement('div')
    document.body.appendChild(el)
    const pinia = createPinia()
    setActivePinia(pinia)

    const rootPath = ref('D:/old/proj')
    const listPaths: Array<string | undefined> = []
    const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
      if (method === 'workspace.status') {
        return { root: rootPath.value, bound: true, source: 'bound' }
      }
      if (method === 'sandbox.path.list') {
        listPaths.push((params as { path?: string } | undefined)?.path)
        return { entries: [] }
      }
      return { ok: true }
    })
    const rpc = useRpcStore()
    ;(rpc as unknown as { call: typeof call }).call = call
    ;(rpc as unknown as { supportsMethod: (m: string) => boolean }).supportsMethod = () => true

    const Wrapper = defineComponent({
      setup() {
        return () => h(FileExplorerPanel, { rootPath: rootPath.value, scopeId: 'sess-1' })
      },
    })
    app = createApp(Wrapper)
    app.use(pinia)
    app.use(i18n)
    app.mount(el)
    await flush()
    await flush()
    expect(el.querySelector('.fx__root')?.getAttribute('title')).toBe('D:/old/proj')

    rootPath.value = 'D:/new/proj'
    await flush()
    await flush()
    await nextTick()

    expect(el.querySelector('.fx__root')?.getAttribute('title')).toBe('D:/new/proj')
    expect(listPaths[listPaths.length - 1]).toBe('D:/new/proj')
  })

  it('warns when workspace.status reports an unbound default root instead of a project', async () => {
    const { el } = mount('', 'sess-1', {
      root: 'C:/Users/Administrator',
      bound: false,
      source: 'appdata',
      guidance: 'NOT A PROJECT: app default folder',
    })
    await flush()
    await flush()

    const hint = el.querySelector<HTMLElement>('[data-testid="explorer-unbound"]')
    expect(hint).not.toBeNull()
    expect(hint!.textContent).toContain('No project bound')
    expect(el.querySelector('.fx__root')?.classList.contains('is-unbound')).toBe(true)
    expect(el.querySelector('.fx__root')?.getAttribute('title'))
      .toContain('NOT A PROJECT')
  })

  it('asks workspace.status with the session key so a bound session is not misreported', async () => {
    // 真缺陷回归：面板早期不传 sessionKey，后端 workspace_status 只认 path/projectPath，
    // 于是 props.rootPath 为空时 bound 恒为 false，已绑定会话也被误报「未绑定」。
    const { el, call } = mount('', 'sess-1', {
      root: 'D:/work/proj',
      bound: true,
      source: 'bound',
      guidance: 'BOUND',
    })
    await flush()
    await flush()

    expect(call).toHaveBeenCalledWith('workspace.status', expect.objectContaining({
      sessionKey: 'sess-1',
    }))
    expect(el.querySelector('[data-testid="explorer-unbound"]')).toBeNull()
    expect(el.querySelector('.fx__root')?.getAttribute('title')).toBe('D:/work/proj')
  })

  it('warns even when a rootPath prop exists but the backend reports a missing binding', async () => {
    // 目录被删/移动后 Workspace::resolve 标 Missing → bound=false；
    // 不能用「props.rootPath 非空」代理绑定状态。
    const { el } = mount('D:/work/proj', 'sess-1', {
      root: 'D:/work/proj',
      bound: false,
      source: 'missing',
      guidance: 'PATH MISSING',
    })
    await flush()
    await flush()

    expect(el.querySelector('[data-testid="explorer-unbound"]')).not.toBeNull()
    expect(el.querySelector('.fx__root')?.getAttribute('title')).toContain('PATH MISSING')
  })

  it('re-resolves binding when the session key changes even if rootPath stays empty (#21c)', async () => {
    // 真缺陷回归：RightSidebar 切会话时不带 :key 重挂面板，只改 props。绑定态由
    // sessionKey 驱动（ensureRoot 带它调 workspace.status）。旧实现只 watch rootPath，
    // 新会话 rootPath 仍为空（延迟字段）但已绑定时不会重新解析 → 沿用上一会话的「未绑定」。
    i18n.global.locale.value = 'en'
    const el = document.createElement('div')
    document.body.appendChild(el)
    const pinia = createPinia()
    setActivePinia(pinia)

    const statusCalls: Array<Record<string, unknown> | undefined> = []
    let bound = false
    const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
      if (method === 'workspace.status') {
        statusCalls.push(params)
        return bound
          ? { root: 'D:/work/proj', bound: true, source: 'bound' }
          : { root: 'C:/Users/Administrator', bound: false, source: 'appdata', guidance: 'NOT A PROJECT' }
      }
      if (method === 'sandbox.path.list') return { entries: [] }
      return { ok: true }
    })
    const rpc = useRpcStore()
    ;(rpc as unknown as { call: typeof call }).call = call
    ;(rpc as unknown as { supportsMethod: (m: string) => boolean }).supportsMethod = () => true

    const scopeId = ref('sess-unbound')
    const Wrapper = defineComponent({
      setup() {
        return () => h(FileExplorerPanel, { rootPath: '', scopeId: scopeId.value })
      },
    })
    app = createApp(Wrapper)
    app.use(pinia)
    app.use(i18n)
    app.mount(el)
    await flush()
    await flush()

    // 初始会话未绑定 → 显示未绑定提示。
    expect(el.querySelector('[data-testid="explorer-unbound"]')).not.toBeNull()

    // 切到已绑定会话：rootPath 仍为空，只有 scopeId 变化；后端现在返回 bound=true。
    bound = true
    scopeId.value = 'sess-bound'
    await flush()
    await flush()
    await nextTick()

    // 必须带新 sessionKey 重新解析，且不再误报未绑定。
    expect(statusCalls.some(params => params?.sessionKey === 'sess-bound')).toBe(true)
    expect(el.querySelector('[data-testid="explorer-unbound"]')).toBeNull()
  })
})
