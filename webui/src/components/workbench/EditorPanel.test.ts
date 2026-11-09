// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const rpc = vi.hoisted(() => ({
  calls: [] as Array<{ method: string; params?: Record<string, unknown> }>,
  readResults: [] as Array<Record<string, unknown>>,
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    isConnected: true,
    waitForConnection: async () => true,
    call: async (method: string, params?: Record<string, unknown>) => {
      rpc.calls.push({ method, params })
      if (method === 'workspace.file.read') {
        return rpc.readResults.shift() ?? { ok: true, content: 'original', bytes: 8 }
      }
      if (method === 'workspace.file_changes.list') return { items: [] }
      if (method === 'workspace.file.write') return { ok: true, bytes: 7 }
      return {}
    },
  }),
}))

vi.mock('./CodeMirrorEditor.vue', async () => {
  const { defineComponent } = await import('vue')
  return {
    default: defineComponent({
      emits: ['update:modelValue', 'save'],
      template: '<button data-testid="mock-editor" @click="$emit(\'update:modelValue\', \'changed\')">edit</button>',
    }),
  }
})

import EditorPanel from './EditorPanel.vue'

const apps: App<Element>[] = []

async function settle() {
  for (let index = 0; index < 6; index += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

function mountPanel() {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(EditorPanel, {
    path: 'src/example.ts',
    scopeId: 'session-a',
    projectPath: 'D:/workspace',
    active: false,
  })
  app.use(i18n)
  apps.push(app)
  app.mount(host)
  return host
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  rpc.calls.length = 0
  rpc.readResults.length = 0
})

describe('EditorPanel save guard', () => {
  it('保存前回读返回业务失败时中止写入并展示真实错误', async () => {
    rpc.readResults.push(
      { ok: true, content: 'original', bytes: 8 },
      { ok: false, error: 'disk read failed' },
    )
    const host = mountPanel()
    await settle()
    host.querySelector<HTMLButtonElement>('[data-testid="mock-editor"]')!.click()
    await nextTick()
    host.querySelector<HTMLButtonElement>('.pet-editor__btn')!.click()
    await nextTick()
    host.querySelector<HTMLButtonElement>('.pet-editor__btn--primary')!.click()
    await settle()

    expect(host.textContent).toContain('disk read failed')
    expect(rpc.calls.some(call => call.method === 'workspace.file.write')).toBe(false)
  })
})
