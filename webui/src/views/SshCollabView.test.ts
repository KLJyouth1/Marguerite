// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', () => {
  const call = vi.fn()
  h.call = call
  return { useRpcStore: () => ({ call }) }
})

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true) }),
}))

import SshCollabView from './SshCollabView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))
const host = { name: 'alpha', host: '127.0.0.2', port: 22, user: 'root', key: null }

function installDefaults(listResult: unknown = { ok: true, entries: [host] }) {
  h.call.mockImplementation(async (method: string) => {
    if (method === 'collab.ssh.list') return listResult
    return { ok: true, entries: [host] }
  })
}

async function mountView(listResult?: unknown): Promise<HTMLElement> {
  installDefaults(listResult)
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(SshCollabView)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

function clickButton(el: HTMLElement, label: string): void {
  const button = [...el.querySelectorAll('button')]
    .find(candidate => candidate.textContent?.trim() === label)
  if (!button) throw new Error(`button not found: ${label}`)
  button.click()
}

function setInput(input: HTMLInputElement | HTMLTextAreaElement, value: string): void {
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('SshCollabView business failures', () => {
  it('新增 ok:false：显示 error 且保留用户输入', async () => {
    const el = await mountView()
    h.call.mockImplementation(async (method: string) => {
      if (method === 'collab.ssh.add') return { ok: false, error: 'port invalid' }
      return { ok: true, entries: [host] }
    })
    const form = el.querySelectorAll('.ssh-form')[0]
    const inputs = [...form.querySelectorAll('input')]
    setInput(inputs[0], 'beta')
    setInput(inputs[1], '127.0.0.3')
    setInput(inputs[2], 'admin')
    await nextTick()
    clickButton(form as HTMLElement, i18n.global.t('sshCollab.add'))
    await flush()

    expect(el.textContent).toContain('port invalid')
    expect(inputs[0].value).toBe('beta')
    expect(inputs[1].value).toBe('127.0.0.3')
    expect(inputs[2].value).toBe('admin')
  })

  it('删除 ok:false：显示 error 且不伪造删除结果', async () => {
    const el = await mountView()
    h.call.mockImplementation(async (method: string) => {
      if (method === 'collab.ssh.remove') return { ok: false, error: 'host missing', entries: [host] }
      return { ok: true, entries: [host] }
    })
    clickButton(el, i18n.global.t('sshCollab.delete'))
    await flush()

    expect(el.textContent).toContain('host missing')
    expect(el.textContent).toContain('alpha')
  })

  it('远程执行 ok:false：展示后端 error 而不只显示通用 failure', async () => {
    const el = await mountView()
    h.call.mockImplementation(async (method: string) => {
      if (method === 'collab.ssh.exec') return { ok: false, error: 'APPROVAL_BLOCKED' }
      return { ok: true, entries: [host] }
    })
    const select = el.querySelector<HTMLSelectElement>('select')!
    select.value = 'alpha'
    select.dispatchEvent(new Event('change', { bubbles: true }))
    const command = el.querySelector<HTMLInputElement>('.ssh-exec-cmd')!
    setInput(command, 'uname -a')
    await nextTick()
    clickButton(el, i18n.global.t('sshCollab.run'))
    await flush()

    expect(el.textContent).toContain('APPROVAL_BLOCKED')
  })

  it('列表 ok:false：显示 error，不把台账故障伪装成空主机列表', async () => {
    const el = await mountView({ ok: false, error: 'ledger unavailable', entries: [] })
    expect(el.textContent).toContain('ledger unavailable')
  })
})
