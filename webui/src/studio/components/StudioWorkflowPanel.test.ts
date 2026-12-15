// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref } from 'vue'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import { useDialogA11y } from '@/composables/useDialogA11y'
import en from '@/locales/en.json'
import StudioWorkflowPanel from './StudioWorkflowPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'

const hosts: HTMLElement[] = []

function mountPanel(status: 'failed' | 'interrupted' = 'failed') {
  const pinia = createPinia()
  const store = useStudioStore(pinia)
  const project = normalizeProject(createProject('workflow'))
  store.project = project
  store.selectedShotId = project.shots[0].id
  project.shots[0].currentJobId = 'job_retry'
  project.jobs = [{
    id: 'job_retry',
    shotId: project.shots[0].id,
    promptVersionId: 'prompt_1',
    prompt: 'retry',
    status,
    progress: 0,
    attempts: 1,
    errorCode: status === 'interrupted' ? 'JOB_INTERRUPTED' : 'GENERATION_FAILED',
    errorMessage: status === 'interrupted' ? 'Process restarted' : 'Generation failed',
    createdAt: '2026-11-24T00:00:00Z',
    updatedAt: '2026-11-24T00:00:00Z',
    log: [],
  }]
  const inspect = vi.fn()
  const host = document.createElement('div')
  document.body.appendChild(host)
  hosts.push(host)
  const app = createApp({
    setup: () => () => h(StudioWorkflowPanel, { onInspect: inspect }),
  })
  app.use(pinia)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(host)
  return { app, host, inspect, store, shotId: project.shots[0].id }
}

afterEach(() => {
  for (const host of hosts.splice(0)) host.remove()
})

