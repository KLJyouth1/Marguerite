// @vitest-environment happy-dom
// WP-C 任务悬浮球（task-overlay）· 断链修复的回归锚点。
//
// 原缺陷：悬浮球**点击只会 hideOverlay**（把自己藏掉）——「点浮球回到对话」这条
// 产品承诺在代码里根本不存在。这里守住五件事：
//   1. 点击球体 → `rpc.call('taskBall.focusConversation')`，且**不再**调用 hide；
//   2. 运行中数量来自 `taskBall.status.pending`（前端不在自己数 sessions.list）；
//   3. 有未读完成提醒 → 脉冲角标 + 「查看结果(n)」带数量；点结果先标已读再唤浮窗；
//   4. 菜单三项，隐藏走 `taskBall.hide`（窗口由宿主隐藏，前端只表达意图）；
//   5. 全链路**不碰** `window.__TAURI__`（PRD 约束 5：桌面能力必须走 gateway RPC），
//      RPC 不可达时静默降级为 0，不抛错、不弹窗。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const rpcMocks = vi.hoisted(() => ({
  call: vi.fn(),
  on: vi.fn(() => () => {}),
  waitForConnection: vi.fn(async () => undefined),
  isConnected: true,
}))

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpcMocks }))

const messages: Record<string, string> = {
  'taskOverlay.hint': 'Click to open the conversation',
  'taskOverlay.idle': 'No running tasks',
  'taskBall.title': 'Task ball',
  'taskBall.idle': 'No running tasks',
  'taskBall.aria': 'Task ball: {count} running',
  'taskBall.newTask': 'New task',
  'taskBall.openResult': 'Results ({count})',
  'taskBall.hide': 'Hide task ball',
  'taskBall.notify.done': 'Task finished',
  'taskBall.notify.failed': 'Task failed',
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

import TaskOverlayView from './TaskOverlayView.vue'

let app: App<Element> | null = null

const flush = () => new Promise<void>(resolve => setTimeout(resolve, 0))

const NOTIFY_SESSION = 'agent:main:webchat:ui-a1b2c3'

function statusPayload(overrides: Record<string, unknown> = {}) {
  return {
    exists: true,
    enabled: true,
    pending: 3,
    notifications: [
      { session: NOTIFY_SESSION, title: 'Refactor', status: 'done', severity: 'info', at: 1_730_000_000 },
    ],
    ...overrides,
  }
}

async function mount(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(TaskOverlayView)
  app.mount(el)
  await flush()
  await nextTick()
  return el
}

function ball(el: HTMLElement): HTMLElement {
  const node = el.querySelector<HTMLElement>('[data-testid="task-overlay-button"]')
  expect(node, '球体必须渲染（无壳时也不能消失）').toBeTruthy()
  return node!
}

function menuItems(el: HTMLElement): HTMLButtonElement[] {
  return Array.from(el.querySelectorAll<HTMLButtonElement>('[data-testid="task-overlay-menu"] [role="menuitem"]'))
}

/** 调用过的 RPC 方法名（按调用顺序）。 */
function calledMethods(): string[] {
  return rpcMocks.call.mock.calls.map(call => String(call[0]))
}

async function openMenu(el: HTMLElement): Promise<void> {
  el.querySelector('[data-testid="task-overlay"]')!.dispatchEvent(
    new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
  )
  await nextTick()
}

beforeEach(() => {
  rpcMocks.on.mockClear()
  rpcMocks.waitForConnection.mockClear()
  rpcMocks.call.mockReset()
  rpcMocks.call.mockImplementation(async (method: string) => {
    if (method === 'taskBall.status') return statusPayload()
    if (method === 'taskBall.openResult') return { method: 'task.receipt', session: NOTIFY_SESSION }
    return {}
  })
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

describe('TaskOverlayView · 浮球交互', () => {
  it('点击球体唤起居中对话浮窗，而不是把自己藏掉', async () => {
    const el = await mount()
    ball(el).click()
    await flush()

    expect(calledMethods()).toContain('taskBall.focusConversation')
    // 原断链的写法就是这条：点击 = 隐藏自己。它必须彻底消失。
    expect(calledMethods()).not.toContain('taskBall.hide')
    // 有未读提醒时，浮窗直接落在该会话上
    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.focusConversation', { session: NOTIFY_SESSION })
  })

  it('运行中数量取自 taskBall.status.pending，并带旋转指示', async () => {
    const el = await mount()

    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.status', {})
    expect(el.querySelector('[data-testid="task-overlay-count"]')?.textContent?.trim()).toBe('3')
    expect(ball(el).classList.contains('is-running')).toBe(true)
    expect(ball(el).getAttribute('aria-label')).toBe('Task ball: 3 running')
    // 空闲圆点在运行中不该同时出现
    expect(el.querySelector('[data-testid="task-overlay-idle"]')).toBeNull()
  })

  it('有未读完成提醒时球体带脉冲角标，「查看结果」带数量', async () => {
    const el = await mount()

    const pulse = el.querySelector('[data-testid="task-overlay-pulse"]')
    expect(pulse, '未读提醒必须看得见').toBeTruthy()
    expect(pulse!.classList.contains('is-pulsing')).toBe(true)
    // 角标本身不是装饰：读屏要能听到「有任务结束」，而不是「有一个点」
    expect(pulse!.getAttribute('aria-label')).toBe('Task finished')

    await openMenu(el)
    expect(menuItems(el)[1].textContent?.trim()).toBe('Results (1)')
    expect(menuItems(el)[1].disabled).toBe(false)
  })

  it('右键弹出三项菜单；「隐藏浮球」只发 taskBall.hide', async () => {
    const el = await mount()
    await openMenu(el)

    expect(el.querySelector('[data-testid="task-overlay-menu"]')!.getAttribute('role')).toBe('menu')
    expect(menuItems(el)).toHaveLength(3)

    menuItems(el)[2].click()
    await flush()

    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.hide', {})
    // 窗口由宿主隐藏，前端不该顺手再唤一个浮窗出来
    expect(calledMethods()).not.toContain('taskBall.focusConversation')
  })

  it('查看结果：先标已读、再带 session 唤浮窗', async () => {
    const el = await mount()
    await openMenu(el)

    menuItems(el)[1].click()
    await flush()

    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.openResult', { session: NOTIFY_SESSION })
    // session 由 core 的 focusConversation 透传到宿主 focus_conversation(session)，
    // 浮窗据此带 `?session=` 直接落在该会话（不需要跨窗口交接）。
    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.focusConversation', { session: NOTIFY_SESSION })
    // 本窗口内立刻消掉角标，不必再等一次 status
    expect(el.querySelector('[data-testid="task-overlay-pulse"]')).toBeNull()
  })

  it('打开结果失败：保留未读角标且不伪装成已读', async () => {
    rpcMocks.call.mockImplementation(async (method: string) => {
      if (method === 'taskBall.status') return statusPayload()
      if (method === 'taskBall.openResult') throw new Error('receipt unavailable')
      return {}
    })
    const el = await mount()
    await openMenu(el)

    menuItems(el)[1].click()
    await flush()

    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.openResult', { session: NOTIFY_SESSION })
    expect(calledMethods()).not.toContain('taskBall.focusConversation')
    expect(el.querySelector('[data-testid="task-overlay-pulse"]')).not.toBeNull()
  })

  it('新建任务：只唤浮窗、不带 session（浮窗自己出表单）', async () => {
    const el = await mount()
    await openMenu(el)

    menuItems(el)[0].click()
    await flush()

    expect(rpcMocks.call).toHaveBeenCalledWith('taskBall.focusConversation', {})
  })

  it('长按 600ms 打开菜单，抬起时不误触「唤浮窗」', async () => {
    const el = await mount()
    const target = ball(el)

    target.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0 }))
    await new Promise(resolve => setTimeout(resolve, 650))
    await nextTick()

    expect(el.querySelector('[data-testid="task-overlay-menu"]'), '长按应弹出菜单').toBeTruthy()

    target.dispatchEvent(new MouseEvent('pointerup', { bubbles: true }))
    target.click()
    await flush()

    expect(calledMethods()).not.toContain('taskBall.focusConversation')
  })

  it('全链路不碰 window.__TAURI__（桌面能力只走 gateway RPC）', async () => {
    const el = await mount()
    const scope = window as unknown as {
      __TAURI__?: { core?: { invoke?: unknown } }
      __TAURI_INTERNALS__?: { core?: { invoke?: unknown } }
    }
    // 就算壳把 invoke 摆在这儿，点击也不该用它 —— 用了就是绕过网关。
    const invoke = vi.fn(async () => ({}))
    scope.__TAURI__ = { core: { invoke } }
    try {
      ball(el).click()
      await openMenu(el)
      menuItems(el)[2].click()
      await flush()

      expect(invoke).not.toHaveBeenCalled()
      expect(calledMethods()).toContain('taskBall.focusConversation')
      expect(calledMethods()).toContain('taskBall.hide')
    } finally {
      delete scope.__TAURI__
      delete scope.__TAURI_INTERNALS__
    }
  })

  it('RPC 不可达时退成中性空态（0 运行中，不抛错、不弹窗）', async () => {
    rpcMocks.call.mockRejectedValue(new Error('gateway offline'))
    const el = await mount()

    expect(el.querySelector('[data-testid="task-overlay-count"]')).toBeNull()
    expect(el.querySelector('[data-testid="task-overlay-idle"]')).toBeTruthy()
    expect(ball(el).classList.contains('is-running')).toBe(false)
    expect(ball(el).getAttribute('aria-label')).toBe('No running tasks')
    expect(el.querySelector('[data-testid="task-overlay-pulse"]')).toBeNull()
    expect(el.querySelector('[role="alert"]')).toBeNull()
  })
})
