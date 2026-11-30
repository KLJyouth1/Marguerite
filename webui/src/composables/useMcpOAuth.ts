/**
 * useMcpOAuth.ts — MCP 真实 OAuth 接入的代码框架（2026-11-30）。
 *
 * 依据：docs/design/mcp-oauth-flow-2026-11-30.md。
 *
 * 本文件只做流程与代码框架，不接通任何真实授权：
 * - 滴滴 / 麦当劳没有公开的 OAuth 授权码 + PKCE 入口（2026-11-30 已核实），
 *   它们的现实路径是“控制台签发凭证 + keyring 存放 + 只读核查”（A 路）；
 *   本文件的授权码 + PKCE 流程（B 路）是留给未来标准 OAuth 服务的框架，
 *   全部 token 端点都是占位符常量，只有核实过的地址才能替换它们。
 * - 本文件不发任何网络请求：token 交换 / 刷新 / 撤销的函数是骨架，
 *   `fetch` 调用处留 TODO，由 Rust 侧命令接管（client_secret 绝不进前端）。
 * - 所有密钥类字段只用占位符；code_verifier / state / nonce 只存内存，
 *   绝不写 localStorage、日志、聊天记录。
 */

/** 授权码 + PKCE 会话：只活在内存里，一次性使用，用完即销毁。 */
export interface OAuthSession {
  serviceId: string
  codeVerifier: string
  state: string
  nonce: string
  createdAtMs: number
}

/** 回调解析结果：成功带 code；拒绝带 error；校验失败带 reason。 */
export type OAuthCallbackResult =
  | { kind: 'code'; code: string; state: string }
  | { kind: 'error'; error: string; errorDescription?: string; state: string }
  | { kind: 'invalid'; reason: string }

export type McpEnvironment = 'sandbox' | 'production'

/** Marguerite 权限项（设计文档 §4.1）：本地门禁的唯一口径。 */
export type McpPermission =
  | 'read.estimate'
  | 'read.orders'
  | 'write.order'
  | 'write.cancel'
  | 'write.redeem'

export interface OAuthProviderConfig {
  serviceId: string
  /** 占位符：真实 client_id 由 Noah 在服务方控制台创建应用后填入配置，不进仓库。 */
  clientId: string
  /**
   * 授权端点。占位符 `__OAUTH_AUTHORIZE_ENDPOINT__` 表示该服务方
   * 目前没有核实过的公开 authorize 地址；核实后才能替换。
   */
  authorizeEndpoint: string
  /** token 端点，同上，占位符，未核实不替换。 */
  tokenEndpoint: string
  /** 撤销端点，同上；服务方无公开撤销端点时为 null（本地删 keyring + 控制台吊销）。 */
  revocationEndpoint: string | null
  /** 回调地址：定案为自定义协议（设计文档 §3），备选回环由配置切换。 */
  redirectUri: string
  /** Marguerite 权限项 → 服务方 scope 字符串；服务方无 scope 体系时为空。 */
  scopeMap: Partial<Record<McpPermission, string>>
  /** 该服务默认请求的权限项。 */
  defaultPermissions: McpPermission[]
}

/** 回调地址定案：自定义协议（设计文档 §3）。 */
export const MARGUERITE_OAUTH_CALLBACK = 'marguerite://oauth/callback'
/** 备选：本地回环固定端口（仅当服务方拒绝登记自定义协议时启用）。 */
export const MARGUERITE_OAUTH_LOOPBACK_CALLBACK = 'http://127.0.0.1:18731/oauth/callback'

/**
 * 已核实的 MCP 服务器地址（2026-11-30 核实，见设计文档 §9）。
 * 注意：这些是 MCP 服务器地址，不是 OAuth authorize / token 端点，
 * 不能当作 OAuth 端点使用。
 */
export const MCP_SERVICE_ENDPOINTS = {
  didi: {
    production: 'https://mcp.didichuxing.com/mcp-servers',
    sandbox: 'https://mcp.didichuxing.com/mcp-servers-sandbox',
    docsUrl: 'https://mcp.didichuxing.com/',
  },
  'mcdonalds-cn': {
    production: 'https://mcp.mcd.cn',
    // 麦当劳无独立沙箱端点：沙箱阶段只调只读工具（设计文档 §9）。
    sandbox: 'https://mcp.mcd.cn',
    docsUrl: 'https://open.mcd.cn/mcp/doc',
  },
} as const

/**
 * B 路 provider 配置：两家服务目前都没有核实过的 OAuth 端点，
 * 因此 authorize / token / revocation 全是占位符或 null。
 * TODO（联调前置）：Noah 完成商务 / 开发者资质接洽、拿到服务方书面确认的
 * 端点地址后，才能把占位符换成真实地址；换之前不许发任何请求。
 */
