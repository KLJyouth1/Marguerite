// @vitest-environment happy-dom
// 快照恢复的「二次确认」是破坏性动作的唯一闸门，因此单独锁三条行为：
//   1) 确认态绑定具体路径：填 A → 确认 → 改 B → 再点，绝不执行 A；
//   2) 同一路径连点两次才真正执行，且参数就是那一条路径；
//   3) 确认态有有效期：超过 60s 自动失效，避免挂着的确认被误点执行。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi, type Mock } from 'vitest'
import i18n from '@/i18n'

// 显式声明为「可调用函数」的 Mock：`vi.fn()` 默认的 Procedure 是
// 「可调用 ∪ 可构造」的联合类型，直接调用 `getMockImplementation()` 的返回值会报 TS2349。
type RpcCallMock = Mock<(method: string, params?: unknown) => Promise<unknown>>

const h = vi.hoisted(() => ({
  call: null as unknown as RpcCallMock,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => reactive({
      call,
      state: 'connected',
      isConnected: true,
      waitForConnection: vi.fn(async () => undefined),
      supportsMethod: () => true,
      on: () => () => {},
    }),
  }
})

vi.mock('vue-router', () => ({
  useRoute: () => ({ query: {} }),
}))

import WorkspaceEditorView from './WorkspaceEditorView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

async function mountView(): Promise<HTMLElement> {
  // 调用历史必须逐用例清零：否则上一条用例的 restore 调用会被下一条的计数断言捡到。
  h.call.mockClear()
  h.call.mockImplementation(async (method: string) => {
    switch (method) {
      case 'workspace.status': return { root: 'D:/ws' }
      case 'workspace.file.list': return { entries: [] }
      case 'workspace.file.read': return { ok: true, content: '', bytes: 0 }
      case 'sandbox.snapshot.create': return { ok: true, snapshot: { archivePath: 'D:/ws/out.tar.zst' } }
      case 'sandbox.snapshot.restore': return { ok: true, verified: true, restore: { filesRestored: 3 } }
      default: return {}
    }
  })
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(WorkspaceEditorView)
  app.use(i18n)
  app.mount(el)
  await flush()
  await nextTick()
  return el
}

function pathInput(el: HTMLElement): HTMLInputElement {
  const input = el.querySelector<HTMLInputElement>('[data-testid="editor-snapshot-path"]')
  if (!input) throw new Error('未找到快照路径输入框')
  return input
}

function restoreButton(el: HTMLElement): HTMLButtonElement {
  const button = el.querySelector<HTMLButtonElement>('[data-testid="editor-snapshot-restore"]')
  if (!button) throw new Error('未找到恢复按钮')
  return button
}

async function typePath(el: HTMLElement, value: string) {
  const input = pathInput(el)
  input.value = value
  input.dispatchEvent(new Event('input'))
  await nextTick()
}

const restoreCalls = () => h.call.mock.calls.filter(call => call[0] === 'sandbox.snapshot.restore')

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.useRealTimers()
})

describe('WorkspaceEditorView 复用搜索 RPC 诚实性', () => {
  // 后端 code.reuse.search 以 resolve 形式回 { ok:false, error }；旧实现只看 data.items，
  // 于是失败被渲染成「0 条结果」，用户以为真的没匹配到。
  it('code.reuse.search 回 ok:false 时展示不可用原因，不吞成空结果', async () => {
    const el = await mountView()
    const base = h.call.getMockImplementation()!
    h.call.mockImplementation(async (method: string, params?: unknown) => {
      if (method === 'code.reuse.search') {
        return { ok: false, items: [], count: 0, error: 'index missing' }
      }
      return base(method, params)
    })

    const searchLabel = i18n.global.t('workspaceEditor.reuseSearch')
    const input = el.querySelector<HTMLInputElement>(`input[aria-label="${searchLabel}"]`)
    expect(input).toBeTruthy()
    input!.value = 'snapshot'
    input!.dispatchEvent(new Event('input'))
    await nextTick()

    const button = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(item => (item.textContent || '').trim() === searchLabel)
    expect(button).toBeTruthy()
    button!.click()
    await flush()
    await nextTick()

    const message = el.querySelector('.editor-reuse__message')?.textContent ?? ''
    expect(message).toBe(i18n.global.t('workspaceEditor.reuseUnavailable', { reason: 'index missing' }))
  })
})

describe('WorkspaceEditorView 快照恢复二次确认', () => {
  it('确认期间改了目标路径：不执行旧路径，要求重新确认', async () => {
    const el = await mountView()
    await typePath(el, 'D:/ws/A.tar.zst')
    restoreButton(el).click()
    await nextTick()

    await typePath(el, 'D:/ws/B.tar.zst')
    restoreButton(el).click()
    await flush()

    expect(restoreCalls()).toHaveLength(0)
    const message = el.querySelector('[data-testid="editor-snapshot-message"]')?.textContent ?? ''
    expect(message).toBe(i18n.global.t('workspaceEditor.snapshotTargetChanged'))
  })

  it('同一路径连点两次才执行，且执行参数就是该路径', async () => {
    const el = await mountView()
    await typePath(el, 'D:/ws/A.tar.zst')
    restoreButton(el).click()
    await nextTick()
    expect(restoreCalls()).toHaveLength(0)

    restoreButton(el).click()
    await flush()

    const calls = restoreCalls()
    expect(calls).toHaveLength(1)
    expect((calls[0][1] as Record<string, unknown>).snapshotPath).toBe('D:/ws/A.tar.zst')
  })

  it('确认态 60s 后失效：过期再点不会直接执行', async () => {
    const el = await mountView()
    // 不依赖 fake timers（happy-dom 下组件里的 setTimeout 与 vi 的假时钟不保证同源），
    // 直接抓住组件注册的定时器，断言它的延迟就是 60s，再手动触发回调模拟「挂过期」。
    const timers: Array<{ handler: () => void; delay: number }> = []
    const spy = vi.spyOn(globalThis, 'setTimeout').mockImplementation(((
      handler: () => void,
      delay?: number,
    ) => {
      timers.push({ handler, delay: Number(delay ?? 0) })
      return 0 as unknown as ReturnType<typeof setTimeout>
    }) as unknown as typeof setTimeout)
    try {
      await typePath(el, 'D:/ws/A.tar.zst')
      restoreButton(el).click()
      await nextTick()

      expect(timers).toHaveLength(1)
      expect(timers[0].delay).toBe(60_000)
      expect(restoreButton(el).textContent?.trim()).toBe(i18n.global.t('workspaceEditor.snapshotRestoreArmed'))

      timers[0].handler()
      await nextTick()
      expect(restoreButton(el).textContent?.trim()).toBe(i18n.global.t('workspaceEditor.snapshotRestore'))

      restoreButton(el).click()
      await nextTick()
      expect(restoreCalls()).toHaveLength(0)
      // 过期后第一次点击只是重新进入确认态
      expect(restoreButton(el).textContent?.trim()).toBe(i18n.global.t('workspaceEditor.snapshotRestoreArmed'))
    } finally {
      spy.mockRestore()
    }
  })
})
