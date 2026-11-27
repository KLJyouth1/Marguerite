// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import en from '@/locales/en.json'

const eventHandlers = new Map<string, (payload: unknown, meta?: unknown) => void>()
const rpcMock = vi.hoisted(() => ({
  call: vi.fn(),
  on: vi.fn(),
}))

function emitSessionEvent(event: string, payload: unknown, meta?: unknown) {
  eventHandlers.get(event)?.(payload, meta)
}

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpcMock }))

import StudioCopilotPanel from './StudioCopilotPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'

let app: ReturnType<typeof createApp> | null = null
let host: HTMLElement

async function flush() {
  await Promise.resolve()
  await Promise.resolve()
  await nextTick()
}

async function openSkills() {
  host.querySelector<HTMLButtonElement>('[data-testid="studio-skills-toggle"]')!.click()
  await flush()
}

async function sendDraft(text: string) {
  const input = host.querySelector<HTMLTextAreaElement>('.copilot__input')!
  input.value = text
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await nextTick()
  host.querySelector<HTMLButtonElement>('.copilot__send')!.click()
}

function mountCopilot() {
  const pinia = createPinia()
  const store = useStudioStore(pinia)
  store.project = normalizeProject(createProject('copilot'))
  host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(StudioCopilotPanel)
  app.use(pinia)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(host)
  return store
}

beforeEach(() => {
  eventHandlers.clear()
  rpcMock.call.mockReset()
  rpcMock.on.mockReset()
  rpcMock.on.mockImplementation((event: string, handler: (payload: unknown, meta?: unknown) => void) => {
    eventHandlers.set(event, handler)
    return () => { eventHandlers.delete(event) }
  })
  rpcMock.call.mockImplementation(async (method: string) => {
    if (method === 'skills.list') return { skills: [] }
    if (method === 'chat.history') return { messages: [] }
    return {}
  })
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
  vi.restoreAllMocks()
})

