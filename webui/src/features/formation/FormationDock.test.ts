// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import FormationDock from './FormationDock.vue'

vi.mock('./FormationView.vue', () => ({
  default: { template: '<div data-testid="formation-view-stub">真实编队视图挂载点</div>' },
}))

let app: App<Element> | null = null

async function flush() {
  await nextTick()
  await new Promise((resolve) => setTimeout(resolve, 0))
  await nextTick()
}

beforeEach(async () => {
  const host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(FormationDock)
  app.mount(host)
  await flush()
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

describe('FormationDock', () => {
  it('从会话顶栏打开真实编队浮层，Escape 关闭并恢复焦点', async () => {
    const trigger = document.querySelector<HTMLButtonElement>('[data-testid="formation-open"]')
    expect(trigger).not.toBeNull()
    expect(document.querySelector('[data-testid="formation-dialog"]')).toBeNull()

    trigger?.focus()
    trigger?.click()
    await flush()

    const dialog = document.querySelector<HTMLElement>('[data-testid="formation-dialog"]')
    expect(dialog?.getAttribute('role')).toBe('dialog')
    expect(dialog?.getAttribute('aria-modal')).toBe('true')
    expect(document.querySelector('[data-testid="formation-view-stub"]')).not.toBeNull()
    expect(document.activeElement).toBe(document.querySelector('[data-testid="formation-close"]'))

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await vi.waitFor(() => {
      expect(document.querySelector('[data-testid="formation-dialog"]')).toBeNull()
    })
    expect(document.activeElement).toBe(trigger)
  })

  it('编队只嵌入 Chat 壳层，不注册独立路由页', () => {
    const routes = readFileSync(resolve(process.cwd(), 'src/router/sharedRoutes.ts'), 'utf8')
    const shell = readFileSync(resolve(process.cwd(), 'src/App.vue'), 'utf8')

    expect(routes).not.toMatch(/path:\s*['"]\/formation['"]/)
    expect(shell).toContain('<FormationDock')
    expect(shell).toMatch(/<FormationDock\s+v-if="isChatRoute"/)
  })
})
