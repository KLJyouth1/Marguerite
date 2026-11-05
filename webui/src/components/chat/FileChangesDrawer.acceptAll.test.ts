// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, type App } from 'vue'
import i18n from '@/i18n'
import { useToasts } from '@/composables/useToasts'
import FileChangesDrawer from './FileChangesDrawer.vue'

const rpc = vi.hoisted(() => ({
  supportsMethod: vi.fn(),
  call: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => rpc,
}))

const apps: App<Element>[] = []

beforeEach(() => {
  i18n.global.locale.value = 'en'
  rpc.supportsMethod.mockReset()
  rpc.call.mockReset()
  rpc.supportsMethod.mockImplementation(
    (method: string) => method === 'workspace.file_changes.list',
  )
  useToasts().toasts.value = []
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  useToasts().toasts.value = []
  vi.clearAllMocks()
})

async function settle() {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

function change(overrides: Record<string, unknown> = {}) {
  return {
    path: 'src/main.rs',
    kind: 'modify',
    before: 'a\nb',
    after: 'a\nB',
    tool: 'edit_file',
    ts: 1,
    ...overrides,
  }
}

/**
 * 抽屉只在 `open` 由 false → true 时拉取列表，所以用一层壳来驱动这个跳变。
 * rpc 只被 mock 到 `workspace.file_changes.list`：后端没有 accept 方法，
 * 「接受」是本地确认，下面的断言因此以卡片状态与 toast 为准。
 */
async function mountDrawer(items: Array<Record<string, unknown>>) {
  rpc.call.mockResolvedValue({ items })
  const open = ref(false)
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () => h(FileChangesDrawer, {
      open: open.value,
      onClose: () => { open.value = false },
    }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  open.value = true
  await settle()
  return { host, open }
}

function acceptAllButton(host: ParentNode): HTMLButtonElement | null {
  return host.querySelector<HTMLButtonElement>('[data-testid="file-changes-accept-all"]')
}

function acceptButtonLabels(host: ParentNode): string[] {
  return [...host.querySelectorAll<HTMLButtonElement>('.file-change-card__action--accept')]
    .map(button => button.textContent?.trim() ?? '')
}

function acceptButton(host: ParentNode, index: number): HTMLButtonElement {
  return host.querySelectorAll<HTMLButtonElement>('.file-change-card__action--accept')[index]
}

describe('FileChangesDrawer 接受全部', () => {
  it('无待接受时按钮隐藏', async () => {
    const { host } = await mountDrawer([])
    expect(acceptAllButton(host)).toBeNull()

    const single = await mountDrawer([change()])
    expect(acceptAllButton(single.host)).not.toBeNull()
    acceptButton(single.host, 0).click()
    await settle()
    expect(acceptAllButton(single.host)).toBeNull()
  })

  it('有待接受时显示待接受数量', async () => {
    const { host } = await mountDrawer([
      change({ path: 'a.rs', ts: 1 }),
      change({ path: 'b.rs', ts: 2 }),
      change({ path: 'c.rs', ts: 3 }),
    ])
    const button = acceptAllButton(host)!
    expect(button.textContent?.trim()).toBe('Accept · 3')

    acceptButton(host, 0).click()
    await settle()
    expect(acceptAllButton(host)?.textContent?.trim()).toBe('Accept · 2')
  })

  it('点击后按列表顺序逐个接受，且不发起额外 RPC', async () => {
    const { host } = await mountDrawer([
      change({ path: 'a.rs', ts: 1 }),
      change({ path: 'b.rs', ts: 2 }),
      change({ path: 'c.rs', ts: 3 }),
    ])
    expect(acceptButtonLabels(host)).toEqual(['Accept', 'Accept', 'Accept'])

    acceptAllButton(host)!.click()
    await settle()

    // 三张卡片各被接受一次（卡片自身有「已接受」幂等守卫，重复调用不会再翻转）
    expect(acceptButtonLabels(host)).toEqual(['Accepted', 'Accepted', 'Accepted'])
    // 只拉过一次列表，没有新增/伪造的 accept RPC
    expect(rpc.call).toHaveBeenCalledTimes(1)
    expect(rpc.call).toHaveBeenCalledWith('workspace.file_changes.list', { limit: 50 })
  })

  it('某项失败后停止，后续不再接受，错误可见', async () => {
    const { host } = await mountDrawer([
      change({ path: 'a.rs', ts: 1 }),
      // 病态条目（缺 path）：后端 `file_changes_revert` 对同样情形返回 invalid_params
      change({ path: '', ts: 2 }),
      change({ path: 'c.rs', ts: 3 }),
    ])

    acceptAllButton(host)!.click()
    await settle()

    expect(acceptButtonLabels(host)).toEqual(['Accepted', 'Accept', 'Accept'])
    const toasts = useToasts().toasts.value
    expect(toasts).toHaveLength(1)
    expect(toasts[0].tone).toBe('danger')
    expect(toasts[0].message).toBe("missing 'path'")
  })
})
