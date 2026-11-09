// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import { useConfirm } from '@/composables/useConfirm'

const h = vi.hoisted(() => ({ call: null as unknown as ReturnType<typeof vi.fn> }))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => reactive({
      call,
      isConnected: true,
      waitForConnection: vi.fn(async () => undefined),
    }),
  }
})

import GraphView from './GraphView.vue'

let app: App<Element> | null = null
async function flush() {
  for (let index = 0; index < 3; index += 1) {
    await new Promise(resolve => setTimeout(resolve, 0))
    await nextTick()
  }
}

async function mountView(): Promise<HTMLElement> {
  h.call.mockImplementation(async (method: string) => {
    if (method === 'kb.graph.view') {
      return {
        nodes: [{ id: 'Alpha', degree: 2 }, { id: 'Beta', degree: 1 }],
        edges: [{ from: 'Alpha', to: 'Beta', kind: 'uses', weight: 1 }],
        entity_count: 2,
        edge_count: 1,
      }
    }
    if (method === 'kb.graph.related') return { related: ['Beta'] }
    if (method === 'graph.project.list') return { items: [{ key: 'p1', project: 'D:/demo', nodes: 1, edges: 0 }], total: 1 }
    if (method === 'graph.project.view') return { ok: true, project: 'D:/demo', nodes: [{ id: 'Alpha', kind: 'file' }], edges: [] }
    if (method === 'graph.project.delete') return { ok: true }
    throw new Error(`unexpected rpc: ${method}`)
  })
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(GraphView)
  app.use(i18n)
  app.mount(el)
  await flush()
  return el
}

afterEach(() => {
  const { confirmState, resolveConfirm } = useConfirm()
  if (confirmState.value) resolveConfirm(false)
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('GraphView interaction safety', () => {
  it('asks for a project-specific confirmation before deleting a project graph', async () => {
    const el = await mountView()
    const savedRow = el.querySelector('.graph-project__saved-row')!
    const loadButton = [...savedRow.querySelectorAll('button')].find(button => button.textContent?.trim() === i18n.global.t('graph.project.load'))!
    loadButton.click()
    await flush()

    const deleteButton = [...el.querySelectorAll<HTMLButtonElement>('.graph-project__row button')].find(button => button.textContent?.trim() === i18n.global.t('graph.project.delete'))!
    deleteButton.click()
    await flush()

    const { confirmState, resolveConfirm } = useConfirm()
    expect(confirmState.value?.body).toContain('D:/demo')
    resolveConfirm(false)
    await flush()
    expect(h.call).not.toHaveBeenCalledWith('graph.project.delete', { project: 'D:/demo' })
    expect(el.querySelector('.graph-project__graph')).toBeTruthy()
  })

  it('selects graph nodes and related entities with the keyboard', async () => {
    const el = await mountView()
    const node = el.querySelector('.graph-node')!
    expect(node.getAttribute('role')).toBe('button')
    expect(node.getAttribute('tabindex')).toBe('0')
    node.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    await flush()
    expect(el.querySelector('.graph-detail__name')?.textContent).toBe('Alpha')

    const related = el.querySelector('.graph-detail__tag')!
    related.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    await flush()
    expect(el.querySelector('.graph-detail__name')?.textContent).toBe('Beta')
  })
})
