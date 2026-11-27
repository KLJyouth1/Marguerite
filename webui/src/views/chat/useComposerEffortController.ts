// 推理等级（reasoning effort）控制器（从 ChatView.vue 装配层抽出，行为不变）。
// 输入框拖动条的唯一状态源：档位既写本地（新会话默认值），也写服务端
// `session.thinking.*`（跨设备/重装可恢复）。来源单独记录（用户显式选择 /
// 系统归一化 / 旧数据迁移 / 从未设置），不用一个布尔承担三种语义。
// 依赖全部经 `deps` 显式传入（含 storage 测试注入点），不读任何全局单例。
import { computed, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  COMPOSER_EFFORT_KEY,
  COMPOSER_EFFORT_ORIGIN_KEY,
  LEGACY_COMPOSER_THINKING_KEY,
  isManualEffortOrigin,
  readComposerEffortState,
  type ComposerEffortOrigin,
} from '@/composables/chat/composerEffortState'
import { isEffortLevel, thinkingFromEffort, type EffortLevel } from '@/types/effort'
import { lowestSupportedEffort, supportsEffort, type ModelCapabilityContract } from '@/types/modelCapability'

type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

export interface ComposerEffortRpc {
  supportsMethod: (method: string) => boolean
  call: <T = unknown>(method: string, params?: Record<string, unknown>) => Promise<T>
}

export interface ComposerEffortDeps {
  rpc: ComposerEffortRpc
  sessionKey: Readonly<Ref<string>>
  activeModelCapability: Readonly<Ref<ModelCapabilityContract | null>>
  /** 测试注入点；缺省用 `localStorage`（不可用时按默认档位处理）。 */
  storage?: StorageLike | null
}

const COMPOSER_EFFORT_AUTO_KEY = 'chat.composer.effort.autoUpgrade'

function defaultStorage(): StorageLike | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch (error) {
    console.warn('[chat-view] localStorage 不可用，推理档位按默认值处理', error)
    return null
  }
}

