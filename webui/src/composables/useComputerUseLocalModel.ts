/**
 * useComputerUseLocalModel.ts — Computer Use 启用流程：环境检测 + 本地模型弹窗决策。
 *
 * 两条轴，别混（2026-12-02 叙事收口）：
 * - **执行环境**：电脑操控跑在哪。旧宣传的「7×24 云电脑」已下线，目标形态是
 *   **桌面端自带的本地虚拟机**（stores/vm.ts + /vm-console 监管面；网关 vm.* 尚未
 *   上线时如实视为「本机演示」，不许提前声称已隔离）。
 * - **推理模型**：决策请求发给谁。本文件的「本地模型（Fara-7B）/ 云端模型」弹窗
 *   说的是这条轴——「云端」指模型供应商 API，与执行环境无关，保留原措辞。
 *
 * 启用流程（宿主在 BrowserControlPanel 的「开始控制」入口调用
 * `enableComputerUse`）：
 * 1. 激活客户端内全部 computer-use skill / tool（见 computerUseSkills.ts，
 *    逐项记结果，缺后端的一律诚实标未接线）；
 * 2. 探测本机环境（vLLM 端点 / Ollama 端点 / PATH 工具链 / 磁盘空间）；
 * 3. 环境符合且用户未选“不再提示”时，宿主弹出 FaraLocalModelPrompt.vue
 *    询问是否采用本地模型。
 *
 * 计费口径（只写在注释与设计节里，不改已推送的计费文档）：
 * 本地推理不消耗积分——本地 vLLM 推理不走中转站、不产生上游 token 账单，
 * 因此不扣积分、不进积分账本；只有云端模型调用才按既有口径计费。
 * 弹窗文案必须写清这一点，不许含糊成“免费模型”。
 *
 * 诚实规则（写法范例是 useToolchainProbe.ts）：
 * - 探测只发根路径 GET（连通性检查），绝不发真实推理请求；
 * - 超时 3 秒；fetch 不可用 / 探测通道不存在时判 `unverified`，不编造；
 * - 磁盘空间、PATH 工具链若无检测通道，一律标“未核实 / 待 Windows”，
 *   不编造数字；vLLM 端点可达即证明运行时已就绪，工具链缺失不推翻它；
 * - 所有异步入口永不抛错，失败一律以结果对象返回。
 *
 * Fara-7B 事实（评估 lane 已核实，本模块只照此实现，不改数字）：
 * - 实验性模型，须沙箱运行；关键点（购买、付款、发邮件、登录、提交申请等）
 *   必须停下等用户确认——本流程只负责“是否采用本地模型”的选择，不改变
 *   任何关键点审批逻辑。
 * - 本地部署官方路线是 vLLM + GPU（`vllm serve "microsoft/Fara-7B"
 *   --port 5000`，OpenAI 兼容端点）；Ollama / llama.cpp 非官方，不作为
 *   “环境符合”的依据；BF16 权重约 16.58 GB；显存具体数官方未给，不写。
 * - 推理要求 ChatML 模板 + 指定 system prompt、上下文 ≥15000 tokens、
 *   temperature 0、上下文 128k；工具调用是文本内嵌 computer_use JSON，
 *   不是标准 function calling。
 */
import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'
import {
  activateComputerUseSkills,
} from './computerUseSkills'
import type {
  ActivateComputerUseOptions,
  ComputerUseActivationSummary,
} from './computerUseSkills'

/** 本机 vLLM 端点（官方部署命令的默认端口；仅回环地址）。 */
export const FARA_VLLM_URL = 'http://127.0.0.1:5000'
/** Ollama 端点（仅作参考探测；Ollama 部署 Fara-7B 非官方路线）。 */
export const FARA_OLLAMA_URL = 'http://127.0.0.1:11434'
/** BF16 权重体积（约 16.58 GB；磁盘核查用，不写显存数——官方未给）。 */
export const FARA_WEIGHT_GB = 16.6
/** Fara-7B 推理要求的最小上下文（tokens）。 */
export const FARA_MIN_CONTEXT_TOKENS = 15000
/** 端点探测超时（毫秒）。 */
export const FARA_PROBE_TIMEOUT_MS = 3000
/** 用户偏好存储键。 */
export const FARA_PROMPT_PREFERENCE_KEY = 'marguerite.computer-use.fara-prompt.v1'