describe('StudioWorkflowPanel', () => {
  it.each(['failed', 'interrupted'] as const)('offers a real retry for %s jobs', async status => {
    const { app, host, store } = mountPanel(status)
    const retry = vi.spyOn(store, 'retry').mockResolvedValue(true)
    const button = host.querySelector<HTMLButtonElement>('[data-testid="studio-retry"]')!
    expect(button).not.toBeNull()
    button.click()
    expect(retry).toHaveBeenCalledWith('job_retry')
    app.unmount()
  })

  it('emits the real node target and closes when inspecting without connect mode', async () => {
    const { app, host, inspect, shotId } = mountPanel()
    host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!.click()
    await nextTick()
    await nextTick()
    document.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-node-prompt"]')!.click()
    await nextTick()

    expect(inspect).toHaveBeenCalledWith({ shotId, kind: 'prompt' })
    expect(document.querySelector('.flow-modal')).toBeNull()
    app.unmount()
  })

  it('provides separated keyboard-focusable edge removals and restores focus after deletion', async () => {
    const { app, host, store } = mountPanel()
    try {
      store.planWorkflow('all')
      const promptNode = store.project!.workflow!.nodes.find(node => node.kind === 'prompt')!
      const assetNode = store.project!.workflow!.nodes.find(node => node.kind === 'asset')!
      expect(store.connectWorkflow(promptNode.id, assetNode.id)).toBe(true)
      const disconnect = vi.spyOn(store, 'disconnectWorkflow')
      host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!.click()
      await nextTick()
      await nextTick()
      const panel = document.querySelector<HTMLElement>('.flow-modal__panel')!
      const buttons = Array.from(panel.querySelectorAll<HTMLButtonElement>('[data-testid^="studio-workflow-edge-"]'))
      expect(buttons).toHaveLength(9)
      const promptEdges = buttons.filter(button => button.getAttribute('aria-label')?.includes('Prompt →'))
      expect(promptEdges).toHaveLength(2)
      expect(promptEdges[0].style.top).not.toBe(promptEdges[1].style.top)
      const removedIndex = buttons.indexOf(promptEdges[0])
      promptEdges[0].focus()
      expect(document.activeElement).toBe(promptEdges[0])

      promptEdges[0].click()
      await nextTick()
      expect(disconnect).toHaveBeenCalledTimes(1)
      expect(panel.querySelectorAll('[data-testid^="studio-workflow-edge-"]')).toHaveLength(8)
      expect(document.activeElement).toBe(panel.querySelector(`[data-testid="studio-workflow-edge-${removedIndex}"]`))
    } finally {
      app.unmount()
    }
  })

  it('separates edge controls whose midpoints collide across different sources', async () => {
    const { app, host, store } = mountPanel()
    try {
      store.planWorkflow('all')
      const node = (kind: string) => store.project!.workflow!.nodes.find(candidate => candidate.kind === kind)!
      expect(store.connectWorkflow(node('script').id, node('sound').id)).toBe(true)
      expect(store.connectWorkflow(node('shot').id, node('continuity').id)).toBe(true)
      host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!.click()
      await nextTick()
      await nextTick()
      const panel = document.querySelector<HTMLElement>('.flow-modal__panel')!
      const buttons = Array.from(panel.querySelectorAll<HTMLButtonElement>('[data-testid^="studio-workflow-edge-"]'))
      const scriptEdge = buttons.find(button => button.getAttribute('aria-label')?.includes('Script → Sound'))!
      const shotEdge = buttons.find(button => button.getAttribute('aria-label')?.includes('Shot → Continuity'))!
      expect(scriptEdge.style.left).toBe(shotEdge.style.left)
      expect(Math.abs(parseFloat(scriptEdge.style.top) - parseFloat(shotEdge.style.top))).toBeGreaterThanOrEqual(20)
      scriptEdge.focus()
      expect(document.activeElement).toBe(scriptEdge)
      shotEdge.focus()
      expect(document.activeElement).toBe(shotEdge)
    } finally {
      app.unmount()
    }
  })

  it('traps focus and restores the opener when Escape closes the editor', async () => {
    const { app, host } = mountPanel()
    const opener = host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!
    opener.focus()
    opener.click()
    await nextTick()
    await nextTick()
    const close = document.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-close"]')!
    expect(document.activeElement).toBe(close)

    close.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true }))
    const focusables = Array.from(document.querySelectorAll<HTMLElement>('.flow-modal button'))
    expect(document.activeElement).toBe(focusables[focusables.length - 1])

    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(document.querySelector('.flow-modal')).toBeNull()
    expect(document.activeElement).toBe(opener)
    app.unmount()
  })

  it('lets only the topmost dialog consume Escape', async () => {
    const { app, host } = mountPanel()
    host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!.click()
    await nextTick()
    await nextTick()
    const nestedOpen = ref(false)
    const nestedRoot = ref<HTMLElement | null>(null)
    const nestedHost = document.createElement('div')
    document.body.appendChild(nestedHost)
    hosts.push(nestedHost)
    const nestedApp = createApp({
      setup() {
        useDialogA11y(nestedRoot, nestedOpen, () => { nestedOpen.value = false })
        return () => [
          h('button', { type: 'button', onClick: () => { nestedOpen.value = true } }, 'nested trigger'),
          nestedOpen.value ? h('div', { ref: nestedRoot, role: 'dialog' }, [
            h('button', { type: 'button' }, 'nested action'),
          ]) : null,
        ]
      },
    })
    nestedApp.mount(nestedHost)
    nestedHost.querySelector('button')!.click()
    await nextTick()
    await nextTick()

    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(document.querySelector('.flow-modal')).not.toBeNull()
    expect(nestedHost.querySelector('[role="dialog"]')).toBeNull()

    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(document.querySelector('.flow-modal')).toBeNull()
    nestedApp.unmount()
    app.unmount()
  })

  it('S-1: teleports the graph editor into the active skin host, not out to body', async () => {
    const { app, host } = mountPanel()
    // 模拟 App.vue 的挂载点：<main data-skin="studio-amber"> 包住面板。
    host.setAttribute('data-skin', 'studio-amber')
    host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!.click()
    await nextTick()
    await nextTick()
    const modal = document.querySelector('.flow-modal')!
    expect(modal).not.toBeNull()
    expect(modal.closest('[data-skin]')).toBe(host)
    expect(host.contains(modal)).toBe(true)
    app.unmount()
  })

  it('S-1: falls back to body when there is no skin ancestor (standalone mount)', async () => {
    const { app, host } = mountPanel()
    host.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-open"]')!.click()
    await nextTick()
    await nextTick()
    const modal = document.querySelector('.flow-modal')!
    expect(modal).not.toBeNull()
    expect(host.contains(modal)).toBe(false)
    expect(modal.parentElement).toBe(document.body)
    app.unmount()
  })
})

