/**
 * useRelayModelCatalog — 模型切换入口的白名单数据源（P0-6 / 设计 §3.2、F7、§11.6）。
 *
 * 真实双源（设计 F7 / §203）：
 *   1) GET /api/v1/relay/status                 → allowed_models（relay 实际白名单，**唯一可选源**）
 *   2) GET /api/license/mobile/models/catalog   → models_catalog（目录清单，**仅补充展示**）
 *
 * 诚实纪律：目录 allowed **绝不覆盖** relay 白名单（与 APP ModelTurnRouter.kt:240-243 一致）。
 * 本批 nginx /api/ 反代未落实、relay 上游 key/预算未配置（T04），两个端点都取不到时
 * **不得伪造模型列表**：status='unavailable'，UI 显示"未开放"。
 * 本文件不含任何 provider key / base_url，也不 fetch 任何直连 provider 地址。
 */
import { computed, onMounted, ref, type Ref } from 'vue'

export type CatalogStatus = 'loading' | 'available' | 'unavailable'

export interface RelayModelCatalog {
  status: Ref<CatalogStatus>
  /** relay 实际白名单（唯一可用于选择的清单）。 */
  allowedModels: Ref<string[]>
  /** models/catalog 目录清单（仅补充展示，绝不覆盖 relay 白名单）。 */
  catalogModels: Ref<string[]>
  /** 当前选中模型（持久化于 localStorage，仅存 id，不含任何 key）。 */
  selectedModel: Ref<string>
  /** 选择模型（仅在 allowedModels 非空时生效）。 */
  selectModel: (model: string) => void
  /** 重新探测（例如部署反代后手动刷新）。 */
  refresh: () => Promise<void>
}

const STORAGE_KEY = 'marguerite.modes.model.v1'
const REQUEST_TIMEOUT_MS = 2500
const RELAY_STATUS_PATH = '/api/v1/relay/status'
const MODELS_CATALOG_PATH = '/api/license/mobile/models/catalog'

function readStored(): string {
  try {
    return window.localStorage.getItem(STORAGE_KEY) || ''
  } catch (error) {
    console.warn('[relay-model-catalog] localStorage 不可读，按空选择处理', error)
    return ''
  }
}

function writeStored(model: string): void {
  try {
    if (model) window.localStorage.setItem(STORAGE_KEY, model)
    else window.localStorage.removeItem(STORAGE_KEY)
  } catch (error) {
    console.warn('[relay-model-catalog] localStorage 不可写，选择只在本次会话生效', error)
  }
}

async function getJson(path: string): Promise<unknown> {
  const controller = new AbortController()
  const timer = window.setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS)
  try {
    const response = await fetch(path, {
      method: 'GET',
      credentials: 'same-origin',
      signal: controller.signal,
      headers: { Accept: 'application/json' },
    })
    if (!response.ok) throw new Error(`HTTP ${response.status}`)
    return await response.json()
  } finally {
    window.clearTimeout(timer)
  }
}

/** 从 relay/status 响应中取 allowed_models（兼容嵌套 status 字段）。 */
function extractAllowed(payload: unknown): string[] {
  if (!payload || typeof payload !== 'object') return []
  const root = payload as Record<string, unknown>
  const candidate = root.allowed_models ?? (root.status as Record<string, unknown> | undefined)?.allowed_models
  if (!Array.isArray(candidate)) return []
  return candidate.filter((m): m is string => typeof m === 'string' && m.trim().length > 0)
}

/** 从 models/catalog 响应中取目录清单（只展示，不参与选择，不覆盖 relay 白名单）。 */
function extractCatalog(payload: unknown): string[] {
  if (!payload || typeof payload !== 'object') return []
  const root = payload as Record<string, unknown>
  const nested = root.data && typeof root.data === 'object'
    ? (root.data as Record<string, unknown>)
    : undefined
  // 服务端真实字段为 models_catalog（license_api.py:781），兼容常见别名。
  const list = root.models_catalog ?? root.models ?? root.items ?? nested?.models
  if (!Array.isArray(list)) return []
  return list
    .map((row) => {
      if (typeof row === 'string') return row
      if (!row || typeof row !== 'object') return ''
      const obj = row as Record<string, unknown>
      const id = obj.model ?? obj.model_id ?? obj.id ?? obj.name
      return typeof id === 'string' && id.trim() ? id : ''
    })
    .filter((id): id is string => Boolean(id))
}

export function useRelayModelCatalog(): RelayModelCatalog {
  const status = ref<CatalogStatus>('loading')
  const allowedModels = ref<string[]>([])
  const catalogModels = ref<string[]>([])
  const selectedModel = ref<string>(readStored())

  async function refresh(): Promise<void> {
    status.value = 'loading'
    // 双源并行、互不拖累：relay/status 决定可选清单；models/catalog 仅补充展示。
    // 端点需登录态/反代，未配置时两者都失败 → 诚实空态，绝不编造模型列表。
    const [relayResult, catalogResult] = await Promise.allSettled([
      getJson(RELAY_STATUS_PATH),
      getJson(MODELS_CATALOG_PATH),
    ])
    catalogModels.value = catalogResult.status === 'fulfilled'
      ? extractCatalog(catalogResult.value)
      : []

    if (relayResult.status === 'rejected') {
      // 反代未落实 / relay 未配置 → 诚实"未开放"。
      allowedModels.value = []
      selectedModel.value = ''
      writeStored('')
      status.value = 'unavailable'
      return
    }
    // relay 白名单是唯一真源（设计 §11.6：目录 allowed 不能覆盖 relay 白名单）。
    const allowed = extractAllowed(relayResult.value)
    if (!allowed.length) {
      // 端点可达但白名单为空/relay 未配置 → 诚实空态，不列任何模型。
      allowedModels.value = []
      selectedModel.value = ''
      writeStored('')
      status.value = 'unavailable'
      return
    }
    allowedModels.value = allowed
    // 已存选择若不在白名单，清空（不伪造一个仍可用的假选择）。
    if (selectedModel.value && !allowed.includes(selectedModel.value)) {
      selectedModel.value = ''
      writeStored('')
    }
    status.value = 'available'
  }

  function selectModel(model: string): void {
    if (status.value !== 'available' || !allowedModels.value.includes(model)) return
    selectedModel.value = model
    writeStored(model)
  }

  onMounted(() => { void refresh() })

  return {
    status,
    allowedModels: computed(() => allowedModels.value) as Ref<string[]>,
    catalogModels: computed(() => catalogModels.value) as Ref<string[]>,
    selectedModel,
    selectModel,
    refresh,
  }
}