/** 环境检测三档：符合 / 不符合（写清缺什么）/ 未核实。 */
export type FaraEnvironmentVerdict = 'ready' | 'not-ready' | 'unverified'

export type FaraEndpointState = 'reachable' | 'unreachable' | 'unverified'

export interface FaraEndpointProbe {
  url: string
  state: FaraEndpointState
  /** HTTP 状态码（仅 fetch 收到响应时有；根路径 404 也算可达）。 */
  statusCode?: number
  latencyMs?: number
  detail: string
}

export interface FaraToolchainCheck {
  command: string
  /** true=在 PATH，false=不在，null=无检测通道（未核实）。 */
  found: boolean | null
  detail: string
}

export interface FaraDiskCheck {
  /** 剩余空间（GB）；null=无检测通道（未核实），不编造数字。 */
  freeGb: number | null
  /** 权重约 16.6 GB；freeGb 为 null 时不做“够/不够”的判断。 */
  sufficient: boolean | null
  detail: string
}

export interface FaraEnvironment {
  probedAt: string
  verdict: FaraEnvironmentVerdict
  vllm: FaraEndpointProbe
  ollama: FaraEndpointProbe
  toolchain: FaraToolchainCheck[]
  disk: FaraDiskCheck
  /** 不符合时缺什么；未核实时缺什么检测通道。 */
  missing: string[]
  notes: string[]
}

/** 用户对本地模型弹窗的三选一偏好。 */
export type FaraPromptChoice = 'unset' | 'use-local' | 'use-cloud' | 'never-ask'

export interface FaraPromptPreference {
  choice: FaraPromptChoice
  decidedAt: string | null
}

export interface FaraPreferenceStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

export type FaraFetch = (
  url: string,
  init?: { signal?: AbortSignal },
) => Promise<{ status: number }>

/** 检查某命令是否在 PATH（宿主注入；默认无通道，见下）。 */
export type FaraPathChecker = (command: string) => Promise<boolean | null>
/** 检查磁盘剩余空间（GB；宿主注入；默认无通道）。 */
export type FaraDiskChecker = () => Promise<number | null>

export interface DetectFaraEnvironmentOptions {
  fetchFn?: FaraFetch
  timeoutMs?: number
  checkCommandInPath?: FaraPathChecker
  checkDiskFreeGb?: FaraDiskChecker
}

const TOOLCHAIN_COMMANDS = ['ollama', 'vllm', 'nvidia-smi'] as const

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/** 带超时的 Promise.race（useToolchainProbe.ts 同款写法）：超时即拒，带定时器清理。 */
function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      const error = new Error(`Probe timed out after ${ms}ms`)
      error.name = 'AbortError'
      reject(error)
    }, ms)
  })
  return Promise.race([promise, timeout]).finally(() => {
    if (timer !== undefined) clearTimeout(timer)
  })
}

/** 根路径 GET 探测：收到任何 HTTP 响应即算可达（vLLM 根路径回 404 也算）。 */
export async function probeFaraEndpoint(
  url: string,
  options: { fetchFn?: FaraFetch; timeoutMs?: number } = {},
): Promise<FaraEndpointProbe> {
  const fetchFn = options.fetchFn ?? (typeof fetch === 'function' ? fetch : undefined)
  if (!fetchFn) {
    return {
      url,
      state: 'unverified',
      detail: '无法探测：当前环境无 fetch，端点状态未核实。',
    }
  }
  const timeoutMs = options.timeoutMs ?? FARA_PROBE_TIMEOUT_MS
  const startedAt = Date.now()
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), timeoutMs)
  try {
    // 超时用 Promise.race 兜底：只靠 AbortSignal 不够——不合作的 fetch
    //（忽略 signal）会永远挂起；race 保证超时后一定返回 unreachable。
    //（写法范例是 useToolchainProbe.ts 的 withTimeout。）
    const response = await withTimeout(fetchFn(url, { signal: controller.signal }), timeoutMs)
    return {
      url,
      state: 'reachable',
      statusCode: response.status,
      latencyMs: Date.now() - startedAt,
      detail: `端点可达（HTTP ${response.status}，根路径探测，未发推理请求）。`,
    }
  } catch (error) {
    const isTimeout =
      (error instanceof Error && error.name === 'AbortError') ||
      (error instanceof DOMException && error.name === 'AbortError')
    return {
      url,
      state: 'unreachable',
      latencyMs: Date.now() - startedAt,
      detail: isTimeout
        ? `端点未响应：${timeoutMs}ms 内无应答（超时）。`
        : '端点未响应：连接被拒绝或网络不可达（本地模型未启动）。',
    }
  } finally {
    clearTimeout(timer)
  }
}

