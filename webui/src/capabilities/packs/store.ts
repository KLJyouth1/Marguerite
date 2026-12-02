import { computed, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import { CAPABILITY_PACKS, findPack } from './registry'
import {
  AUTO_SELECT_CONFIDENCE,
  decideStickySelection,
  detectPackIntent,
  type PackIntentMatch,
} from './intents'
import type { CapabilityPack } from './schema'
import {
  OfficeApiError,
  buildSpec,
  loadSample,
  officeApi,
  toPackResult,
  type OfficeFormat,
} from './office'
import { executeArkPack } from './arkExecutor'

/** 一次「为什么选这个包」的可解释记录。 */
export interface PackSelectionRecord {
  sessionKey: string
  packId: string
  action: string
  confidence: number
  matched: string[]
  /** session-start（会话首轮）/ intent-change（任务类型变化）/ manual / settings-entry */
  reason: 'session-start' | 'intent-change' | 'manual' | 'settings-entry'
  /** 本次决策是否**保持**了上一轮的选择（粘住即保护前缀缓存）。 */
  kept: boolean
  previousPackId?: string
  at: number
}

export interface PackFile {
  name: string
  path: string
  bytes: number
  mime?: string
  artifactId?: string
  downloadUrl?: string
}

export type PackPreview =
  | { kind: 'audio'; url: string; name: string; format: string; durationSec: number; bytes: number }
  | { kind: 'slides'; title: string; slides: Array<{ title: string; bullets: string[] }> }
  | { kind: 'sheet'; name: string; rows: string[][] }
  | { kind: 'plan'; steps: string[] }
  | { kind: 'none' }

export interface PackRunResult {
  ok: boolean
  code?: string
  packId: string
  action: string
  summary?: string
  /** 明确降级（例如 3D 无本地引擎）：不渲染、只给计划。 */
  degraded?: boolean
  degradationReason?: string
  files: PackFile[]
  preview: PackPreview
  error?: string
  /** 可执行的修复建议（例如「图片路径不存在，改成真实路径」）。 */
  remedy?: string
  /** 生成过程中的告警（字体回退、主题未回写等），不阻断交付但要显示。 */
  warnings?: string[]
  /** 办公文档专属读数（页数/表数/耗时/公式数），由 office 执行器回填。 */
  office?: import('./office').OfficeGenerateResult
  blockers?: Array<{ missing: string; reasonKey: string }>
}

export type PackRunStatus = 'idle' | 'running' | 'done' | 'failed'

interface PackState {
  panelOpen: boolean
  panelReason: string
  activePackId: string
  activeActionId: string
  params: Record<string, string | number>
  status: PackRunStatus
  result: PackRunResult | null
  error: string
}

const state = ref<PackState>({
  panelOpen: false,
  panelReason: '',
  activePackId: 'audio-editing',
  activeActionId: 'trim',
  params: { ...(findPack('audio-editing')?.defaults ?? {}) },
  status: 'idle',
  result: null,
  error: '',
})

/** 会话级粘住的选择（不跨会话共享：新会话重新选包）。 */
const selections = ref<Record<string, PackSelectionRecord>>({})
/** 最近的决策记录（含「保持不变」），用于解释「为什么没换包」。 */
const history = ref<PackSelectionRecord[]>([])
const HISTORY_LIMIT = 20

function pushHistory(record: PackSelectionRecord) {
  history.value = [record, ...history.value].slice(0, HISTORY_LIMIT)
}

function activePack(): CapabilityPack {
  return findPack(state.value.activePackId) ?? CAPABILITY_PACKS[0]
}

function packParams(pack: CapabilityPack, actionId: string): Record<string, string | number> {
  const action = pack.actions.find(item => item.id === actionId)
  return { ...pack.defaults, ...(action?.defaults ?? {}) }
}

function applyPack(id: string, actionId?: string) {
  const pack = findPack(id)
  if (!pack) return
  const nextAction = actionId && pack.actions.some(a => a.id === actionId)
    ? actionId
    : pack.actions[0].id
  state.value.activePackId = pack.id
  state.value.activeActionId = nextAction
  state.value.params = packParams(pack, nextAction)
  state.value.result = null
  state.value.error = ''
  state.value.status = 'idle'
}

/**
 * 3D 包的降级产物：参数 + 计划 + 外部工具桥。
 *
 * 本机没有 3D/高斯泼溅引擎时，这就是这个包**真实的、不注水**的输出。
 * 不调用内核 RPC、不假装渲染、不产出网格文件 —— 用户拿到的是一份可照着
 * 用外部工具（Nerfstudio / gsplat / COLMAP / Blender）执行的计划。
 */
function buildThreeDPlan(
  pack: CapabilityPack,
  action: string,
  params: Record<string, string | number>,
): PackRunResult {
  const source = String(params.source ?? '').trim()
  const targetFaces = Number(params.targetFaces ?? 200000)
  const format = String(params.format ?? 'ply')
  const engine = String(params.engine ?? 'auto')
  const steps = [
    `1. 输入：${source || '未提供源文件（先用外部工具采集）'}`,
    `2. 重建：外部工具桥（Nerfstudio / gsplat / COLMAP${engine === 'blender' ? ' / Blender' : ''}）`,
    `3. 目标面数：${targetFaces}`,
    `4. 导出格式：${format}`,
    '5. 本机无 3D/泼溅引擎：不渲染、不产出网格文件，只给计划与外部桥',
  ]
  return {
    ok: true,
    packId: pack.id,
    action,
    degraded: true,
    degradationReason: pack.degradation.reasonKey,
    files: [],
    preview: { kind: 'plan', steps },
    summary: `3D 计划（引擎：${engine}，导出：${format}）— 本机无引擎，走参数与计划降级`,
  }
}

export function useCapabilityPacks() {
  const selectedFor = (sessionKey: string): PackSelectionRecord | null => (
    sessionKey ? selections.value[sessionKey] ?? null : null
  )

  /**
   * 旁路观察一条用户消息：只在**会话开始**或**任务类型明显变化**时选包。
   *
   * 返回本次决策（含 keep），调用方据此决定是否打开面板；
   * 不修改已粘住的包 —— 每轮重选会打碎 prompt 前缀缓存。
   */
  function noteUserIntent(sessionKey: string, text: string): PackSelectionRecord | null {
    if (!sessionKey) return null
    const candidate: PackIntentMatch | null = detectPackIntent(text)
    const current = selectedFor(sessionKey)
    const decision = decideStickySelection({
      currentPackId: current?.packId ?? null,
      candidate,
    })
    if (decision.action === 'none' || !candidate) {
      if (current && decision.action === 'keep') {
        pushHistory({ ...current, kept: true, at: Date.now() })
      }
      return null
    }
    if (decision.action === 'keep') {
      pushHistory({
        ...current!,
        matched: candidate.matched,
        confidence: candidate.confidence,
        kept: true,
        at: Date.now(),
      })
      return current
    }
    const record: PackSelectionRecord = {
      sessionKey,
      packId: candidate.packId,
      action: candidate.action,
      confidence: candidate.confidence,
      matched: candidate.matched,
      reason: decision.reason === 'intent-change' ? 'intent-change' : 'session-start',
      kept: false,
      previousPackId: current?.packId,
      at: Date.now(),
    }
    selections.value = { ...selections.value, [sessionKey]: record }
    pushHistory(record)
    return record
  }

  function openPanel(options: { reason?: string; packId?: string; sessionKey?: string } = {}) {
    const sessionKey = options.sessionKey || ''
    const selected = sessionKey ? selectedFor(sessionKey) : null
    const packId = options.packId || selected?.packId || state.value.activePackId
    applyPack(packId, selected?.packId === packId ? selected.action : undefined)
    state.value.panelReason = options.reason || 'manual'
    state.value.panelOpen = true
  }

  function closePanel() {
    state.value.panelOpen = false
  }

  function selectPack(packId: string, sessionKey = '') {
    applyPack(packId)
    if (sessionKey) {
      const record: PackSelectionRecord = {
        sessionKey,
        packId,
        action: state.value.activeActionId,
        confidence: 1,
        matched: [],
        reason: 'manual',
        kept: false,
        previousPackId: selections.value[sessionKey]?.packId,
        at: Date.now(),
      }
      selections.value = { ...selections.value, [sessionKey]: record }
      pushHistory(record)
    }
  }

  function selectAction(actionId: string) {
    const pack = activePack()
    if (!pack.actions.some(action => action.id === actionId)) return
    state.value.activeActionId = actionId
    state.value.params = packParams(pack, actionId)
    state.value.result = null
    state.value.status = 'idle'
    state.value.error = ''
  }

  function setParam(key: string, value: string | number) {
    state.value.params = { ...state.value.params, [key]: value }
  }

  async function run(options: { sessionKey?: string; projectPath?: string } = {}) {
    const pack = activePack()
    state.value.status = 'running'
    state.value.error = ''
    state.value.result = null

    if (pack.status === 'declared') {
      // 声明包不假装执行：直接给出待接线清单（这就是它此刻的真实状态）。
      state.value.status = 'failed'
      state.value.result = {
        ok: false,
        code: 'PACK_NOT_WIRED',
        packId: pack.id,
        action: state.value.activeActionId,
        files: [],
        preview: { kind: 'plan', steps: pack.blockers?.map(b => b.missing) ?? [] },
        blockers: pack.blockers,
        error: 'PACK_NOT_WIRED',
        summary: '',
      }
      return state.value.result
    }

    // 3D 包：本机没有 3D/泼溅引擎时，**降级就是产品形态**（参数 + 计划 + 外部工具桥）。
    // 这条路径不依赖内核 RPC，直接在前端产出计划，不假装能渲染、不产出网格文件。
    if (pack.id === 'three-d-gaussian') {
      const result = buildThreeDPlan(pack, state.value.activeActionId, state.value.params)
      state.value.result = result
      state.value.status = 'done'
      return result
    }

    // 办公文档包：走 `/api/office/*`（pyengine 侧真生成 docx/pptx/xlsx），
    // 不走 packs.execute —— 那条 RPC 目前没有办公执行器。
    if (pack.id === 'office-docs') {
      const action = state.value.activeActionId as OfficeFormat
      try {
        const sample = await loadSample(String(state.value.params.template || 'formal-report'), action)
        const spec = buildSpec(action, state.value.params, sample)
        spec.sessionKey = options.sessionKey || ''
        spec.projectPath = options.projectPath || ''
        const payload = await officeApi.generate({ ...spec })
        const result = toPackResult(payload, action)
        state.value.result = result
        state.value.status = 'done'
        return result
      } catch (error: unknown) {
        const apiError = error instanceof OfficeApiError ? error : null
        const body = apiError?.body
        const message = body?.error || (error instanceof Error ? error.message : String(error))
        const result: PackRunResult = {
          ok: false,
          code: body?.code || 'OFFICE_GENERATE_FAILED',
          packId: pack.id,
          action,
          files: [],
          preview: { kind: 'none' },
          error: message,
          remedy: body?.remedy || '确认侧车（pyengine 网关）在运行，再重试',
          warnings: [],
        }
        state.value.result = result
        state.value.status = 'failed'
        state.value.error = message
        return result
      }
    }

    // 方舟包：走 webui 侧 ark 执行器（arkExecutor.ts），不走 packs.execute RPC ——
    // core 的 packs.rs 目前没有 ark 处理器（待 Windows 联调）；执行器经
    // workspace.file.write/read 把阶段文档写回本地 ark/，再对写回内容判定检查点。
    if (pack.domain === 'ark') {
      const result = await executeArkPack({
        pack,
        action: state.value.activeActionId,
        params: state.value.params,
        projectPath: options.projectPath || '',
        rpc: useRpcStore(),
      })
      state.value.result = result
      state.value.status = result.ok ? 'done' : 'failed'
      if (!result.ok) state.value.error = result.error || result.code || ''
      return result
    }

    try {
      const rpc = useRpcStore()
      const payload = await rpc.call<PackRunResult>('packs.execute', {
        packId: pack.id,
        action: state.value.activeActionId,
        sessionKey: options.sessionKey || '',
        projectPath: options.projectPath || '',
        params: { ...state.value.params },
      })
      const result: PackRunResult = {
        ...payload,
        packId: pack.id,
        action: state.value.activeActionId,
        files: Array.isArray(payload?.files) ? payload.files : [],
        preview: payload?.preview ?? { kind: 'none' },
      }
      state.value.result = result
      state.value.status = result.ok ? 'done' : 'failed'
      if (!result.ok) state.value.error = result.error || result.code || ''
      return result
    } catch (error: unknown) {
      // packs.execute 调用本身失败（网关不可达 / RPC 抛错）。如实降级：
      // 不假装产出文件，把失败原因写进结果，并给出该包的降级说明。
      // 注意：packs.execute 自 2026-11-30 起已存在（methods.rs:932-937），
      // 这里的 PACK_RPC_PENDING 只表示「本次调用没通」，不再表示「RPC 未接入」。
      const message = error instanceof Error ? error.message : String(error)
      const result: PackRunResult = {
        ok: false,
        code: 'PACK_RPC_PENDING',
        packId: pack.id,
        action: state.value.activeActionId,
        files: [],
        preview: { kind: 'none' },
        error: message,
        degraded: true,
        degradationReason: pack.degradation.reasonKey,
        blockers: [
          { missing: 'packs.execute 调用失败（见 error）', reasonKey: pack.degradation.reasonKey },
        ],
      }
      state.value.status = 'failed'
      state.value.error = message
      state.value.result = result
      return result
    }
  }

  return {
    state,
    packs: computed(() => CAPABILITY_PACKS),
    history,
    activePack: computed(activePack),
    selectionFor: selectedFor,
    noteUserIntent,
    openPanel,
    closePanel,
    selectPack,
    selectAction,
    setParam,
    run,
    autoThreshold: AUTO_SELECT_CONFIDENCE,
  }
}
