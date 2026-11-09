// @vitest-environment happy-dom
// 线 B 前端入口的契约测试：MiniappView 只消费 miniapp.* 三个 RPC 方法，
// 空 brief 不得发请求、失败必须可见（miniapp.failed 文案，不崩页面）、
// diagnose → fix 走 mock 全流程。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  const store = reactive({
    call,
    state: 'connected',
    on: vi.fn(() => () => {}),
    get isConnected() {
      return true
    },
  })
  h.call = call
  return { useRpcStore: () => store }
})

import MiniappView from '@/views/MiniappView.vue'
import { sharedRoutes } from '@/router/sharedRoutes'
import { useToasts } from '@/composables/useToasts'

const { toasts } = useToasts()

let app: App<Element> | null = null

const flush = () => new Promise((r) => setTimeout(r, 0))

async function mountView(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(MiniappView)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return el
}

function clickButton(el: HTMLElement, text: string): void {
  const btn = [...el.querySelectorAll('button')].find((b) =>
    b.textContent?.includes(text),
  )
  if (!btn) throw new Error(`找不到按钮: ${text}`)
  btn.click()
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  toasts.value = []
  vi.clearAllMocks()
})

describe('MiniappView', () => {
  it('渲染 wechat / douyin / alipay 三个平台选项', async () => {
    const el = await mountView()
    const group = el.querySelector('[data-testid="miniapp-platform"]')!
    const options = [...group.querySelectorAll('button')].map((b) =>
      b.textContent?.trim(),
    )
    expect(options).toEqual(['wechat', 'douyin', 'alipay'])
    // 默认选中 wechat
    const active = group.querySelector('.is-active')
    expect(active?.textContent?.trim()).toBe('wechat')
  })

  it('空态使用统一 EmptyState，并给出「如何开始」的说明', async () => {
    const el = await mountView()

    const empty = el.querySelector('[data-testid="miniapp-empty"]')
    expect(empty).toBeTruthy()
    expect(empty?.textContent).toContain(i18n.global.t('miniapp.empty.title'))
    expect(empty?.textContent).toContain(i18n.global.t('miniapp.empty.body'))
  })

  it('空 brief 点击生成不发请求，但必须给出可读提示', async () => {
    const el = await mountView()
    h.call.mockClear()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()
    await flush()
    expect(h.call).not.toHaveBeenCalled()
    expect(toasts.value.some(t => t.message === i18n.global.t('miniapp.briefRequired'))).toBe(true)
  })

  it('生成成功：列出文件清单并展示工程根', async () => {
    h.call.mockResolvedValueOnce({
      root: 'D:/ws/generated/miniapp/wechat-todo',
      platform: 'wechat',
      files: ['app.json', 'app.js', 'project.config.json', 'pages/index/index.js'],
      overwritten: [],
      skipped_existing: [],
      checked: true,
    })
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="miniapp-brief"]')!
    input.value = '一个待办清单'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()
    await flush()

    expect(h.call).toHaveBeenCalledWith('miniapp.scaffold', {
      platform: 'wechat',
      brief: '一个待办清单',
    })
    const files = el.querySelector('[data-testid="miniapp-files"]')!
    expect(files.textContent).toContain('app.json')
    expect(files.textContent).toContain('project.config.json')
    expect(files.textContent).toContain('pages/index/index.js')
    expect(el.textContent).toContain('D:/ws/generated/miniapp/wechat-todo')
  })

  it('生成失败：显示 miniapp.failed 文案，不崩页面', async () => {
    h.call.mockRejectedValueOnce(new Error('RPC error'))
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="miniapp-brief"]')!
    input.value = '坏需求'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()
    await flush()

    // 失败文案必须带可读原因，并同时冒泡成 danger toast（页面内不静默）。
    expect(el.querySelector('[role="status"]')?.textContent).toContain('RPC error')
    const toast = toasts.value.find(t => t.message.includes('RPC error'))
    expect(toast).toBeTruthy()
    expect(toast?.tone).toBe('danger')
    expect(el.querySelector('[data-testid="miniapp-files"]')).toBeNull()
  })

  it('diagnose → fix 全流程：修复后重新诊断并显示已修复数', async () => {
    // 先成功生成
    h.call.mockResolvedValueOnce({
      root: 'D:/ws/generated/miniapp/wechat-flow',
      platform: 'wechat',
      files: ['app.json'],
      overwritten: [],
      skipped_existing: [],
    })
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="miniapp-brief"]')!
    input.value = '流程用例'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()

    // 诊断：报一条 issue
    h.call.mockResolvedValueOnce({
      issues: [{ file: 'project.config.json', line: 1, rule: 'missing-appid', message: '缺 appid 占位' }],
    })
    clickButton(el, i18n.global.t('miniapp.diagnose'))
    await flush()
    await flush()
    expect(h.call).toHaveBeenLastCalledWith('miniapp.diagnose', {
      root: 'D:/ws/generated/miniapp/wechat-flow',
    })
    expect(el.textContent).toContain('missing-appid')

    // 修复：fixed=1，随后重新诊断清零
    h.call.mockResolvedValueOnce({ fixed: 1, remaining: 0 })
    h.call.mockResolvedValueOnce({ issues: [] })
    clickButton(el, i18n.global.t('miniapp.fix'))
    await flush()
    await flush()
    expect(h.call).toHaveBeenCalledWith('miniapp.fix', {
      root: 'D:/ws/generated/miniapp/wechat-flow',
    })
    expect(el.querySelector('[role="status"]')?.textContent).toContain(
      i18n.global.t('miniapp.fixed'),
    )
    expect(el.textContent).not.toContain('missing-appid')
  })

  it('生成返回 ok:false：显示后端 error，不创建空结果卡', async () => {
    h.call.mockResolvedValueOnce({ ok: false, code: 'INVALID_REQUEST', error: 'brief cannot be empty' })
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="miniapp-brief"]')!
    input.value = '触发业务失败'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()
    await flush()

    expect(el.querySelector('[role="status"]')?.textContent).toContain('brief cannot be empty')
    expect(el.querySelector('[data-testid="miniapp-files"]')).toBeNull()
    expect(toasts.value.some(t => t.tone === 'danger' && t.message.includes('brief cannot be empty'))).toBe(true)
  })

  it('修复返回 ok:false：不显示固定修复数，也不覆盖既有问题清单', async () => {
    h.call.mockResolvedValueOnce({
      root: 'D:/ws/generated/miniapp/wechat-failed-fix',
      platform: 'wechat',
      files: ['app.json'],
      overwritten: [],
      skipped_existing: [],
    })
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="miniapp-brief"]')!
    input.value = '修复失败'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()

    h.call.mockResolvedValueOnce({
      issues: [{ file: 'project.config.json', line: 1, rule: 'missing-appid', message: '缺 appid 占位' }],
    })
    clickButton(el, i18n.global.t('miniapp.diagnose'))
    await flush()
    await flush()
    expect(el.textContent).toContain('missing-appid')

    h.call.mockResolvedValueOnce({ ok: false, code: 'NOT_FOUND', error: 'project root missing' })
    clickButton(el, i18n.global.t('miniapp.fix'))
    await flush()
    await flush()

    expect(el.querySelector('[role="status"]')?.textContent).toContain('project root missing')
    expect(el.querySelector('[role="status"]')?.textContent).not.toContain(i18n.global.t('miniapp.fixed'))
    expect(el.textContent).toContain('missing-appid')
    expect(h.call.mock.calls.filter(([method]) => method === 'miniapp.diagnose')).toHaveLength(1)
  })

  it('修复后复诊 ok:false：显示后端 error，不伪报修复成功或清空既有问题', async () => {
    h.call.mockResolvedValueOnce({
      root: 'D:/ws/generated/miniapp/wechat-rediagnose-failed',
      platform: 'wechat',
      files: ['app.json'],
      overwritten: [],
      skipped_existing: [],
    })
    const el = await mountView()
    const input = el.querySelector<HTMLInputElement>('[data-testid="miniapp-brief"]')!
    input.value = '复诊失败'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    clickButton(el, i18n.global.t('miniapp.generate'))
    await flush()

    h.call.mockResolvedValueOnce({
      issues: [{ file: 'project.config.json', line: 1, rule: 'missing-appid', message: '缺 appid 占位' }],
    })
    clickButton(el, i18n.global.t('miniapp.diagnose'))
    await flush()
    await flush()

    h.call.mockResolvedValueOnce({ fixed: 1, remaining: 0 })
    h.call.mockResolvedValueOnce({ ok: false, code: 'IO_ERROR', error: 'diagnose unavailable' })
    clickButton(el, i18n.global.t('miniapp.fix'))
    await flush()
    await flush()

    expect(el.querySelector('[role="status"]')?.textContent).toContain('diagnose unavailable')
    expect(el.querySelector('[role="status"]')?.textContent).not.toContain(i18n.global.t('miniapp.fixed'))
    expect(el.textContent).toContain('missing-appid')
    expect(toasts.value.some(t => t.tone === 'danger' && t.message.includes('diagnose unavailable'))).toBe(true)
  })

  it('/miniapp 路由注册进 sharedRoutes（Work 分组，miniapp.* 元信息）', () => {
    const route = sharedRoutes.find((r) => r.path === '/miniapp')
    expect(route).toBeDefined()
    expect(route?.meta).toMatchObject({
      group: 'Work',
      navOrder: 40,
      navLabelKey: 'miniapp.navLabel',
      titleKey: 'miniapp.title',
      platforms: ['web', 'desktop'],
    })
  })
})
