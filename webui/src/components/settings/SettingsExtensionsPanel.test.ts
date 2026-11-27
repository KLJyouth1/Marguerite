// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 8; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function mountPanel() {
  vi.resetModules()
  document.body.innerHTML = ''
  vi.doMock('@/stores/rpc', () => ({
    // 组件挂载时订阅集群轨迹事件（agent.cluster_frame）；桩必须与真实 store 同形，
    // 否则 onMounted 会在测试里抛 "rpc.on is not a function"，掩盖被断言的行为。
    useRpcStore: () => ({ call: vi.fn(), on: vi.fn(() => () => {}) }),
  }))
  vi.stubGlobal('navigator', {
    ...navigator,
    clipboard: { writeText: vi.fn(async () => { throw new Error('clipboard permission denied') }) },
  })

  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./SettingsExtensionsPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component, { sectionId: 'collabSsh' })
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el }
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('SettingsExtensionsPanel clipboard failures', () => {
  it('shows an error instead of leaving a copy click without feedback', async () => {
    const { el } = await mountPanel()
    el.querySelector<HTMLButtonElement>('.ext-cmdrow button')!.click()
    await settle()

    const error = el.querySelector('[data-testid="collab-ssh-copy-error"]')
    expect(error?.getAttribute('role')).toBe('alert')
    expect(error?.textContent).toContain('clipboard permission denied')
    expect(el.querySelector('.ext-cmdrow button')?.textContent).not.toContain('Copied')
  })
})
