/**
 * computerUseSkills.ts — Computer Use 能力启用时要激活的 skill / tool 清单。
 *
 * 清单来源：桥上 muse-bridge（head 2050b2c，2026-11-30 读）真实存在的文件。
 * 每个条目都写清它在桥上的实际接线状态；“未接线”就是未接线，绝不写成已激活。
 *
 * 桥上实况（2026-11-30）：
 * - 浏览器控制入口是 `webui/src/components/marguerite/BrowserControlPanel.vue`
 *   的「开始控制」按钮，受 `backendWired` 门禁（默认 false：真实浏览器控制
 *   未接线，见该文件头注释与设计稿 browser-control-mode-2026-11-30 §1.5）。
 * - 控制权状态机 `useAgentControl.ts` 只是前端本地状态机，不控制真实浏览器。
 * - `useDeviceControl.ts` 是前端门禁 + 分级（L0–L3），执行须宿主注入真实
 *   invoke；后端 `gui/src-tauri/src/device_control.rs` 的 14 个命令是 staged、
 *   未编译、未接进 lib.rs `invoke_handler`（见该文件头“接入 lib.rs 时的待办”）。
 * - `WebAppTester.vue` 的测试执行器（runner）未接线：无 runner 时断言全是 not-run。
 * - 桥上没有专用的 computer-use skill pack：`webui/src/composables/skills/`
 *   只有 skillScenes / useSkillDetailController / useSkillProposals /
 *   useSkillRegistry / useSkillsCatalog（通用 skill 基础设施）；大管家
 *   `server/app/guardian/tools.py` 的 ToolRegistry 里也没有注册任何
 *   computer-use 工具。——这两项在清单里如实标“缺失 / 未注册”，不是缺陷
 *   隐瞒，而是留给后续任务补的口子。
 * - Fara-7B 的 11 个 computer_use 动作是模型侧文本内嵌动作（见
 *   server/app/guardian/registry.py 的 FARA_7B_COMPUTER_USE_ACTIONS），
 *   不是 ToolRegistry 里的工具，不走标准 function calling。
 *
 * 激活语义：
 * - `activateComputerUseSkills` 逐项激活，永不抛错；每项返回自己的结果，
 *   调用方据此展示“哪个成功、哪个缺后端而诚实标未接线”。
 * - 默认激活器只做“本地可做的事”（本地状态机就绪、UI 就绪）；凡是需要
 *   不存在的后端命令的，一律返回 `not-wired`，不发任何 invoke、不伪造成功。
 * - 宿主以后接通后端时，通过 `options.activators` 按 id 注入真实激活器，
 *   不用改本清单。
 */

/** 清单条目在桥上的实际接线状态。 */
export type ComputerUseSkillWiring =
  | 'available' // 桥上有实现，本机可用（本地状态机 / UI / 前端门禁）
  | 'not-wired' // 桥上有文件但后端未接线（staged、未进 invoke_handler、无 runner）
  | 'missing' // 桥上没有这一项（无专用 skill pack / 未注册工具）

export type ComputerUseSkillKind = 'skill' | 'tool' | 'panel' | 'state-machine' | 'model-action'

export type ComputerUseActivationStatus =
  | 'activated' // 已激活
  | 'already-active' // 已是激活态，重复激活是空操作
  | 'not-wired' // 缺后端而未激活（诚实标未接线）
  | 'missing' // 桥上没有这一项，无法激活
  | 'failed' // 激活器抛错 / 返回失败

export interface ComputerUseSkillItem {
  /** 清单内唯一 id（稳定，供测试与宿主注入激活器用）。 */
  id: string
  kind: ComputerUseSkillKind
  /** 桥上真实路径或模块名。 */
  source: string
  /** 一句话用途。 */
  purpose: string
  /** 启用方式：宿主 / 用户要做什么它才生效。 */
  howToEnable: string
  wiring: ComputerUseSkillWiring
  /** 未接线 / 缺失时的原因（wiring 不是 available 时必填）。 */
  wiringDetail?: string
}

