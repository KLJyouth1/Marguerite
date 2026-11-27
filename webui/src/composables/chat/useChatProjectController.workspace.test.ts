// @vitest-environment happy-dom
// 真缺陷回归：选完项目目录后，右栏（FileExplorerPanel）读的是当前会话的
// activeWorkspace.path —— 控制器必须立即把快照指向新目录，否则草稿发出首条
// 消息前侧栏仍显示旧 root / AppData。
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, ref } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import i18n from '@/i18n'
import { useChatViewState } from '@/views/chat/useChatViewState'
import { useActiveProjectWorkspace } from '@/composables/useActiveProjectWorkspace'
import { useChatProjectController, type ChatProjectControllerDeps } from './useChatProjectController'

const NEW_WORKSPACE = {
  id: 'proj-new',
  name: 'new',
  path: 'D:/new/proj',
  taskCount: 0,
  pinned: false,
  available: true,
  lastOpenedAt: '',
}

type Controller = ReturnType<typeof useChatProjectController>
type ActiveWorkspace = ReturnType<typeof useActiveProjectWorkspace>

let app: ReturnType<typeof createApp> | null = null

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  localStorage.clear()
})

function mountController(options: { boundPath?: string } = {}) {
  const pinia = createPinia()
  setActivePinia(pinia)
  let controller: Controller | null = null
  let active: ActiveWorkspace | null = null
  const openWorkspace = vi.fn(async () => NEW_WORKSPACE)
  const requestFreshTask = vi.fn()
  const goToDraft = vi.fn()

  const Comp = defineComponent({
    setup() {
      active = useActiveProjectWorkspace()
      if (options.boundPath) {
        active.beginProjectDraft({
          id: 'proj-old',
          name: 'old',
          path: options.boundPath,
          available: true,
          removed: false,
        })
      }
      const deps = {
        rpc: { canChooseProject: true },
        confirm: vi.fn(async () => true),
        projectWorkspaces: { openWorkspace },
        activeProjectWorkspace: active,
        freshTaskDraft: { requestFreshTask },
        draftProjectHydration: {},
        chatSessionRoute: {
          draftAgentId: () => 'marguerite',
          goToDraft,
          isDraftRoute: () => false,
          readProjectFromUrl: () => null,
        },
        chatSessionSubscription: { retrySessionMetadata: vi.fn() },
        chatSessionRuntime: { startDraftSession: vi.fn() },
        isStreaming: ref(false),
        isDesktopViewport: ref(true),
        setProvisionalDraftUsed: vi.fn(),
      } as unknown as ChatProjectControllerDeps
      controller = useChatProjectController(useChatViewState(), deps)
      return () => null
    },
  })

  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(Comp)
  app.use(pinia)
  app.use(i18n)
  app.mount(el)

  return {
    controller: () => controller!,
    active: () => active!,
    openWorkspace,
    requestFreshTask,
    goToDraft,
  }
}

describe('chooseProjectPath workspace snapshot', () => {
  it('binds the chosen project to the current session immediately', async () => {
    const ctx = mountController()
    expect(ctx.active().activeWorkspace.value).toBeNull()

    await ctx.controller().chooseProjectPath('D:/new/proj')

    expect(ctx.openWorkspace).toHaveBeenCalledWith('D:/new/proj')
    expect(ctx.active().boundWorkspaceId.value).toBe('proj-new')
    expect(ctx.active().activeWorkspace.value?.path).toBe('D:/new/proj')
    expect(ctx.active().status.value).toBe('ready')
    // 原有流程语义不变：仍然请求新草稿并跳转草稿路由。
    expect(ctx.requestFreshTask).toHaveBeenCalled()
    expect(ctx.goToDraft).toHaveBeenCalled()
  })

  it('refreshes an already bound session snapshot without creating a new session', async () => {
    const ctx = mountController({ boundPath: 'D:/old/proj' })
    expect(ctx.active().activeWorkspace.value?.path).toBe('D:/old/proj')

    await ctx.controller().chooseProjectPath('D:/new/proj')

    expect(ctx.active().boundWorkspaceId.value).toBe('proj-new')
    expect(ctx.active().activeWorkspace.value?.path).toBe('D:/new/proj')
  })
})