/**
 * 环境检测：端点探测 + 工具链 + 磁盘。永不抛错。
 *  verdict 规则：
 * - vLLM 可达 → ready（运行时已就绪；工具链/磁盘未核实只进 notes，不推翻）；
 * - vLLM 明确不可达 → not-ready（missing 写清缺什么）；
 * - vLLM 无法探测（无 fetch）→ unverified。
 */
export async function detectFaraEnvironment(
  options: DetectFaraEnvironmentOptions = {},
): Promise<FaraEnvironment> {
  const timeoutMs = options.timeoutMs ?? FARA_PROBE_TIMEOUT_MS
  const [vllm, ollama] = await Promise.all([
    probeFaraEndpoint(FARA_VLLM_URL, { fetchFn: options.fetchFn, timeoutMs }),
    probeFaraEndpoint(FARA_OLLAMA_URL, { fetchFn: options.fetchFn, timeoutMs }),
  ])

  const toolchain: FaraToolchainCheck[] = []
  for (const command of TOOLCHAIN_COMMANDS) {
    if (!options.checkCommandInPath) {
      toolchain.push({
        command,
        found: null,
        detail: '未核实：无检测通道（待 Windows：需 Tauri 命令或后端探测）。',
      })
    } else {
      try {
        const found = await options.checkCommandInPath(command)
        toolchain.push({
          command,
          found,
          detail:
            found === null
              ? '未核实：检测通道未返回结果。'
              : found
                ? `已在 PATH 中找到 ${command}。`
                : `未在 PATH 中找到 ${command}。`,
        })
      } catch {
        toolchain.push({
          command,
          found: null,
          detail: '未核实：检测抛错，未返回结果。',
        })
      }
    }
  }

  let disk: FaraDiskCheck
  if (!options.checkDiskFreeGb) {
    disk = {
      freeGb: null,
      sufficient: null,
      detail: `未核实：无检测通道（待 Windows）。权重约 ${FARA_WEIGHT_GB} GB，需另行确认磁盘余量。`,
    }
  } else {
    try {
      const freeGb = await options.checkDiskFreeGb()
      disk = {
        freeGb,
        sufficient: freeGb === null ? null : freeGb >= FARA_WEIGHT_GB,
        detail:
          freeGb === null
            ? '未核实：检测通道未返回磁盘余量。'
            : `磁盘剩余约 ${freeGb} GB（权重约 ${FARA_WEIGHT_GB} GB）。`,
      }
    } catch {
      disk = {
        freeGb: null,
        sufficient: null,
        detail: '未核实：磁盘检测抛错，未返回结果。',
      }
    }
  }

  const missing: string[] = []
  const notes: string[] = []
  let verdict: FaraEnvironmentVerdict
  if (vllm.state === 'reachable') {
    verdict = 'ready'
    if (ollama.state === 'reachable') notes.push('Ollama 端点也可达，但 Ollama 部署 Fara-7B 非官方路线，不作为采用依据。')
    if (disk.freeGb === null) notes.push('磁盘余量未核实（待 Windows）；vLLM 已在运行，权重应已在本地。')
    const unverifiedTools = toolchain.filter((t) => t.found === null).map((t) => t.command)
    if (unverifiedTools.length > 0) notes.push(`工具链未核实：${unverifiedTools.join('、')}（无检测通道，待 Windows）。`)
  } else if (vllm.state === 'unverified') {
    verdict = 'unverified'
    missing.push('无法探测本机端点：当前环境无 fetch/网络探测通道，环境状态未核实。')
  } else {
    verdict = 'not-ready'
    missing.push(`vLLM 端点 ${FARA_VLLM_URL} 未响应（本地模型未启动）。`)
    if (ollama.state === 'reachable') {
      notes.push('Ollama 端点可达，但 Ollama 部署 Fara-7B 非官方路线，不作为采用依据。')
    } else if (ollama.state === 'unreachable') {
      missing.push(`Ollama 端点 ${FARA_OLLAMA_URL} 也未响应。`)
    }
    if (disk.freeGb === null) {
      missing.push(`磁盘余量未核实（权重约 ${FARA_WEIGHT_GB} GB，需另行确认）。`)
    } else if (disk.sufficient === false) {
      missing.push(`磁盘剩余约 ${disk.freeGb} GB，不足权重约 ${FARA_WEIGHT_GB} GB。`)
    }
    const missingTools = toolchain.filter((t) => t.found === false).map((t) => t.command)
    if (missingTools.length > 0) missing.push(`未在 PATH 中找到：${missingTools.join('、')}。`)
  }

  return {
    probedAt: new Date().toISOString(),
    verdict,
    vllm,
    ollama,
    toolchain,
    disk,
    missing,
    notes,
  }
}