export interface ComputerUseActivationResult {
  id: string
  status: ComputerUseActivationStatus
  detail: string
}

/** Fara-7B 的 computer_use 动作表（与服务端 registry.py 保持一致）。 */
export const FARA_COMPUTER_USE_ACTIONS: readonly string[] = [
  'key',
  'type',
  'mouse_move',
  'left_click',
  'scroll',
  'visit_url',
  'web_search',
  'history_back',
  'pause_and_memorize_fact',
  'wait',
  'terminate',
]

/**
 * 客户端内全部 computer-use skill / tool 清单（桥上 2050b2c 实况）。
 * 顺序即启用顺序：先本地状态机与面板，再设备命令，最后模型动作。
 */
export const COMPUTER_USE_SKILLS: readonly ComputerUseSkillItem[] = [
  {
    id: 'agent-control-state-machine',
    kind: 'state-machine',
    source: 'webui/src/composables/useAgentControl.ts',
    purpose: '浏览器控制权状态机（idle / running / paused / user-control）与任务卡片、Heartbeat 节流。',
    howToEnable: '创建 useAgentControl() 实例即可用；接管与停止是本地同步动作，不等待后端。',
    wiring: 'available',
  },
  {
    id: 'browser-control-panel',
    kind: 'panel',
    source: 'webui/src/components/marguerite/BrowserControlPanel.vue',
    purpose: 'Computer Use 的启用入口：「开始控制」按钮 + 控制权交接 + 任务卡片。',
    howToEnable: '挂载面板；真实控制须 backendWired=true（默认 false 时开始控制禁用并明示未接线）。',
    wiring: 'available',
  },
  {
    id: 'task-heartbeat-bar',
    kind: 'panel',
    source: 'webui/src/components/marguerite/TaskHeartbeatBar.vue',
    purpose: '预定任务与 Heartbeat 展示（计划 + 上次运行时间，不调度、不执行）。',
    howToEnable: '挂载即展示；任务状态只来自 props，不伪造执行结果。',
    wiring: 'available',
  },
  {
    id: 'web-app-tester',
    kind: 'panel',
    source: 'webui/src/components/marguerite/WebAppTester.vue',
    purpose: 'Web 应用测试：按断言清单逐项检查并出报告。',
    howToEnable: '须宿主注入 runner；无 runner 时断言全部保持 not-run，不写成通过或失败。',
    wiring: 'not-wired',
    wiringDetail: '测试执行器（真实浏览器驱动或后端命令）尚未实现，未注入 runner。',
  },
  {
    id: 'device-control-gate',
    kind: 'state-machine',
    source: 'webui/src/composables/useDeviceControl.ts',
    purpose: '设备与系统操控的前端门禁：动作分级 L0–L3、Rule of Two 升级、审批队列、执行门禁。',
    howToEnable: '创建 useDeviceControl()；执行须宿主注入真实 invoke，未注入时 canExecute 直接拒绝。',
    wiring: 'available',
  },
  {
    id: 'device-control-commands',
    kind: 'tool',
    source: 'gui/src-tauri/src/device_control.rs',
    purpose: '14 个 Tauri 设备命令：会话启停、窗口管理、鼠标、打字、截图、项目内文件读写删。',
    howToEnable: '须宿主把 14 个命令加进 lib.rs invoke_handler 与 capabilities 权限清单（见该文件头待办）；当前未接。',
    wiring: 'not-wired',
    wiringDetail:
      'staged、未编译、未接进 lib.rs invoke_handler；审批存储未接线时命令 fail-closed 拒绝执行。',
  },
  {
    id: 'computer-use-skill-pack',
    kind: 'skill',
    source: 'webui/src/composables/skills/（通用 skill 基础设施）',
    purpose: '专用的 computer-use skill pack：把“开浏览器 → 看截图 → 下动作 → 核对结果”沉淀为可复用 Skill。',
    howToEnable: '待补：需新增 skill pack 并在 useSkillRegistry 注册；当前桥上没有这一项。',
    wiring: 'missing',
    wiringDetail: '桥上 skills/ 目录只有通用基础设施，无 computer-use 专用 skill。',
  },
  {
    id: 'guardian-computer-use-tools',
    kind: 'tool',
    source: 'server/app/guardian/tools.py（ToolRegistry）',
    purpose: '大管家侧 computer-use 工具注册：供 9 子智能体按 allow-list 调用的受控工具。',
    howToEnable: '待补：需在 ToolRegistry 注册并写清风险等级与 allowed_callers；当前未注册。',
    wiring: 'missing',
    wiringDetail: 'ToolRegistry 里没有任何 computer-use 工具；默认拒绝、按工具逐项放行。',
  },
  {
    id: 'fara-computer-use-actions',
    kind: 'model-action',
    source: 'server/app/guardian/registry.py（FARA_7B_COMPUTER_USE_ACTIONS）',
    purpose: 'Fara-7B 的 11 个文本内嵌 computer_use 动作（XML 包裹的 JSON），不是标准 function calling。',
    howToEnable: '注册本地 fara-7b 模型并把 computer-use 角色指向它；推理须 ChatML 模板 + 指定 system prompt、上下文 ≥15000 tokens、temperature 0。',
    wiring: 'available',
  },
]

