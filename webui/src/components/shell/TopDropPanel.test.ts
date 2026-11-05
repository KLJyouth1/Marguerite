// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import TopDropPanel from './TopDropPanel.vue'
import type { PendingApproval } from '@/stores/app'

const apps: App[] = []

const APPROVAL: PendingApproval = {
  approvalId: 'ap-1',
  sessionKey: 's-1',
  tool: 'shell',
  command: 'npm run build',
}

function mountPanel(open: boolean) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const onClose = vi.fn()
  const onApproval = vi.fn()
  const app = createApp(TopDropPanel, {
    open,
    connection: 'ready',
    model: 'DeepSeek V4.1 Flash',
    runningCount: 1,
    approvalCount: 1,
    sidecarOfflineApprovals: 0,
    project: 'Marguerite',
    branch: 'master',
    approvals: [APPROVAL],
    shortcutHint: 'Ctrl+Shift+N',
    onClose,
    'onOpen-approval': onApproval,
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  return { host, onClose, onApproval }
}

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
})

describe('TopDropPanel — 非模态下拉', () => {
  it('是 dialog 但无 aria-modal；渲染系统状态 / 审批 / 通知', async () => {
    const { host } = mountPanel(true)
    await nextTick()
    const panel = host.querySelector<HTMLElement>('[data-testid="top-drop-panel"]')!
    expect(panel.getAttribute('role')).toBe('dialog')
    expect(panel.getAttribute('aria-modal')).toBeNull()
    expect(panel.getAttribute('data-modal')).toBe('false')
    expect(host.textContent).toContain('System status')
    expect(host.textContent).toContain('Pending approvals')
    expect(host.textContent).toContain('shell')
    expect(host.textContent).toContain('npm run build')
    expect(host.querySelector('[data-testid="top-drop-approvals"]')).not.toBeNull()
  })

  it('审批行的去裁决按钮 emit open-approval', async () => {
    const { host, onApproval } = mountPanel(true)
    await nextTick()
    host.querySelector<HTMLElement>('[data-testid="top-drop-approval-ap-1"]')!.click()
    expect(onApproval).toHaveBeenCalledWith(APPROVAL)
  })

  it('Esc 在捕获阶段关闭并阻止其他处理器', async () => {
    const { onClose } = mountPanel(true)
    await nextTick()
    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    document.dispatchEvent(escape)
    expect(escape.defaultPrevented).toBe(true)
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('关闭态不渲染面板', async () => {
    const { host } = mountPanel(false)
    await nextTick()
    expect(host.querySelector('[data-testid="top-drop-panel"]')).toBeNull()
  })
})
