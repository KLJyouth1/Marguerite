/**
 * 网关故障四分类：把「服务器加载异常」这类笼统文案换成
 * 「哪里断了 + 能做什么」。
 *
 * 判定顺序（先排除外部环境，再判断网关自身）：
 *   1. 浏览器离线 / 网络不可达
 *   2. 网关健康探针可达但版本不一致（旧进程占端口 / 更新后没重启）
 *   3. 网关健康探针可达但握手超时（启动未完成、代理/防火墙拦截）
 *   4. 健康探针不可达（网关没启动 / 进程已退出）
 *
 * 纯函数：输入是已采集的事实，便于单测覆盖四类分支，不依赖真实网络。
 */

export type GatewayFailureKind =
  | 'gateway_not_running'
  | 'handshake_timeout'
  | 'version_mismatch'
  | 'network_unreachable'
  | 'unauthorized'

export type GatewayHealthState = 'ok' | 'unreachable' | 'unauthorized'

export interface GatewayFailureInput {
  /** RPC transport 状态。 */
  state: 'disconnected' | 'connecting' | 'connected'
  /** 最近一次连接错误文本（WebSocket / RPC 均可）。 */
  errorText?: string | null
  /** 同源 `/api/health` 的结论。 */
  health: GatewayHealthState
  /** 健康探针报告的网关版本。 */
  gatewayVersion?: string | null
  /** 当前界面版本（构建期注入）。 */
  expectedVersion?: string | null
  /** `navigator.onLine`；未知时按在线处理（不要凭空判网络故障）。 */
  online?: boolean
  /** 当前状态已持续多少毫秒（`connecting` / `disconnected`）。 */
  elapsedMs?: number
  /** 本次运行是否曾经连上过（区分「从没连上」与「连上后掉线」）。 */
  hasEverConnected?: boolean
}

export interface GatewayFailure {
  kind: GatewayFailureKind
  /** i18n 文案键（标题 / 人话 / 动作按钮）。 */
  titleKey: string
  bodyKey: string
  actionKeys: string[]
}

const HANDSHAKE_TIMEOUT_MS = 15_000

const FAILURES: Record<GatewayFailureKind, GatewayFailure> = {
  gateway_not_running: {
    kind: 'gateway_not_running',
    titleKey: 'gatewayFailure.gatewayNotRunningTitle',
    bodyKey: 'gatewayFailure.gatewayNotRunningBody',
    actionKeys: ['gatewayFailure.restartGateway', 'gatewayFailure.reconnect', 'gatewayFailure.viewLogs'],
  },
  handshake_timeout: {
    kind: 'handshake_timeout',
    titleKey: 'gatewayFailure.handshakeTimeoutTitle',
    bodyKey: 'gatewayFailure.handshakeTimeoutBody',
    actionKeys: ['gatewayFailure.reconnect', 'gatewayFailure.viewLogs'],
  },
  version_mismatch: {
    kind: 'version_mismatch',
    titleKey: 'gatewayFailure.versionMismatchTitle',
    bodyKey: 'gatewayFailure.versionMismatchBody',
    actionKeys: ['gatewayFailure.reload', 'gatewayFailure.viewLogs'],
  },
  network_unreachable: {
    kind: 'network_unreachable',
    titleKey: 'gatewayFailure.networkUnreachableTitle',
    bodyKey: 'gatewayFailure.networkUnreachableBody',
    actionKeys: ['gatewayFailure.retry', 'gatewayFailure.openConnectionSettings'],
  },
  // 网关在跑，但这份页面没有（或持有了失效的）凭据。
  // 必须与 gateway_not_running 分开：否则用户会去点「重启网关」，而网关本来就在跑，
  // 点多少次都好不了 —— 这是真机上最容易把人困住的一类误判。
  unauthorized: {
    kind: 'unauthorized',
    titleKey: 'gatewayFailure.unauthorizedTitle',
    bodyKey: 'gatewayFailure.unauthorizedBody',
    actionKeys: ['gatewayFailure.reconnect', 'gatewayFailure.viewLogs'],
  },
}

function matches(text: string | null | undefined, pattern: RegExp): boolean {
  return Boolean(text && pattern.test(text))
}

export function classifyGatewayFailure(input: GatewayFailureInput): GatewayFailure {
  if (input.online === false) return FAILURES.network_unreachable

  // 认证失败是强信号，先于 health 判定：网关可能在跑（甚至 health 可达），
  // 只是这一页没有凭据。若不先拦，会被下面的健康探针分支误判成「没运行」。
  if (input.health === 'unauthorized') return FAILURES.unauthorized
  if (matches(input.errorText, /401|403|unauthori[sz]ed|forbidden|invalid[ _-]?token|token[ _-]?(missing|required|expired|invalid)/i)) {
    return FAILURES.unauthorized
  }

  const versionDiffers = Boolean(
    input.health === 'ok'
    && input.gatewayVersion
    && input.expectedVersion
    && input.gatewayVersion !== input.expectedVersion,
  )
  if (versionDiffers) return FAILURES.version_mismatch

  const elapsed = input.elapsedMs ?? 0
  if (input.health === 'ok' && input.state === 'connecting' && elapsed >= HANDSHAKE_TIMEOUT_MS) {
    return FAILURES.handshake_timeout
  }

  // 健康探针连接被拒 = 本地网关没监听。先于错误文本判定，
  // 因为浏览器对「连接被拒」和「网络不可达」的文本都是 TypeError。
  if (input.health === 'unreachable') {
    if (matches(input.errorText, /ERR_INTERNET_DISCONNECTED|ERR_NETWORK_CHANGED|ENETUNREACH|offline/i)) {
      return FAILURES.network_unreachable
    }
    return FAILURES.gateway_not_running
  }

  if (matches(input.errorText, /RPC_TIMEOUT|timed out|timeout/i)) {
    return FAILURES.handshake_timeout
  }
  if (matches(input.errorText, /ECONNREFUSED|connection refused/i)) {
    return FAILURES.gateway_not_running
  }
  if (matches(input.errorText, /ERR_INTERNET_DISCONNECTED|ERR_NETWORK_CHANGED|ENETUNREACH|offline/i)) {
    return FAILURES.network_unreachable
  }

  // 曾连上又掉线：按握手超时处理（给「重新连接」，而不是让用户以为网关没安装）。
  if (input.state === 'disconnected' && input.hasEverConnected) {
    return FAILURES.handshake_timeout
  }

  // 健康探针可达却连不上：网关活着，问题在握手或凭据上，绝不是「没运行」。
  // 这条曾在真机上造成误导：探针 200、WS 不见、UI 报「网关没运行」，用户重启无效。
  if (input.health === 'ok') return FAILURES.handshake_timeout

  return FAILURES.gateway_not_running
}
