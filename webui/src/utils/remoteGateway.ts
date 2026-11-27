/**
 * 远程团队网关地址解析。
 *
 * 企业版允许把整套工作台接到一台已部署的 Marguerite 网关上：
 * 对话、文件、终端与 SSH 台账都在那台机器执行，本机只保留界面。
 * 用户可能粘贴 `https://team.example.com`、`https://team.example.com/gw`
 * 或直接粘贴 WebSocket 地址，这里统一折算成 REST 健康检查与 WS 入口。
 */

export interface RemoteEndpoints {
  /** HTTP(S) 基址，不含末尾斜杠。 */
  baseUrl: string
  /** 网关存活探测地址。 */
  healthUrl: string
  /** RPC WebSocket 地址。 */
  wsUrl: string
}

function trimTrailingSlash(value: string): string {
  return value.replace(/\/+$/, '')
}

/**
 * 解析用户输入；非法协议或空值返回 null（由界面给出可读错误）。
 * 路径前缀会保留，便于反向代理把团队网关挂在 `/gw` 下。
 */
export function resolveRemoteEndpoints(raw: string): RemoteEndpoints | null {
  const input = raw.trim()
  if (!input) return null
  let url: URL
  try {
    url = new URL(input)
  } catch (error) {
    // 非法 URL 是用户输入的常态分支：null 即「界面给可读错误」的契约，
    // warn 供排障对账（本函数只在用户改动地址时被调用，不会刷屏）。
    console.warn('[remote-gateway] 网关地址不是合法 URL，按无效输入处理', error)
    return null
  }
  const protocol = url.protocol
  if (protocol !== 'http:' && protocol !== 'https:' && protocol !== 'ws:' && protocol !== 'wss:') {
    return null
  }

  const isWs = protocol === 'ws:' || protocol === 'wss:'
  const httpProtocol = protocol === 'https:' || protocol === 'wss:' ? 'https:' : 'http:'
  const wsProtocol = httpProtocol === 'https:' ? 'wss:' : 'ws:'
  const path = trimTrailingSlash(url.pathname)
  // 允许直接粘贴 `/ws`：基址要退回到它前面，避免拼出 `/ws/ws`。
  const basePath = isWs && path.endsWith('/ws') ? path.slice(0, -3) : path
  const baseUrl = `${httpProtocol}//${url.host}${basePath}`
  const wsPath = isWs && path.endsWith('/ws') ? path : `${basePath}/ws`

  return {
    baseUrl,
    healthUrl: `${baseUrl}/api/health`,
    wsUrl: `${wsProtocol}//${url.host}${wsPath || '/ws'}`,
  }
}

/** 当前配置是否指向本机（本机地址不算“远程团队网关”）。 */
export function isLocalGateway(raw: string, currentHost: string): boolean {
  const endpoints = resolveRemoteEndpoints(raw)
  if (!endpoints) return false
  try {
    const url = new URL(endpoints.baseUrl)
    if (url.host === currentHost) return true
    // 回环别名仍是本机：从 localhost 页面粘贴 127.0.0.1 不应被当成团队网关。
    return ['localhost', '127.0.0.1', '::1', '0.0.0.0'].includes(url.hostname)
  } catch (error) {
    // baseUrl 由 resolveRemoteEndpoints 构造，正常不可达；真解析失败按「非本机」
    // 保守处理并留痕，避免静默改变远程/本机判定。
    console.warn('[remote-gateway] baseUrl 二次解析失败，按非本机网关处理', error)
    return false
  }
}