/** 三档文案（供弹窗与宿主展示用）。 */
export function faraVerdictLabel(verdict: FaraEnvironmentVerdict): string {
  switch (verdict) {
    case 'ready':
      return '符合：本地模型已就绪'
    case 'not-ready':
      return '不符合：本地模型未就绪'
    case 'unverified':
      return '未核实：环境状态未知'
  }
}

// ---------------------------------------------------------------------------
// 用户偏好（localStorage，读写失败不抛错）
// ---------------------------------------------------------------------------

function defaultPreferenceStorage(): FaraPreferenceStorage | null {
  try {
    if (typeof localStorage !== 'undefined') return localStorage
  } catch {
    return null
  }
  return null
}

export const UNSET_PREFERENCE: FaraPromptPreference = {
  choice: 'unset',
  decidedAt: null,
}

export function readFaraPromptPreference(
  storage?: FaraPreferenceStorage | null,
): FaraPromptPreference {
  const store = storage ?? defaultPreferenceStorage()
  if (!store) return { ...UNSET_PREFERENCE }
  try {
    const raw = store.getItem(FARA_PROMPT_PREFERENCE_KEY)
    if (!raw) return { ...UNSET_PREFERENCE }
    const parsed: unknown = JSON.parse(raw)
    if (!isRecord(parsed)) return { ...UNSET_PREFERENCE }
    const choice = parsed.choice
    if (
      choice !== 'use-local' &&
      choice !== 'use-cloud' &&
      choice !== 'never-ask'
    ) {
      return { ...UNSET_PREFERENCE }
    }
    return {
      choice,
      decidedAt: typeof parsed.decidedAt === 'string' ? parsed.decidedAt : null,
    }
  } catch {
    return { ...UNSET_PREFERENCE }
  }
}

/** 写偏好；返回是否真的写进去了（无存储通道时返回 false，不抛错）。 */
export function writeFaraPromptPreference(
  choice: FaraPromptChoice,
  storage?: FaraPreferenceStorage | null,
): boolean {
  if (choice === 'unset') return false
  const store = storage ?? defaultPreferenceStorage()
  if (!store) return false
  try {
    store.setItem(
      FARA_PROMPT_PREFERENCE_KEY,
      JSON.stringify({
        choice,
        decidedAt: new Date().toISOString(),
      }),
    )
    return true
  } catch {
    return false
  }
}

/**
 * 是否弹出本地模型提示：只在“启用 Computer Use 且环境符合且用户未选
 * ‘不再提示’”时出现一次（choice 为 unset 时才弹；任一已选都不再弹）。
 */
export function shouldShowFaraPrompt(input: {
  computerUseEnabled: boolean
  verdict: FaraEnvironmentVerdict
  preference: FaraPromptPreference
}): boolean {
  return (
    input.computerUseEnabled &&
    input.verdict === 'ready' &&
    input.preference.choice === 'unset'
  )
}

// ---------------------------------------------------------------------------
// 响应式 composable：宿主（BrowserControlPanel）在「开始控制」时调用
// ---------------------------------------------------------------------------