export function useComposerEffortController(deps: ComposerEffortDeps) {
  const { t } = useI18n()
  const storage = deps.storage === undefined ? defaultStorage() : deps.storage
  const { rpc, sessionKey, activeModelCapability } = deps

  const initial = (() => {
    try {
      if (!storage) throw new Error('storage unavailable')
      return readComposerEffortState(storage)
    } catch (error) {
      console.warn('[chat-view] localStorage 不可读，推理档位按默认值处理', error)
      return { level: 'normal' as EffortLevel, origin: 'unset' as const, migrated: false }
    }
  })()

  const composerEffort = ref<EffortLevel>(initial.level)
  const composerEffortOrigin = ref<ComposerEffortOrigin>(initial.origin)
  /** 只有用户显式选档才钉死档位；归一化/迁移/未设置都必须保持自动升档可用。 */
  const composerEffortManual = computed(() => isManualEffortOrigin(composerEffortOrigin.value))
  const effortAutoUpgrade = ref((() => {
    if (!storage) return true
    try { return storage.getItem(COMPOSER_EFFORT_AUTO_KEY) !== 'false' } catch (error) {
      console.warn('[chat-view] 自动升档开关读取失败，按启用处理', error)
      return true
    }
  })())

  function persistEffortLocally(level: EffortLevel) {
    if (!storage) return
    try {
      storage.setItem(COMPOSER_EFFORT_KEY, level)
      storage.removeItem(LEGACY_COMPOSER_THINKING_KEY)
    } catch (error) {
      console.warn('[chat-view] 推理档位持久化失败，仅本次会话有效', error)
    }
  }

  function persistEffortOrigin(origin: ComposerEffortOrigin) {
    if (!storage) return
    try {
      storage.setItem(COMPOSER_EFFORT_ORIGIN_KEY, origin)
    } catch (error) {
      console.warn('[chat-view] 档位来源持久化失败，仅本次会话有效', error)
    }
  }

  function setEffortAutoUpgrade(enabled: boolean) {
    effortAutoUpgrade.value = enabled
    if (!storage) return
    try {
      storage.setItem(COMPOSER_EFFORT_AUTO_KEY, String(enabled))
    } catch (error) {
      console.warn('[chat-view] 自动升档开关持久化失败，仅本次会话生效', error)
    }
  }

  watch(activeModelCapability, capability => {
    if (!capability || supportsEffort(capability, 'off') || composerEffort.value !== 'off') return
    const normalized = lowestSupportedEffort(capability)
    composerEffort.value = normalized
    // 归一化是系统写入：不得据此关闭自动升档。只有本会话用户显式选过档才保留 manual。
    if (composerEffortOrigin.value !== 'user') {
      composerEffortOrigin.value = 'normalized'
      persistEffortOrigin('normalized')
    }
    persistEffortLocally(normalized)
  }, { immediate: true })

  // 上一轮请求实际发出的思考参数（`model.effort.last`）：部分模型不在后端支持名单时
  // 会被静默跳过，这里把真实结果（注入字段/值或不支持）回显给用户核对。
  const effortWire = ref<Record<string, unknown> | null>(null)

  async function refreshEffortWire() {
    if (!rpc.supportsMethod('model.effort.last')) return
    try {
      effortWire.value = (await rpc.call('model.effort.last')) as Record<string, unknown>
    } catch { effortWire.value = null }
  }

  /** 同一回合还有预热/摘要等辅助请求，优先取最近一条 `turnScoped`（主回复那次）。 */
  function wireRecord(): Record<string, unknown> | null {
    const raw = effortWire.value
    if (!raw || raw.available !== true) return null
    const recent = Array.isArray(raw.recent) ? (raw.recent as Record<string, unknown>[]) : []
    const scoped = [...recent].reverse().find((e) => e && e.turnScoped === true)
    return (scoped || raw) as Record<string, unknown>
  }

  const effortWireHint = computed(() => {
    const wire = wireRecord()
    if (!wire) return ''
    const model = String(wire.model || '')
    if (wire.supported === false) return t('chat.effort.wireUnsupported', { model })
    if (wire.injected === true) {
      return t('chat.effort.wireInjected', {
        model,
        field: String(wire.field || ''),
        value: String(wire.value || ''),
      })
    }
    return t('chat.effort.wireOff', { model })
  })

  /** 「模型不在后端支持名单」这一种回显需要配可执行出口（打开模型选择器）。 */
  const effortWireUnsupported = computed(() => wireRecord()?.supported === false)

  /** 把档位写回服务端（best-effort）：用户只调滑块不发送时 `chat.send` 不会触发。 */
  function pushEffortToServer(level: EffortLevel) {
    const key = sessionKey.value
    if (!key || !rpc.supportsMethod('session.thinking.set')) return
    void rpc.call('session.thinking.set', { sessionKey: key, effort: level })
      .catch((err) => { console.warn('[chat-view] 写回会话思考档失败，仅本地生效', err) })
  }

  function setComposerEffort(level: EffortLevel) {
    composerEffort.value = level
    // 只有真正拖动/点选滑块才会走到这里 —— 唯一可以把档位钉死为「用户手动」的入口。
    composerEffortOrigin.value = 'user'
    persistEffortLocally(level)
    persistEffortOrigin('user')
    pushEffortToServer(level)
  }

  /** 一键回退到「跟随任务」：只清服务端档位与本地手动标记，不写死默认档。 */
  function resetComposerEffort() {
    const key = sessionKey.value
    if (key && rpc.supportsMethod('session.thinking.clear')) {
      void rpc.call('session.thinking.clear', { sessionKey: key })
        // 离线/侧车未起：本地标记仍清掉，下一轮 chat.send 不带手动档。
        .catch((err) => { console.warn('[ChatView] 清除会话思考档失败，沿用本地回退', err) })
    }
    const fallback: EffortLevel = activeModelCapability.value
      ? lowestSupportedEffort(activeModelCapability.value) : 'normal'
    composerEffort.value = fallback
    composerEffortOrigin.value = 'unset'
    persistEffortOrigin('unset')
    persistEffortLocally(fallback)
  }

  /** 会话切换/恢复时以服务端档位为准（服务端没有记录则保留本地默认值）。 */
  async function syncEffortFromServer() {
    const key = sessionKey.value
    if (!key || !rpc.supportsMethod('session.thinking.get')) return
    try {
      const res = await rpc.call<{ effort?: string | null }>('session.thinking.get', {
        sessionKey: key,
      })
      const serverEffort = res?.effort
      // `null/undefined` = 该会话从未设过档位：**不能**当成 off 覆盖用户偏好。
      if (!serverEffort || !isEffortLevel(serverEffort)) return
      if (serverEffort === composerEffort.value) {
        // 值一致时保留本会话的用户来源标记；仅把「未设置/旧迁移」升级为系统来源。
        if (composerEffortOrigin.value === 'unset' || composerEffortOrigin.value === 'legacy') {
          composerEffortOrigin.value = 'normalized'
          persistEffortOrigin('normalized')
        }
        return
      }
      composerEffort.value = serverEffort
      // 服务端值同样是系统来源：无法据此证明用户显式选过档，不能置 manual。
      composerEffortOrigin.value = 'normalized'
      persistEffortLocally(serverEffort)
      persistEffortOrigin('normalized')
    } catch (error) {
      // 读取失败保持现状（离线/侧车未起都能正常对话），但要留痕。
      console.warn('[chat-view] 读取会话思考档失败，保持本地值', error)
    }
  }

  // `immediate`：页面重开/刷新后要立刻采用服务端档位，否则滑块会停在本地默认值。
  watch(sessionKey, () => {
    void syncEffortFromServer()
  }, { immediate: true })

  /** 二值 `thinking` 语义保留：非 off 即视为开（模式/编排仍读它）。 */
  const composerThinking = computed(() => thinkingFromEffort(composerEffort.value))

  return {
    composerEffort,
    composerEffortOrigin,
    composerEffortManual,
    effortAutoUpgrade,
    effortWire,
    effortWireHint,
    effortWireUnsupported,
    composerThinking,
    setEffortAutoUpgrade,
    refreshEffortWire,
    setComposerEffort,
    resetComposerEffort,
    syncEffortFromServer,
  }
}