export type ComputerUseActivator = (
  item: ComputerUseSkillItem,
) => Promise<ComputerUseActivationResult> | ComputerUseActivationResult

export interface ActivateComputerUseOptions {
  /** 按清单 id 注入真实激活器（宿主接通后端后用）；未注入的项走默认激活器。 */
  activators?: Partial<Record<string, ComputerUseActivator>>
}

export interface ComputerUseActivationSummary {
  results: ComputerUseActivationResult[]
  activated: number
  notWired: number
  missing: number
  failed: number
}

/** 默认激活器：只做本地可做的事；缺后端的项诚实返回 not-wired / missing。 */
export function defaultComputerUseActivator(
  item: ComputerUseSkillItem,
): ComputerUseActivationResult {
  switch (item.wiring) {
    case 'available':
      return {
        id: item.id,
        status: 'activated',
        detail: '本地就绪：无需后端调用即可激活。',
      }
    case 'not-wired':
      return {
        id: item.id,
        status: 'not-wired',
        detail: item.wiringDetail ?? '后端未接线，未激活。',
      }
    case 'missing':
      return {
        id: item.id,
        status: 'missing',
        detail: item.wiringDetail ?? '桥上没有这一项，无法激活。',
      }
  }
}

/**
 * 启用 Computer Use 时逐项激活清单。永不抛错：某项激活器抛错时该项记
 * `failed` 并继续下一项；最后返回逐项结果与汇总计数。
 */
export async function activateComputerUseSkills(
  options: ActivateComputerUseOptions = {},
): Promise<ComputerUseActivationSummary> {
  const results: ComputerUseActivationResult[] = []
  for (const item of COMPUTER_USE_SKILLS) {
    const activator = options.activators?.[item.id] ?? defaultComputerUseActivator
    try {
      const result = await activator(item)
      results.push({
        id: item.id,
        status: result.status,
        detail: result.detail || '（激活器未返回说明）',
      })
    } catch (error) {
      results.push({
        id: item.id,
        status: 'failed',
        detail: error instanceof Error ? error.message : '激活失败',
      })
    }
  }
  return {
    results,
    activated: results.filter((r) => r.status === 'activated' || r.status === 'already-active').length,
    notWired: results.filter((r) => r.status === 'not-wired').length,
    missing: results.filter((r) => r.status === 'missing').length,
    failed: results.filter((r) => r.status === 'failed').length,
  }
}