export interface UseComputerUseLocalModelOptions {
  /** 环境检测注入（测试 / 宿主接线用；默认用全局 fetch 探测回环端点）。 */
  detectOptions?: DetectFaraEnvironmentOptions
  /** skill 激活注入（宿主接通后端后按 id 注入真实激活器）。 */
  activationOptions?: ActivateComputerUseOptions
  /** 偏好存储注入（默认 localStorage）。 */
  preferenceStorage?: FaraPreferenceStorage | null
  /**
   * 采用本地模型时的接线回调：宿主把 computer-use 角色指向本地 fara-7b。
   * 未接线时默认返回 not-wired（不伪造“已注册”）；宿主接通后注入真实现。
   */
  onAdoptLocalModel?: () => Promise<{ ok: boolean; detail: string }> | { ok: boolean; detail: string }
}

export interface UseComputerUseLocalModel {
  /** 是否正在跑启用流程（激活 + 检测）。 */
  enabling: Ref<boolean>
  computerUseEnabled: Ref<boolean>
  environment: Ref<FaraEnvironment | null>
  activation: Ref<ComputerUseActivationSummary | null>
  showPrompt: Ref<boolean>
  preference: Ref<FaraPromptPreference>
  verdict: ComputedRef<FaraEnvironmentVerdict | null>
  /** 启用 Computer Use：激活 skill/tool → 检测环境 → 决定是否弹窗。永不抛错。 */
  enableComputerUse: () => Promise<void>
  /** 弹窗三选一。 */
  chooseLocalModel: () => Promise<{ ok: boolean; detail: string }>
  chooseCloudModel: () => void
  dismissForever: () => void
  closePrompt: () => void
}

export function useComputerUseLocalModel(
  options: UseComputerUseLocalModelOptions = {},
): UseComputerUseLocalModel {
  const enabling = ref(false)
  const computerUseEnabled = ref(false)
  const environment = ref<FaraEnvironment | null>(null)
  const activation = ref<ComputerUseActivationSummary | null>(null)
  const showPrompt = ref(false)
  const preference = ref<FaraPromptPreference>(
    readFaraPromptPreference(options.preferenceStorage),
  )

  const verdict = computed<FaraEnvironmentVerdict | null>(
    () => environment.value?.verdict ?? null,
  )

  async function enableComputerUse(): Promise<void> {
    if (enabling.value) return
    enabling.value = true
    try {
      activation.value = await activateComputerUseSkills(options.activationOptions)
      environment.value = await detectFaraEnvironment(options.detectOptions)
      computerUseEnabled.value = true
      preference.value = readFaraPromptPreference(options.preferenceStorage)
      showPrompt.value = shouldShowFaraPrompt({
        computerUseEnabled: true,
        verdict: environment.value.verdict,
        preference: preference.value,
      })
    } finally {
      enabling.value = false
    }
  }

  async function chooseLocalModel(): Promise<{ ok: boolean; detail: string }> {
    const adopted = options.onAdoptLocalModel
      ? await options.onAdoptLocalModel()
      : {
          ok: false,
          detail: '未接线：需宿主把 computer-use 角色指向本地 fara-7b（大管家注册表），当前只记下了你的选择。',
        }
    preference.value = {
      choice: 'use-local',
      decidedAt: new Date().toISOString(),
    }
    writeFaraPromptPreference('use-local', options.preferenceStorage)
    showPrompt.value = false
    return adopted
  }

  function chooseCloudModel(): void {
    preference.value = { choice: 'use-cloud', decidedAt: new Date().toISOString() }
    writeFaraPromptPreference('use-cloud', options.preferenceStorage)
    showPrompt.value = false
  }

  function dismissForever(): void {
    preference.value = { choice: 'never-ask', decidedAt: new Date().toISOString() }
    writeFaraPromptPreference('never-ask', options.preferenceStorage)
    showPrompt.value = false
  }

  function closePrompt(): void {
    // 只关掉本次弹窗，不记偏好：下次启用且环境符合时还会再问。
    showPrompt.value = false
  }

  return {
    enabling,
    computerUseEnabled,
    environment,
    activation,
    showPrompt,
    preference,
    verdict,
    enableComputerUse,
    chooseLocalModel,
    chooseCloudModel,
    dismissForever,
    closePrompt,
  }
}
