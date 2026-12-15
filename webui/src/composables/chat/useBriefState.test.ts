// useBriefState 单测：RPC 层全部 mock（契约字段名逐字），验证状态机、乐观锁、
// 错误分类与重入守卫。不连网关 —— 正在运行的 18791 是旧二进制，没有 brief.*。
import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import {
  cloneBriefSections,
  classifyBriefError,
  createBriefController,
  createBriefState,
  isRevisionConflict,
  normalizeBriefSections,
  useBriefStateStore,
  type BriefSections,
} from './useBriefState'

function rpcError(code: string | number, message: string): Error {
  return Object.assign(new Error(message), { code })
}

const SESSION = 'agent:main:webchat:conv-1'

function fullSections(): BriefSections {
  return {
    goal: 'Ship the panel',
    background: 'Redesign week',
    resources: [{ label: 'Spec', ref: 'docs/spec.md' }],
    constraints: [{ text: 'No new RPC', kind: 'hard' }],
    steps: [{ title: 'Build', detail: 'vue + ts', parallelizable: true }],
    acceptance: [{ text: 'gates green' }],
    deliverableFormat: 'PR + logs',
    openQuestions: [{ text: 'Dark mode?', blocking: false }],
  }
}

function distillResponse() {
  return {
    ok: true,
    briefId: 'brief-1',
    revision: 1,
    profileId: 'default',
    verbatim: 'please ship the panel',
    brief: fullSections(),
  }
}

describe('normalizeBriefSections', () => {
  it('fills missing fields with honest empties instead of fake data', () => {
    const sections = normalizeBriefSections({ goal: 'only a goal' })
    expect(sections.goal).toBe('only a goal')
    expect(sections.background).toBe('')
    expect(sections.resources).toEqual([])
    expect(sections.steps).toEqual([])
    expect(sections.deliverableFormat).toBe('')
    expect(sections.openQuestions).toEqual([])
  })

  it('accepts snake_case aliases for the camelCase contract', () => {
    const sections = normalizeBriefSections({
      deliverable_format: 'pdf',
      open_questions: [{ text: 'q', blocking: true }],
      steps: ['a bare string step'],
    })
    expect(sections.deliverableFormat).toBe('pdf')
    expect(sections.openQuestions).toEqual([{ text: 'q', blocking: true }])
    expect(sections.steps).toEqual([{ title: 'a bare string step', detail: '', parallelizable: false }])
  })

  it('cloneBriefSections deep-copies so editing never writes back live records', () => {
    const original = fullSections()
    const draft = cloneBriefSections(original)
    draft.goal = 'changed'
    draft.steps[0].parallelizable = false
    expect(original.goal).toBe('Ship the panel')
    expect(original.steps[0].parallelizable).toBe(true)
  })
})

describe('classifyBriefError', () => {
  it('maps the contract error codes', () => {
    expect(classifyBriefError(rpcError('brief_llm_unavailable', 'model down'))).toBe('llm_unavailable')
    expect(classifyBriefError(rpcError('method_not_found', 'no such method'))).toBe('method_not_found')
    expect(classifyBriefError(rpcError(-32601, 'Method not found'))).toBe('method_not_found')
    expect(classifyBriefError(rpcError('boom', 'exploded'))).toBe('unknown')
    expect(classifyBriefError('plain string')).toBe('unknown')
    expect(isRevisionConflict(rpcError('brief_revision_conflict', 'stale'))).toBe(true)
    expect(isRevisionConflict(rpcError('other', 'stale'))).toBe(false)
  })
})

