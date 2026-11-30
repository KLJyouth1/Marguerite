/**
 * 能力包（Capability Pack）统一 schema。
 *
 * 设计约束（2026-11-03 信息架构收敛）：
 *   - **只加包，不加页面**：新增领域能力 = 在 registry 里加一条声明 + 一个执行器，
 *     不新增路由、不新增顶栏/左栏入口；
 *   - 智能体侧只做「按意图选包」，选中的包在**会话级**粘住，避免每轮换能力集
 *     打碎 prompt 前缀缓存；
 *   - 预览渲染器固定在对话面（能力包面板），产出物同时登记到产物台账。
 */

/** 能力包当前状态：`wired` 真的有执行器并产出文件；`declared` 只有声明。 */
export type PackStatus = 'wired' | 'declared'

/** 预览渲染器类型 —— 决定对话内如何呈现结果。 */
export type PackPreviewKind =
  | 'audio'
  | 'slides'
  | 'sheet'
  | 'sheets'
  | 'doc'
  | 'plan'
  | 'none'

export interface PackParamField {
  key: string
  /** `number` 走数值输入，`path` 走工作区相对路径，`select` 走枚举。 */
  type: 'number' | 'string' | 'path' | 'select' | 'text'
  /** 默认值（schema 层默认，运行时可覆盖）。 */
  default: string | number
  required?: boolean
  /** `select` 的候选值（机器值，展示走 i18n key 或原值）。 */
  options?: string[]
  /** i18n key：标签。与 `label` 二选一。 */
  labelKey?: string
  /** 直接给中文标签（当该参数只由专属面板渲染、不需要多语言时用）。 */
  label?: string
}

/** 单个动作（同一能力包内的不同执行路径，例如切分/拼接/降噪）。 */
export interface PackAction {
  id: string
  /** i18n key；与 `label` 二选一。 */
  labelKey?: string
  /** 直接给标签。用于「一种格式一个动作」这类无需翻译的枚举。 */
  label?: string
  /** 该动作的默认参数（覆盖包级默认）。 */
  defaults?: Record<string, string | number>
  /** 是否会在磁盘产出文件（`false` 的动作只返回计划/诊断）。 */
  producesFiles: boolean
}

export interface PackIntent {
  /** 动作标识（与 PackAction.id 对齐）。 */
  action: string
  /** 高置信短语（中文/英文均可，命中即加分）。 */
  phrases: string[]
  /** 领域关键词（弱信号）。 */
  keywords: string[]
}

export interface PackPermission {
  /** `none` 不需要审批；`ask` 每次执行需人工确认；`sandbox` 走沙箱策略。 */
  approval: 'none' | 'ask' | 'sandbox'
  /** 需要的工具/能力名（用于「为什么选这个包」的解释与接线核对）。 */
  scopes: string[]
}

export interface PackDegradation {
  /**
   * `explicit-fail`：依赖缺失时明确报错，不假装成功；
   * `plan-only`：只产出参数与计划（3D 包在没有本地引擎时走这条）；
   * `bridge`：交给外部工具桥（导出脚本 / 外部进程）。
   */
  mode: 'explicit-fail' | 'plan-only' | 'bridge'
  reasonKey: string
}

/** 待接线清单：`declared` 包必须写清缺哪个工具、卡在哪。 */
export interface PackWiringBlocker {
  /** 缺的工具 / RPC / 依赖名。 */
  missing: string
  /** 卡点说明的 i18n key。 */
  reasonKey: string
}

export interface CapabilityPack {
  id: string
  nameKey: string
  descKey: string
  status: PackStatus
  /** 领域分类（用于按意图归组，不用于导航）。 */
  domain: 'three-d' | 'audio' | 'office' | 'image' | 'database' | 'backend' | 'frontend' | 'ark'
  /** 智能体可识别的触发意图。 */
  intents: PackIntent[]
  actions: PackAction[]
  /** 包内包含的工具集（真实工具名或 RPC 方法名）。 */
  tools: string[]
  permissions: PackPermission
  /** 预览渲染器（一律渲染在对话内）。 */
  preview: {
    kind: PackPreviewKind
    inChat: true
  }
  /** 参数与默认值。 */
  params: PackParamField[]
  defaults: Record<string, string | number>
  /** 验收标准（人可读；门禁测的是产出文件真实存在）。 */
  acceptance: string[]
  /** 方舟 Skill 的 AI 任务清单（设计稿 §2–§6 的「交给 AI 的任务」）。 */
  aiTasks?: string[]
  /** 阶段产物文件清单（设计稿的「输出」）。 */
  outputs?: string[]
  /** 必须人拍板的决策点（AI 不代决）。 */
  humanDecisions?: string[]
  degradation: PackDegradation
  /** 仅 `declared` 包：待接线清单。 */
  blockers?: PackWiringBlocker[]
}

/** schema 版本：执行器与注册表必须一致，防止「声明了但执行器没跟上」。 */
export const PACK_SCHEMA_VERSION = 1

/** 运行时校验：注册表里每条包都必须过这一关（单测直接调用）。 */
export function validatePack(pack: CapabilityPack): string[] {
  const errors: string[] = []
  if (!pack.id.trim()) errors.push('id 不可为空')
  if (!pack.nameKey.trim()) errors.push(`${pack.id}: 缺 nameKey`)
  if (!pack.intents.length) errors.push(`${pack.id}: 缺触发意图`)
  if (!pack.actions.length) errors.push(`${pack.id}: 缺动作`)
  if (!pack.permissions.scopes.length) errors.push(`${pack.id}: 缺权限/工具声明`)
  if (!pack.acceptance.length) errors.push(`${pack.id}: 缺验收标准`)
  if (!pack.degradation.reasonKey.trim()) errors.push(`${pack.id}: 缺降级说明`)
  if (pack.status === 'declared' && !(pack.blockers?.length)) {
    errors.push(`${pack.id}: declared 包必须写待接线清单（缺什么工具、卡在哪）`)
  }
  for (const intent of pack.intents) {
    if (!pack.actions.some(action => action.id === intent.action)) {
      errors.push(`${pack.id}: 意图动作「${intent.action}」不在 actions 里`)
    }
    if (!intent.phrases.length && !intent.keywords.length) {
      errors.push(`${pack.id}: 意图「${intent.action}」既无短语也无关键词`)
    }
  }
  for (const param of pack.params) {
    if (!(param.key in pack.defaults) && param.required) {
      errors.push(`${pack.id}: 必填参数「${param.key}」缺默认值`)
    }
  }
  return errors
}