export const OAUTH_PROVIDER_CONFIGS: Record<string, OAuthProviderConfig> = {
  didi: {
    serviceId: 'didi',
    clientId: '__MARGUERITE_OAUTH_CLIENT_ID__',
    authorizeEndpoint: '__OAUTH_AUTHORIZE_ENDPOINT__',
    tokenEndpoint: '__OAUTH_TOKEN_ENDPOINT__',
    revocationEndpoint: null,
    redirectUri: MARGUERITE_OAUTH_CALLBACK,
    // 滴滴无公开 scope 体系：权限由控制台签发的 Key 与工具级门禁表达，不编 scope。
    scopeMap: {},
    defaultPermissions: ['read.estimate', 'read.orders'],
  },
  'mcdonalds-cn': {
    serviceId: 'mcdonalds-cn',
    clientId: '__MARGUERITE_OAUTH_CLIENT_ID__',
    authorizeEndpoint: '__OAUTH_AUTHORIZE_ENDPOINT__',
    tokenEndpoint: '__OAUTH_TOKEN_ENDPOINT__',
    revocationEndpoint: null,
    redirectUri: MARGUERITE_OAUTH_CALLBACK,
    // 麦当劳无公开 scope 体系，同上。
    scopeMap: {},
    defaultPermissions: ['read.estimate', 'read.orders'],
  },
}

function base64UrlEncode(bytes: Uint8Array): string {
  let binary = ''
  for (const byte of bytes) binary += String.fromCharCode(byte)
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '')
}

function randomBase64Url(byteLength: number): string {
  const bytes = new Uint8Array(byteLength)
  crypto.getRandomValues(bytes)
  return base64UrlEncode(bytes)
}

/**
 * 生成 PKCE code_verifier：43–128 字符（RFC 7636 §4.1）。
 * 默认 64 字节随机 → 86 字符 base64url。
 */
export function generateCodeVerifier(byteLength = 64): string {
  return randomBase64Url(byteLength)
}

/**
 * 生成 PKCE code_challenge（S256，RFC 7636 §4.2）：
 * BASE64URL(SHA256(ASCII(code_verifier)))。
 * 自检向量见测试（RFC 7636 附录 B）。
 */
export async function generateCodeChallenge(verifier: string): Promise<string> {
  const data = new TextEncoder().encode(verifier)
  const digest = await crypto.subtle.digest('SHA-256', data)
  return base64UrlEncode(new Uint8Array(digest))
}

/** 生成一次授权会话：verifier + state + nonce 全随机，只存内存。 */
export function createOAuthSession(serviceId: string): OAuthSession {
  return {
    serviceId,
    codeVerifier: generateCodeVerifier(),
    state: randomBase64Url(32),
    nonce: randomBase64Url(32),
    createdAtMs: Date.now(),
  }
}

/**
 * 构造授权 URL（RFC 6749 §4.1.1、RFC 7636 §4.3）。
 * 断言见测试：response_type / client_id / redirect_uri / scope / state /
 * code_challenge / code_challenge_method / nonce 齐全，且 URL 里
 * 没有任何 client_secret / token / key 参数。
 */
export async function buildAuthorizationUrl(
  config: OAuthProviderConfig,
  session: OAuthSession,
): Promise<string> {
  // 占位符端点（未核实的 authorize 地址）不得构造 URL：直接报未接线，
  // 不许用 `new URL()` 抛一个含义不明的 Invalid URL，也不许编一个地址。
  if (!/^https?:\/\//.test(config.authorizeEndpoint)) {
    throw new Error(
      'OAUTH_NOT_WIRED: authorize 端点未核实（占位符），不能构造授权 URL——' +
        '见 docs/design/mcp-oauth-flow-2026-11-30.md §6',
    )
  }
  const challenge = await generateCodeChallenge(session.codeVerifier)
  const scopes = config.defaultPermissions
    .map((permission) => config.scopeMap[permission])
    .filter((scope): scope is string => Boolean(scope))
  const url = new URL(config.authorizeEndpoint)
  url.searchParams.set('response_type', 'code')
  url.searchParams.set('client_id', config.clientId)
  url.searchParams.set('redirect_uri', config.redirectUri)
  if (scopes.length) url.searchParams.set('scope', scopes.join(' '))
  url.searchParams.set('state', session.state)
  url.searchParams.set('code_challenge', challenge)
  url.searchParams.set('code_challenge_method', 'S256')
  url.searchParams.set('nonce', session.nonce)
  return url.toString()
}