describe('createBriefState', () => {
  it('adopts a distill response verbatim and exposes latestFor per session', () => {
    const state = createBriefState()
    const record = state.upsertResponse(distillResponse(), SESSION)
    expect(record).not.toBeNull()
    expect(record?.briefId).toBe('brief-1')
    expect(record?.revision).toBe(1)
    expect(record?.phase).toBe('draft')
    expect(record?.verbatim).toBe('please ship the panel')
    expect(state.latestFor(SESSION)?.briefId).toBe('brief-1')
    expect(state.latestFor('agent:main:webchat:other')).toBeUndefined()
  })

  it('applies brief_updated events idempotently and never demotes phase', () => {
    const state = createBriefState()
    state.upsertResponse(distillResponse(), SESSION)
    state.markConfirmed('brief-1', 'run-9', 'task-9')
    // Older or equal revisions must not overwrite the executing state.
    expect(state.applyEvent({
      session_key: SESSION,
      briefId: 'brief-1',
      revision: 1,
      brief: { ...fullSections(), goal: 'stale goal' },
      phase: 'draft',
    })).toBe(false)
    let record = state.find('brief-1')
    expect(record?.phase).toBe('executing')
    expect(record?.brief.goal).toBe('Ship the panel')
    // Newer revision updates content but only advances the phase.
    expect(state.applyEvent({
      session_key: SESSION,
      briefId: 'brief-1',
      revision: 2,
      brief: { ...fullSections(), goal: 'remote goal' },
      phase: 'confirmed',
    })).toBe(true)
    record = state.find('brief-1')
    expect(record?.brief.goal).toBe('remote goal')
    expect(record?.phase).toBe('executing')
    // done from the gateway can close it out.
    expect(state.applyEvent({
      session_key: SESSION, briefId: 'brief-1', revision: 3, phase: 'done',
    })).toBe(true)
    expect(state.find('brief-1')?.phase).toBe('done')
  })

  it('ignores malformed events and adopts unknown full-fidelity briefs', () => {
    const state = createBriefState()
    expect(state.applyEvent({ revision: 4 })).toBe(false)
    expect(state.applyEvent(null)).toBe(false)
    expect(state.applyEvent({
      session_key: 'agent:main:webchat:elsewhere',
      briefId: 'brief-2',
      revision: 5,
      brief: fullSections(),
    })).toBe(true)
    expect(state.find('brief-2')?.sessionKey).toBe('agent:main:webchat:elsewhere')
  })

  it('caps retained briefs per session at 8 (newest first)', () => {
    const state = createBriefState()
    for (let i = 0; i < 10; i += 1) {
      state.upsertResponse({ ...distillResponse(), briefId: `brief-${i}`, revision: 1 }, SESSION)
    }
    const forSession = state.records.value.filter(record => record.sessionKey === SESSION)
    expect(forSession.length).toBe(8)
    expect(forSession[0].briefId).toBe('brief-9')
  })
})

