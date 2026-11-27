// 推理档位控制器：行为与拆分前 ChatView 装配层逐字一致。
// 只驱动纯状态/动作，不依赖全局 store：rpc / sessionKey / 模型能力 / storage 全部注入。
import { describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string, named?: Record<string, unknown>) => (
      named ? `${key}:${String(named.model ?? '')}` : key
    ),
  }),
}))

import { useComposerEffortController, type ComposerEffortRpc } from './useComposerEffortController'
import type { ModelCapabilityContract } from '@/types/modelCapability'

type Store = Map<string, string>

function fakeStorage(seed: Record<string, string> = {}) {
  const store: Store = new Map(Object.entries(seed))
  return {
    store,
    getItem: (key: string) => (store.has(key) ? store.get(key)! : null),
    setItem: (key: string, value: string) => { store.set(key, value) },
    removeItem: (key: string) => { store.delete(key) },
  }
}

function capability(efforts: Record<string, unknown>): ModelCapabilityContract {
  return {
    thinking: { protocol: 'reasoning_effort', efforts: efforts as never },
    context: { default_tokens: 1, max_tokens: 1, max_output_tokens: 1, activation: { kind: 'automatic' } },
    cache: { semantics: 'unknown' },
  }
}

function makeRpc(options: {
  supported?: string[]
  serverEffort?: string | null
} = {}) {
  const supported = new Set(options.supported ?? [])
  const call = vi.fn(async (method: string) => {
    if (method === 'session.thinking.get') return { effort: options.serverEffort ?? null }
    if (method === 'model.effort.last') return { available: false }
    return null
  })
  const rpc = {
    supportsMethod: (method: string) => supported.has(method),
    call,
  } as unknown as ComposerEffortRpc
  return { rpc, call }
}

async function settle() {
  await nextTick()
  await Promise.resolve()
  await Promise.resolve()
}