describe('StudioCopilotPanel skills and history', () => {
  it('keeps the skill search and empty state visible after a successful empty result', async () => {
    mountCopilot()
    await openSkills()

    expect(host.querySelector('[data-testid="studio-skill-search"]')).not.toBeNull()
    expect(host.querySelector('.copilot__skills')?.textContent).toContain('No matching skills')
    expect(host.querySelector('[data-testid="studio-skills-error"]')).toBeNull()
  })

  it('discovers real skills, filters them, and inserts an instruction into the draft', async () => {
    rpcMock.call.mockImplementation(async (method: string) => method === 'skills.list' ? {
      skills: [
        { name: 'storyboard', description: 'Plan cinematic shots', triggers: ['video'], status: 'ready' },
        { name: 'spreadsheet', description: 'Tabular data', status: 'ready' },
      ],
    } : { messages: [] })
    mountCopilot()
    await openSkills()

    expect(rpcMock.call).toHaveBeenCalledWith('skills.list')
    const search = host.querySelector<HTMLInputElement>('[data-testid="studio-skill-search"]')!
    expect(search).toBeTruthy()
    search.value = 'cinematic'
    search.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()
    expect(host.querySelectorAll('button[data-testid^="studio-skill-"]')).toHaveLength(1)

    const input = host.querySelector<HTMLTextAreaElement>('.copilot__input')!
    input.value = 'Keep this draft'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    host.querySelector<HTMLButtonElement>('[data-testid="studio-skill-storyboard"]')!.click()
    await nextTick()
    expect(input.value).toContain('Keep this draft')
    expect(input.value).toContain('Use skill storyboard')
    expect(input.value).toContain('Plan cinematic shots')
  })

  it('shows skills and history load failures as visible alerts', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    rpcMock.call.mockImplementation(async (method: string) => {
      if (method === 'skills.list') throw new Error('skills offline')
      throw new Error('history offline')
    })
    mountCopilot()
    await flush()
    await openSkills()

    const alerts = Array.from(host.querySelectorAll('[role="alert"]')).map(item => item.textContent)
    expect(alerts.some(text => text?.includes('skills offline'))).toBe(true)
    expect(alerts.some(text => text?.includes('history offline'))).toBe(true)
    expect(error).toHaveBeenCalled()
  })

  it('shows a degraded skills catalog as a visible retryable failure', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    rpcMock.call.mockImplementation(async (method: string) => method === 'skills.list' ? {
      ok: false,
      degraded: true,
      error: 'skill directory unavailable',
      skills: [],
    } : { messages: [] })
    mountCopilot()
    await openSkills()

    expect(host.querySelector('[data-testid="studio-skills-error"]')?.textContent).toContain('skill directory unavailable')
    expect(host.querySelector('[data-testid="studio-skills-retry"]')).not.toBeNull()
    expect(host.querySelector('[data-testid="studio-skill-insert-hint"]')).toBeNull()
    expect(error).toHaveBeenCalled()
  })

  it('retries failed skills and history requests without hiding the errors first', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    let skillsCalls = 0
    let historyCalls = 0
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'skills.list') {
        skillsCalls += 1
        return skillsCalls === 1
          ? Promise.reject(new Error('skills offline'))
          : Promise.resolve({ skills: [{ name: 'retry-skill', description: 'Recovered', status: 'ready' }] })
      }
      historyCalls += 1
      return historyCalls === 1
        ? Promise.reject(new Error('history offline'))
        : Promise.resolve({ messages: [{ role: 'assistant', text: 'kept history' }] })
    })
    mountCopilot()
    await flush()
    await openSkills()

    host.querySelector<HTMLButtonElement>('[data-testid="studio-skills-retry"]')!.click()
    await vi.waitFor(() => {
      expect(host.querySelector('[data-testid="studio-skill-retry-skill"]')).not.toBeNull()
    })
    expect(host.querySelector('[data-testid="studio-skills-error"]')).toBeNull()
    expect(host.querySelector('[data-testid="studio-history-error"]')?.textContent).toContain('history offline')

    host.querySelector<HTMLButtonElement>('[data-testid="studio-history-retry"]')!.click()
    await vi.waitFor(() => {
      expect(host.querySelector('[data-testid="studio-history-error"]')).toBeNull()
      expect(host.querySelector('.copilot__thread')?.textContent).toContain('kept history')
    })
    expect(error).toHaveBeenCalled()
  })

  it('ignores a history response from a previously selected project', async () => {
    let resolveHistory!: (value: { messages: Array<Record<string, unknown>> }) => void
    let historyCalls = 0
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'skills.list') return Promise.resolve({ skills: [] })
      historyCalls += 1
      if (historyCalls === 1) return new Promise(resolve => { resolveHistory = resolve })
      return Promise.resolve({ messages: [] })
    })
    const store = mountCopilot()
    await flush()
    const firstId = store.project!.id
    store.project = normalizeProject(createProject('other'))
    await flush()

    resolveHistory({ messages: [{ role: 'assistant', text: 'stale project response' }] })
    await flush()
    expect(store.project!.id).not.toBe(firstId)
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('stale project response')
  })

  it('ignores stale history even after returning to the original project', async () => {
    const pending: Array<(value: { messages: Array<Record<string, unknown>> }) => void> = []
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'skills.list') return Promise.resolve({ skills: [] })
      return new Promise(resolve => { pending.push(resolve) })
    })
    const store = mountCopilot()
    await flush()
    const first = store.project!
    store.project = normalizeProject(createProject('other'))
    await flush()
    store.project = first
    await flush()
    expect(pending).toHaveLength(3)

    pending[1]({ messages: [{ role: 'assistant', text: 'middle project response' }] })
    pending[2]({ messages: [{ role: 'assistant', text: 'current project response' }] })
    pending[0]({ messages: [{ role: 'assistant', text: 'old visit response' }] })
    await flush()

    expect(host.querySelector('.copilot__thread')?.textContent).toContain('current project response')
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('old visit response')
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('middle project response')
  })

  it('does not restore a failed message into another project', async () => {
    let rejectSend!: (error: Error) => void
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'skills.list') return Promise.resolve({ skills: [] })
      if (method === 'chat.history') return Promise.resolve({ messages: [] })
      return new Promise((_, reject) => { rejectSend = reject })
    })
    const store = mountCopilot()
    await flush()
    const input = host.querySelector<HTMLTextAreaElement>('.copilot__input')!
    input.value = 'message for the first project'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()
    expect(host.querySelector<HTMLButtonElement>('.copilot__send')!.disabled).toBe(false)
    host.querySelector<HTMLButtonElement>('.copilot__send')!.click()
    await vi.waitFor(() => expect(rejectSend).toBeTypeOf('function'))

    store.project = normalizeProject(createProject('other'))
    await flush()
    rejectSend(new Error('send offline'))
    await flush()

    expect(input.value).toBe('')
    expect(host.querySelector('.copilot__error')).toBeNull()
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('message for the first project')
  })

  it('shows only enabled named skills and explains that insertion does not execute', async () => {
    rpcMock.call.mockImplementation(async (method: string) => method === 'skills.list' ? {
      skills: [
        { name: 'usable', description: 'Ready', status: 'ready' },
        { name: 'needs-deps', description: 'Not ready', status: 'needs_setup' },
        { name: 'disabled', description: 'Disabled', status: 'ready', enabled: false },
        { name: '', description: 'Nameless', status: 'ready' },
      ],
    } : { messages: [] })
    mountCopilot()
    await openSkills()

    expect(host.querySelectorAll('button[data-testid^="studio-skill-"]')).toHaveLength(1)
    expect(host.querySelector('[data-testid="studio-skill-usable"]')).not.toBeNull()
    expect(host.querySelector('.copilot__skills')?.textContent).toContain('Inserting a skill instruction does not run it')
  })

  it('loads the global skill catalog only on first expansion and keeps it across projects', async () => {
    let resolveSkills!: (value: { skills: Array<Record<string, unknown>> }) => void
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'chat.history') return Promise.resolve({ messages: [] })
      if (method === 'skills.list') return new Promise(resolve => { resolveSkills = resolve })
      return Promise.resolve({})
    })
    const store = mountCopilot()
    await flush()
    const skillCalls = () => rpcMock.call.mock.calls.filter(([method]) => method === 'skills.list')
    expect(skillCalls()).toHaveLength(0)

    await openSkills()
    expect(skillCalls()).toHaveLength(1)
    expect(host.querySelector('.copilot__skills')?.textContent).toContain('Loading skills')
    store.project = normalizeProject(createProject('other'))
    await flush()
    resolveSkills({ skills: [{ name: 'global-skill', description: 'Available everywhere', status: 'ready' }] })
    await flush()

    expect(host.querySelector('[data-testid="studio-skill-global-skill"]')).not.toBeNull()
    await openSkills()
    await openSkills()
    expect(skillCalls()).toHaveLength(1)
  })

  it('isolates current stream frames from an older turn in the same project', async () => {
    const sends: Array<{
      resolve: (value: { task_id: string }) => void
      reject: (error: Error) => void
    }> = []
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'skills.list') return Promise.resolve({ skills: [] })
      if (method === 'chat.history') return Promise.resolve({ messages: [] })
      return new Promise((resolve, reject) => {
        sends.push({
          resolve: resolve as (value: { task_id: string }) => void,
          reject,
        })
      })
    })
    const store = mountCopilot()
    await flush()
    const firstProject = store.project!
    const key = `studio.${firstProject.id}`
    await sendDraft('first request')
    await vi.waitFor(() => expect(sends).toHaveLength(1))

    store.project = normalizeProject(createProject('other'))
    await flush()
    store.project = firstProject
    await flush()
    await sendDraft('second request')
    await vi.waitFor(() => expect(sends).toHaveLength(2))

    emitSessionEvent('session.event.text_delta', { text: 'stale reply', turn_id: 'turn-old' }, { session: key })
    await flush()
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('stale reply')

    sends[1].resolve({ task_id: 'turn-new' })
    await flush()
    emitSessionEvent('session.event.text_delta', { text: 'current reply', taskId: 'turn-new' }, { sessionKey: key })
    await flush()
    emitSessionEvent('session.event.done', { task_id: 'turn-old' }, { session: key })
    await flush()
    expect(host.querySelector('.copilot__typing')).not.toBeNull()

    emitSessionEvent('session.event.done', { turnId: 'turn-new' }, { session: key })
    sends[0].resolve({ task_id: 'turn-old' })
    await flush()
    expect(host.querySelector('.copilot__thread')?.textContent).toContain('current reply')
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('stale reply')
    expect(host.querySelector('.copilot__typing')).toBeNull()
  })

  it('reconciles streamed text with the authoritative done snapshot', async () => {
    rpcMock.call.mockImplementation(async (method: string) => {
      if (method === 'chat.history') return { messages: [] }
      if (method === 'chat.send') return { task_id: 'turn-snapshot' }
      return { skills: [] }
    })
    const store = mountCopilot()
    await flush()
    await sendDraft('show the final answer')
    await flush()
    const key = `studio.${store.project!.id}`
    emitSessionEvent('session.event.text_delta', { task_id: 'turn-snapshot', text: 'partial' }, { session: key })
    await flush()
    emitSessionEvent('session.event.done', {
      task_id: 'turn-snapshot',
      text_snapshot: 'authoritative final answer',
    }, { session: key })
    await flush()

    expect(host.querySelector('.copilot__thread')?.textContent).toContain('authoritative final answer')
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('partial')
    expect(host.querySelector('.copilot__typing')).toBeNull()
  })

  it('keeps the assistant message when the authoritative done snapshot is empty', async () => {
    rpcMock.call.mockImplementation(async (method: string) => {
      if (method === 'chat.history') return { messages: [] }
      if (method === 'chat.send') return { task_id: 'turn-empty' }
      return { skills: [] }
    })
    const store = mountCopilot()
    await flush()
    await sendDraft('finish without text')
    await flush()
    const key = `studio.${store.project!.id}`
    emitSessionEvent('session.event.text_delta', { task_id: 'turn-empty', text: 'partial' }, { session: key })
    await flush()
    emitSessionEvent('session.event.done', {
      task_id: 'turn-empty',
      text_snapshot: '',
    }, { session: key })
    await flush()

    const assistant = host.querySelector('.copilot__message.is-assistant')
    expect(assistant).not.toBeNull()
    expect(assistant?.querySelector('.copilot__text')?.textContent).toBe('')
    expect(host.querySelector('.copilot__typing')).toBeNull()
  })

  it('accepts a matching task identity without inventing a conflicting turn identity', async () => {
    rpcMock.call.mockImplementation(async (method: string) => {
      if (method === 'chat.history') return { messages: [] }
      if (method === 'chat.send') return { task_id: 'task-current' }
      return { skills: [] }
    })
    const store = mountCopilot()
    await flush()
    await sendDraft('run this turn')
    await flush()
    const key = `studio.${store.project!.id}`
    emitSessionEvent('session.event.done', {
      task_id: 'task-current',
      turn_id: 'turn-current',
      text_snapshot: 'matched by task',
    }, { session: key })
    await flush()

    expect(host.querySelector('.copilot__thread')?.textContent).toContain('matched by task')
    expect(host.querySelector('.copilot__typing')).toBeNull()
  })

  it('keeps a confirmed terminal receipt when the send response is lost', async () => {
    let rejectSend!: (error: Error) => void
    let requestId = ''
    rpcMock.call.mockImplementation((method: string, params?: Record<string, unknown>) => {
      if (method === 'chat.history') return Promise.resolve({ messages: [] })
      if (method === 'chat.send') {
        requestId = String(params?.clientRequestId ?? '')
        return new Promise((_, reject) => { rejectSend = reject })
      }
      return Promise.resolve({ skills: [] })
    })
    const store = mountCopilot()
    await flush()
    await sendDraft('do not resend this completed request')
    await vi.waitFor(() => expect(requestId).not.toBe(''))
    const key = `studio.${store.project!.id}`
    emitSessionEvent('session.event.done', {
      client_request_id: requestId,
      text_snapshot: 'completed despite lost response',
    }, { session: key })
    await flush()
    rejectSend(new Error('response connection lost'))
    await flush()

    expect(host.querySelector('.copilot__thread')?.textContent).toContain('completed despite lost response')
    expect(host.querySelector<HTMLTextAreaElement>('.copilot__input')!.value).toBe('')
    expect(host.querySelector('.copilot__error')).toBeNull()
    expect(host.querySelector('.copilot__typing')).toBeNull()
  })

  it('keeps a confirmed model error when the send response is lost', async () => {
    let rejectSend!: (error: Error) => void
    let requestId = ''
    rpcMock.call.mockImplementation((method: string, params?: Record<string, unknown>) => {
      if (method === 'chat.history') return Promise.resolve({ messages: [] })
      if (method === 'chat.send') {
        requestId = String(params?.clientRequestId ?? '')
        return new Promise((_, reject) => { rejectSend = reject })
      }
      return Promise.resolve({ skills: [] })
    })
    const store = mountCopilot()
    await flush()
    await sendDraft('show the real model failure')
    await vi.waitFor(() => expect(requestId).not.toBe(''))
    const key = `studio.${store.project!.id}`
    emitSessionEvent('session.event.error', {
      client_request_id: requestId,
      task_id: 'turn-error',
      turn_id: 'turn-error',
      message: 'provider quota exhausted',
    }, { session: key })
    await flush()
    rejectSend(new Error('response connection lost'))
    await flush()

    expect(host.querySelector('.copilot__error')?.textContent).toContain('provider quota exhausted')
    expect(host.querySelector<HTMLTextAreaElement>('.copilot__input')!.value).toBe('')
    expect(host.querySelector('.copilot__typing')).toBeNull()
  })

  it('does not let a history retry overwrite or strand the current send', async () => {
    let rejectSend!: (error: Error) => void
    let historyCalls = 0
    rpcMock.call.mockImplementation((method: string) => {
      if (method === 'skills.list') return Promise.resolve({ skills: [] })
      if (method === 'chat.send') return new Promise((_, reject) => { rejectSend = reject })
      historyCalls += 1
      if (historyCalls === 1) return Promise.reject(new Error('history offline'))
      return Promise.resolve({ messages: [{ role: 'assistant', text: 'older thread' }] })
    })
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    mountCopilot()
    await flush()
    await sendDraft('live request')
    await vi.waitFor(() => expect(rejectSend).toBeTypeOf('function'))

    host.querySelector<HTMLButtonElement>('[data-testid="studio-history-retry"]')!.click()
    await flush()
    expect(host.querySelector('.copilot__thread')?.textContent).toContain('live request')
    expect(host.querySelector('.copilot__thread')?.textContent).not.toContain('older thread')

    rejectSend(new Error('send offline'))
    await flush()
    expect(host.querySelector<HTMLTextAreaElement>('.copilot__input')!.value).toBe('live request')
    expect(host.querySelector('.copilot__typing')).toBeNull()
    expect(Array.from(host.querySelectorAll('.copilot__error')).some(item => item.textContent?.includes('send offline'))).toBe(true)
    expect(error).toHaveBeenCalled()
  })
})