/**
 * 恒定时间比较（防时序侧信道）：state 校验必须用它，不用 `===`。
 * 长度不同直接返回 false（长度本身不是秘密）。
 */
export function timingSafeEqualStrings(a: string, b: string): boolean {
  if (a.length !== b.length) return false
  let diff = 0
  for (let i = 0; i < a.length; i++) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i)
  }
  return diff === 0
}

/**
 * 解析 OAuth 回调 URL（`marguerite://oauth/callback?code=…&state=…`）。
 * 顺序：先校验 state，再处理 error / code（设计文档 §5，顺序不可颠倒，
 * 否则伪造的拒绝回调能把用户状态写成 denied）。
 * 不匹配 / 缺参数时返回 `{ kind: 'invalid' }`，调用方不得改状态机。
 */
export function parseOAuthCallback(
  callbackUrl: string,
  session: OAuthSession,
): OAuthCallbackResult {
  let url: URL
  try {
    url = new URL(callbackUrl)
  } catch {
    return { kind: 'invalid', reason: 'callback_url_not_parseable' }
  }
  const state = url.searchParams.get('state')
  if (!state) return { kind: 'invalid', reason: 'missing_state' }
  if (!timingSafeEqualStrings(state, session.state)) {
    return { kind: 'invalid', reason: 'state_mismatch' }
  }
  const error = url.searchParams.get('error')
  if (error) {
    return {
      kind: 'error',
      error,
      errorDescription: url.searchParams.get('error_description') ?? undefined,
      state,
    }
  }
  const code = url.searchParams.get('code')
  if (!code) return { kind: 'invalid', reason: 'missing_code' }
  return { kind: 'code', code, state }
}

/** token 端点返回的最小形状（RFC 6749 §5.1）。 */
export interface TokenResponse {
  access_token: string
  token_type: string
  expires_in?: number
  refresh_token?: string
  scope?: string
}

/**
 * token 交换骨架（`grant_type=authorization_code`）。
 * TODO（联调前置）：本函数目前只做参数校验，不发请求。
 * 真实实现必须由 Rust 侧 Tauri 命令发请求（`mcp_oauth_exchange_code`），
 * 前端只传 code / verifier / redirect_uri；client_secret 若服务方要求，
 * 只进 keyring、只在 Rust 侧使用，永远不出现在这里。
 */
export async function exchangeCodeForToken(
  _config: OAuthProviderConfig,
  _session: OAuthSession,
  _code: string,
): Promise<TokenResponse> {
  throw new Error(
    'OAUTH_NOT_WIRED: token 交换未接线——服务方无核实过的 token 端点，' +
      '联调前置见 docs/design/mcp-oauth-flow-2026-11-30.md §6',
  )
}

/**
 * token 刷新骨架（`grant_type=refresh_token`）。
 * TODO：同上，由 Rust 侧实现；`invalid_grant` 表示凭证失效，
 * 调用方应把状态记为 revoked 并提示重新授权（设计文档 §8）。
 */
export async function refreshAccessToken(
  _config: OAuthProviderConfig,
  _refreshToken: string,
): Promise<TokenResponse> {
  throw new Error(
    'OAUTH_NOT_WIRED: token 刷新未接线——见 docs/design/mcp-oauth-flow-2026-11-30.md §6',
  )
}

/**
 * token 撤销骨架（RFC 7009）。
 * 服务方无公开撤销端点时（滴滴 / 麦当劳目前如此），调用方应：
 * 本地删 keyring 凭证 + 提示用户去官方控制台吊销 / 重新生成，
 * 不许谎称“已通知服务方撤销”。
 */
export async function revokeToken(
  _config: OAuthProviderConfig,
  _token: string,
  _tokenTypeHint: 'access_token' | 'refresh_token' = 'access_token',
): Promise<void> {
  throw new Error(
    'OAUTH_NOT_WIRED: token 撤销未接线——见 docs/design/mcp-oauth-flow-2026-11-30.md §6',
  )
}

/** 只读核查证据：`markAuthorizedAfterVerification()` 唯一的合法凭证。 */
export interface VerificationEvidence {
  /** 固定为 'read-only-probe'：只有只读核查能写 authorized。 */
  method: 'read-only-probe'
  /** 核查通过的 MCP 服务器地址（须是 MCP_SERVICE_ENDPOINTS 里核实过的地址）。 */
  endpoint: string
  /** 核查通过的权限项。 */
  permissions: McpPermission[]
  /** 核查通过的时刻（ISO）。 */
  at: string
}