describe('useComposerEffortController', () => {
  it('reads the initial level/origin from storage and defaults auto-upgrade to on', () => {
    const storage = fakeStorage({
      'chat.composer.effort': 'deep',
      'chat.composer.effort.origin': 'user',
      'chat.composer.effort.autoUpgrade': 'false',
    })
    const { rpc } = makeRpc()

    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref(''),
      activeModelCapability: ref(null),
      storage,
    })

    expect(controller.composerEffort.value).toBe('deep')
    expect(controller.composerEffortOrigin.value).toBe('user')
    expect(controller.composerEffortManual.value).toBe(true)
    expect(controller.effortAutoUpgrade.value).toBe(false)
  })

  it('falls back to normal/unset when storage is unavailable (boundary)', () => {
    const { rpc } = makeRpc()
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})

    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref(''),
      activeModelCapability: ref(null),
      storage: null,
    })

    expect(controller.composerEffort.value).toBe('normal')
    expect(controller.composerEffortOrigin.value).toBe('unset')
    expect(controller.composerEffortManual.value).toBe(false)
    // 无 storage 时写入路径必须静默降级，不抛错。
    expect(() => controller.setComposerEffort('max')).not.toThrow()
    expect(controller.composerEffort.value).toBe('max')
    warn.mockRestore()
  })

  it('pins the level as user-selected and persists both level and origin', () => {
    const storage = fakeStorage()
    const { rpc, call } = makeRpc({ supported: ['session.thinking.set'] })
    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref('s-1'),
      activeModelCapability: ref(null),
      storage,
    })

    controller.setComposerEffort('xhigh')

    expect(controller.composerEffort.value).toBe('xhigh')
    expect(controller.composerEffortOrigin.value).toBe('user')
    expect(controller.composerEffortManual.value).toBe(true)
    expect(storage.store.get('chat.composer.effort')).toBe('xhigh')
    expect(storage.store.get('chat.composer.effort.origin')).toBe('user')
    expect(call).toHaveBeenCalledWith('session.thinking.set', { sessionKey: 's-1', effort: 'xhigh' })
  })

  it('does not call the server without a session key (boundary)', () => {
    const storage = fakeStorage()
    const { rpc, call } = makeRpc({ supported: ['session.thinking.set'] })
    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref(''),
      activeModelCapability: ref(null),
      storage,
    })

    controller.setComposerEffort('deep')

    expect(call).not.toHaveBeenCalledWith('session.thinking.set', expect.anything())
    expect(storage.store.get('chat.composer.effort')).toBe('deep')
  })

  it('resets to the lowest supported effort for the active model, or normal without one', async () => {
    const storage = fakeStorage()
    const { rpc } = makeRpc({ supported: ['session.thinking.clear'] })
    const model = ref<ModelCapabilityContract | null>(capability({ deep: {} }))
    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref('s-1'),
      activeModelCapability: model,
      storage,
    })
    await settle()

    controller.setComposerEffort('max')
    controller.resetComposerEffort()

    expect(controller.composerEffort.value).toBe('deep')
    expect(controller.composerEffortOrigin.value).toBe('unset')
    expect(storage.store.get('chat.composer.effort')).toBe('deep')
    expect(storage.store.get('chat.composer.effort.origin')).toBe('unset')
  })

  it('normalizes an unsupported off level when the active model changes', async () => {
    const storage = fakeStorage({ 'chat.composer.effort': 'off' })
    const { rpc } = makeRpc()
    const model = ref<ModelCapabilityContract | null>(null)
    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref(''),
      activeModelCapability: model,
      storage,
    })
    expect(controller.composerEffort.value).toBe('off')

    model.value = capability({ deep: {} })
    await settle()

    expect(controller.composerEffort.value).toBe('deep')
    expect(controller.composerEffortOrigin.value).toBe('normalized')
    expect(controller.composerEffortManual.value).toBe(false)
  })

  it('ignores null/invalid server effort but adopts a valid one as normalized', async () => {
    const storage = fakeStorage({
      'chat.composer.effort': 'normal',
      'chat.composer.effort.origin': 'unset',
    })
    const { rpc } = makeRpc({ supported: ['session.thinking.get'], serverEffort: null })
    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref('s-1'),
      activeModelCapability: ref(null),
      storage,
    })
    await settle()
    expect(controller.composerEffort.value).toBe('normal')

    await controller.syncEffortFromServer()
    expect(controller.composerEffort.value).toBe('normal')
    expect(controller.composerEffortOrigin.value).toBe('unset')

    const invalid = useComposerEffortController({
      rpc: makeRpc({ supported: ['session.thinking.get'], serverEffort: 'bogus' }).rpc,
      sessionKey: ref('s-2'),
      activeModelCapability: ref(null),
      storage: fakeStorage({
        'chat.composer.effort': 'normal',
        'chat.composer.effort.origin': 'unset',
      }),
    })
    await settle()
    await invalid.syncEffortFromServer()
    expect(invalid.composerEffort.value).toBe('normal')

    const valid = useComposerEffortController({
      rpc: makeRpc({ supported: ['session.thinking.get'], serverEffort: 'max' }).rpc,
      sessionKey: ref('s-3'),
      activeModelCapability: ref(null),
      storage: fakeStorage({
        'chat.composer.effort': 'normal',
        'chat.composer.effort.origin': 'unset',
      }),
    })
    await settle()
    await valid.syncEffortFromServer()
    expect(valid.composerEffort.value).toBe('max')
    expect(valid.composerEffortOrigin.value).toBe('normalized')
    expect(valid.composerEffortManual.value).toBe(false)
  })

  it('reports the last wire injection, preferring the turn-scoped record', async () => {
    const storage = fakeStorage()
    const { rpc, call } = makeRpc({ supported: ['model.effort.last'] })
    const controller = useComposerEffortController({
      rpc,
      sessionKey: ref(''),
      activeModelCapability: ref(null),
      storage,
    })

    expect(controller.effortWireHint.value).toBe('')
    expect(controller.effortWireUnsupported.value).toBe(false)

    call.mockResolvedValueOnce({
      available: true,
      supported: false,
      model: 'gpt-x',
      recent: [{ turnScoped: true, supported: false, model: 'gpt-x' }],
    } as never)
    await controller.refreshEffortWire()
    expect(controller.effortWireUnsupported.value).toBe(true)
    expect(controller.effortWireHint.value).toBe('chat.effort.wireUnsupported:gpt-x')

    call.mockResolvedValueOnce({
      available: true,
      supported: true,
      injected: true,
      model: 'gpt-x',
      field: 'reasoning_effort',
      value: 'high',
    } as never)
    await controller.refreshEffortWire()
    expect(controller.effortWireUnsupported.value).toBe(false)
    expect(controller.effortWireHint.value).toBe('chat.effort.wireInjected:gpt-x')
  })
})
