/**
 * 就绪态（M7）：`started` ≠ 可用。
 *
 * 现状：本地模型服务「已启动」但请求不通、Tauri 窗口进程在但整窗纯白 ——
 * 进程/端口存在只能证明「起来了」，不能证明「能用」。这里把判定收敛成三态：
 *
 * · `ready`：必须**同时**有首帧可见 + 一次真实交互回执（或后端显式 `ready: true`）；
 * · `started_unverified`：已启动，但上面两条证据任一缺席 —— 显示灰点，不显示绿色；
 * · `unknown`：连「已启动」都没有。
 *
 * 口径：证据缺席一律不升级为 `ready`，也不推断失败；只如实显示「未验证可用」。
 */

export type Readiness = 'ready' | 'started_unverified' | 'unknown'

export interface ReadinessInput {
  started?: boolean | null
  /** 后端若直接给出 ready，仅当它为 true 时才采信。 */
  ready?: boolean | null
  /** 兼容字段：某些服务用 verified 表达「探测通过」。 */
  verified?: boolean | null
  /** 壳侧上报：首帧可见。 */
  firstFrame?: boolean | null
  first_frame?: boolean | null
  /** 一次真实交互回执。 */
  interactionOk?: boolean | null
  interaction_ok?: boolean | null
}

export function readinessOf(input: ReadinessInput | null | undefined): Readiness {
  if (!input || input.started !== true) return 'unknown'
  const firstFrame = input.firstFrame ?? input.first_frame ?? null
  const interaction = input.interactionOk ?? input.interaction_ok ?? null
  const explicitReady = input.ready === true || input.verified === true
  const probed = firstFrame === true && interaction === true
  return explicitReady || probed ? 'ready' : 'started_unverified'
}

/** 只有 `ready` 才允许显示「可用」绿点；其余一律不绿。 */
export function readinessIsGreen(readiness: Readiness): boolean {
  return readiness === 'ready'
}