describe('createBriefController · RPC contract shapes', () => {
  it('brief.distill sends exactly {sessionKey,message} and adopts the record', async () => {
    const rpc = { call: vi.fn().mockResolvedValue(distillResponse()) }
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {},
    })
    await expect(controller.distill('  please ship the panel  ')).resolves.toBe(true)
    expect(rpc.call).toHaveBeenCalledWith('brief.distill', {
      sessionKey: SESSION,
      message: 'please ship the panel',
    })
    expect(controller.state.latestFor(SESSION)?.brief.goal).toBe('Ship the panel')
    expect(controller.pendingAction.value).toBeNull()
  })

  it('optional profileId/contextDepth are only sent when provided', async () => {
    const rpc = { call: vi.fn().mockResolvedValue(distillResponse()) }
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {},
    })
    await controller.distill('hello', { profileId: 'dev', contextDepth: 3 })
    expect(rpc.call).toHaveBeenCalledWith('brief.distill', {
      sessionKey: SESSION, message: 'hello', profileId: 'dev', contextDepth: 3,
    })
  })

  it('records llm unavailability as a retryable stub without a toast', async () => {
    const notify = vi.fn()
    const rpc = { call: vi.fn().mockRejectedValue(rpcError('brief_llm_unavailable', 'model busy')) }
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: notify,
    })
    await expect(controller.distill('do the thing')).resolves.toBe(false)
    const record = controller.state.latestFor(SESSION)
    expect(record?.errorCode).toBe('llm_unavailable')
    expect(record?.briefId).toBe('')
    expect(record?.verbatim).toBe('do the thing')
    expect(notify).not.toHaveBeenCalled()
  })

  it('degrades to method_not_found on an old gateway', async () => {
    const rpc = { call: vi.fn().mockRejectedValue(rpcError(-32601, 'Method not found')) }
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {},
    })
    await controller.distill('anything')
    expect(controller.state.latestFor(SESSION)?.errorCode).toBe('method_not_found')
  })

  it('brief.update carries {briefId,brief} and adopts the returned revision', async () => {
    const rpc = { call: vi.fn().mockResolvedValue({ ok: true, revision: 4 }) }
    const state = createBriefState()
    state.upsertResponse(distillResponse(), SESSION)
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {}, state,
    })
    const sections = fullSections()
    await expect(controller.update('brief-1', sections)).resolves.toBe(true)
    expect(rpc.call).toHaveBeenCalledWith('brief.update', { briefId: 'brief-1', brief: sections })
    const record = state.find('brief-1')
    expect(record?.revision).toBe(4)
    expect(record?.phase).toBe('edited')
  })

  it('brief_revision_conflict marks the record for reload instead of overwriting', async () => {
    const rpc = {
      call: vi.fn()
        .mockRejectedValueOnce(rpcError('brief_revision_conflict', 'remote revision 7 > 1'))
        .mockResolvedValueOnce({
          ok: true,
          briefId: 'brief-1',
          revision: 7,
          profileId: 'default',
          verbatim: 'please ship the panel',
          brief: { ...fullSections(), goal: 'remote goal' },
        }),
    }
    const state = createBriefState()
    state.upsertResponse(distillResponse(), SESSION)
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {}, state,
    })
    await expect(controller.update('brief-1', fullSections())).resolves.toBe(false)
    expect(state.find('brief-1')?.conflict).toBe(true)
    // reload fetches brief.get and the authoritative revision clears the flag.
    await expect(controller.reload('brief-1')).resolves.toBe(true)
    expect(rpc.call).toHaveBeenLastCalledWith('brief.get', { briefId: 'brief-1' })
    const record = state.find('brief-1')
    expect(record?.conflict).toBe(false)
    expect(record?.revision).toBe(7)
    expect(record?.brief.goal).toBe('remote goal')
  })

  it('brief.confirmRun moves the card to executing with run identity', async () => {
    const rpc = {
      call: vi.fn().mockResolvedValue({
        ok: true, runId: 'run-77', sessionKey: SESSION, taskId: 'task-77',
      }),
    }
    const state = createBriefState()
    state.upsertResponse(distillResponse(), SESSION)
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {}, state,
    })
    await expect(controller.confirmRun('brief-1')).resolves.toBe(true)
    expect(rpc.call).toHaveBeenCalledWith('brief.confirmRun', { briefId: 'brief-1' })
    const record = state.find('brief-1')
    expect(record?.phase).toBe('executing')
    expect(record?.runId).toBe('run-77')
    expect(record?.taskId).toBe('task-77')
  })

  it('controller refuses confirmRun without an explicit resolved blocking question', async () => {
    const rpc = { call: vi.fn() }
    const state = createBriefState()
    state.upsertResponse({
      ...distillResponse(),
      brief: {
        ...fullSections(),
        openQuestions: [{ text: 'Which month?', blocking: true }],
      },
    }, SESSION)
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {}, state,
    })
    await expect(controller.confirmRun('brief-1')).resolves.toBe(false)
    expect(rpc.call).not.toHaveBeenCalled()
    expect(state.find('brief-1')?.phase).not.toBe('executing')
  })

  it('serializes mutations through the pendingAction re-entry guard', async () => {
    let release!: (value: unknown) => void
    const rpc = {
      call: vi.fn().mockImplementation(
        () => new Promise(resolve => { release = resolve }),
      ),
    }
    const controller = createBriefController({
      rpc, sessionKey: ref(SESSION), notifyError: () => {},
    })
    const first = controller.distill('hello')
    expect(controller.pendingAction.value).toBe('distill')
    // A second mutation while the first is in flight is refused outright.
    await expect(controller.distill('again')).resolves.toBe(false)
    await expect(controller.confirmRun('brief-1')).resolves.toBe(false)
    expect(rpc.call).toHaveBeenCalledTimes(1)
    release(distillResponse())
    await expect(first).resolves.toBe(true)
    expect(controller.pendingAction.value).toBeNull()
  })

  it('ignores distill without a session or empty message', async () => {
    const rpc = { call: vi.fn() }
    const controller = createBriefController({
      rpc, sessionKey: ref(''), notifyError: () => {},
    })
    await expect(controller.distill('hi')).resolves.toBe(false)
    expect(rpc.call).not.toHaveBeenCalled()
  })
})

describe('useBriefStateStore (Pinia singleton shared by card + events)', () => {
  it('event dispatch through the store is visible to the card reader', () => {
    setActivePinia(createPinia())
    const store = useBriefStateStore()
    store.upsertResponse(distillResponse(), SESSION)
    store.applyEvent({
      session_key: SESSION,
      briefId: 'brief-1',
      revision: 2,
      phase: 'done',
    })
    expect(store.latestFor(SESSION)?.phase).toBe('done')
    // A second store() call returns the same records (singleton semantics).
    expect(useBriefStateStore().find('brief-1')?.revision).toBe(2)
  })
})
