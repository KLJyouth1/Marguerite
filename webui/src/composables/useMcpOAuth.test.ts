/**
 * useMcpOAuth.test.ts — MCP 真实 OAuth 框架的测试（2026-11-30）。
 *
 * 覆盖：PKCE challenge 生成（RFC 7636 附录 B 向量自检）、授权 URL 构造
 * （scope / client_id / redirect_uri / state 齐全且无 secret 参数）、
 * 回调解析（成功 / 服务方拒绝 / state 不匹配 / 缺参数）、
 * token 交换·刷新·撤销骨架未接线时明确报错（不静默成功）。
 *
 * 本文件不发起网络请求；crypto.subtle 由 harness 的 setup 文件保证
 * （jsdom 自身不提供 subtle，见 /tmp/delegated-mcp-oauth/setup-webcrypto.ts）。
 */
import { describe, expect, it } from 'vitest'
import {
  MARGUERITE_OAUTH_CALLBACK,
  MCP_SERVICE_ENDPOINTS,
  OAUTH_PROVIDER_CONFIGS,
  buildAuthorizationUrl,
  createOAuthSession,
  exchangeCodeForToken,
  generateCodeChallenge,
  generateCodeVerifier,
  parseOAuthCallback,
  refreshAccessToken,
  revokeToken,
  timingSafeEqualStrings,
} from './useMcpOAuth'
import type { OAuthProviderConfig } from './useMcpOAuth'

describe('PKCE：RFC 7636 附录 B 向量自检', () => {
  it('附录 B 的 verifier 生成附录 B 的 challenge', async () => {
    // RFC 7636 Appendix B：
    // code_verifier = dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk
    // code_challenge = E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM
    const challenge = await generateCodeChallenge(
      'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk',
    )
    expect(challenge).toBe('E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM')
  })

  it('生成的 verifier 是 43–128 字符的 base64url（无 + / =）', () => {
    const verifier = generateCodeVerifier()
    expect(verifier.length).toBeGreaterThanOrEqual(43)
    expect(verifier.length).toBeLessThanOrEqual(128)
    expect(verifier).not.toMatch(/[+/=]/)
    expect(generateCodeVerifier()).not.toBe(verifier)
  })

  it('同一 verifier 的 challenge 稳定，不同 verifier 的 challenge 不同', async () => {
    const verifier = generateCodeVerifier()
    expect(await generateCodeChallenge(verifier)).toBe(
      await generateCodeChallenge(verifier),
    )
    expect(await generateCodeChallenge(verifier)).not.toBe(
      await generateCodeChallenge(generateCodeVerifier()),
    )
  })
})

describe('授权 URL 构造', () => {
  // 注意：滴滴 / 麦当劳的 provider 配置里 authorize 端点仍是占位符，
  // buildAuthorizationUrl 对占位符会直接抛 OAUTH_NOT_WIRED（见下组测试）。
  // 因此 URL 形状的断言用一个测试专用的配置：端点是 RFC 2606 保留的
  // example.invalid（明确不是真实服务方地址），只验证构造器本身的行为。
  const testConfig: OAuthProviderConfig = {
    ...OAUTH_PROVIDER_CONFIGS.didi,
    authorizeEndpoint: 'https://auth.example.invalid/authorize',
    scopeMap: { 'read.estimate': 'estimate:read', 'read.orders': 'orders:read' },
    defaultPermissions: ['read.estimate', 'read.orders'],
  }

  it('占位符 authorize 端点直接报 OAUTH_NOT_WIRED，不编地址', async () => {
    const session = createOAuthSession('didi')
    await expect(
      buildAuthorizationUrl(OAUTH_PROVIDER_CONFIGS.didi, session),
    ).rejects.toThrow('OAUTH_NOT_WIRED')
  })

  it('必填参数齐全：response_type / client_id / redirect_uri / state / challenge / nonce', async () => {
    const session = createOAuthSession('didi')
    const url = new URL(await buildAuthorizationUrl(testConfig, session))
    expect(url.searchParams.get('response_type')).toBe('code')
    expect(url.searchParams.get('client_id')).toBe('__MARGUERITE_OAUTH_CLIENT_ID__')
    expect(url.searchParams.get('redirect_uri')).toBe(MARGUERITE_OAUTH_CALLBACK)
    expect(url.searchParams.get('state')).toBe(session.state)
    expect(url.searchParams.get('code_challenge_method')).toBe('S256')
    expect(url.searchParams.get('code_challenge')).toBe(
      await generateCodeChallenge(session.codeVerifier),
    )
    expect(url.searchParams.get('nonce')).toBe(session.nonce)
    expect(url.searchParams.get('scope')).toBe('estimate:read orders:read')
  })

  it('URL 里没有任何 secret / token / key 参数', async () => {
    const session = createOAuthSession('mcdonalds-cn')
    const raw = await buildAuthorizationUrl(
      { ...testConfig, serviceId: 'mcdonalds-cn' },
      session,
    )
    const url = new URL(raw)
    expect(url.searchParams.has('client_secret')).toBe(false)
    expect(url.searchParams.has('token')).toBe(false)
    expect(url.searchParams.has('key')).toBe(false)
    expect(raw).not.toContain('secret')
    expect(raw).not.toContain(session.codeVerifier)
  })

  it('滴滴 / 麦当劳的 scope 为空：无公开 scope 体系，不编造', async () => {
    for (const serviceId of ['didi', 'mcdonalds-cn'] as const) {
      const session = createOAuthSession(serviceId)
      const url = new URL(
        await buildAuthorizationUrl(
          { ...OAUTH_PROVIDER_CONFIGS[serviceId], authorizeEndpoint: 'https://auth.example.invalid/authorize' },
          session,
        ),
      )
      expect(url.searchParams.has('scope')).toBe(false)
    }
  })

  it('每次会话的 state / nonce / verifier 各不相同', () => {
    const a = createOAuthSession('didi')
    const b = createOAuthSession('didi')
    expect(a.state).not.toBe(b.state)
    expect(a.nonce).not.toBe(b.nonce)
    expect(a.codeVerifier).not.toBe(b.codeVerifier)
  })
})

describe('回调解析：先验 state，再处理 error / code', () => {
  function callback(_session: ReturnType<typeof createOAuthSession>, query: string): string {
    return `${MARGUERITE_OAUTH_CALLBACK}?${query}`
  }

  it('state 匹配 + code → code 结果', () => {
    const session = createOAuthSession('didi')
    const result = parseOAuthCallback(
      callback(session, `code=AUTH_CODE_X&state=${session.state}`),
      session,
    )
    expect(result).toEqual({ kind: 'code', code: 'AUTH_CODE_X', state: session.state })
  })

  it('state 匹配 + error=access_denied → error 结果（用户在服务方拒绝）', () => {
    const session = createOAuthSession('didi')
    const result = parseOAuthCallback(
      callback(
        session,
        `error=access_denied&error_description=denied&state=${session.state}`,
      ),
      session,
    )
    expect(result.kind).toBe('error')
    if (result.kind === 'error') expect(result.error).toBe('access_denied')
  })

  it('state 不匹配 → invalid（state_mismatch），即使带了 code 也丢弃', () => {
    const session = createOAuthSession('didi')
    const result = parseOAuthCallback(
      callback(session, 'code=AUTH_CODE_X&state=FORGED_STATE'),
      session,
    )
    expect(result).toEqual({ kind: 'invalid', reason: 'state_mismatch' })
  })

  it('state 不匹配的拒绝回调同样丢弃：伪造的拒绝写不成 denied', () => {
    const session = createOAuthSession('didi')
    const result = parseOAuthCallback(
      callback(session, 'error=access_denied&state=FORGED_STATE'),
      session,
    )
    expect(result).toEqual({ kind: 'invalid', reason: 'state_mismatch' })
  })

  it('缺 state / 缺 code / URL 不可解析 → invalid，不改状态', () => {
    const session = createOAuthSession('didi')
    expect(parseOAuthCallback(callback(session, 'code=AUTH_CODE_X'), session)).toEqual({
      kind: 'invalid',
      reason: 'missing_state',
    })
    expect(
      parseOAuthCallback(callback(session, `state=${session.state}`), session),
    ).toEqual({ kind: 'invalid', reason: 'missing_code' })
    expect(parseOAuthCallback('not a url at all', session).kind).toBe('invalid')
  })

  it('timingSafeEqualStrings：等长逐字节比对，长度不同直接 false', () => {
    expect(timingSafeEqualStrings('abc', 'abc')).toBe(true)
    expect(timingSafeEqualStrings('abc', 'abd')).toBe(false)
    expect(timingSafeEqualStrings('abc', 'abcd')).toBe(false)
    expect(timingSafeEqualStrings('', '')).toBe(true)
  })
})

describe('token 交换 / 刷新 / 撤销骨架：未接线时明确报错', () => {
  it('exchangeCodeForToken 抛 OAUTH_NOT_WIRED，不静默成功', async () => {
    const session = createOAuthSession('didi')
    await expect(
      exchangeCodeForToken(OAUTH_PROVIDER_CONFIGS.didi, session, 'CODE'),
    ).rejects.toThrow('OAUTH_NOT_WIRED')
  })

  it('refreshAccessToken 抛 OAUTH_NOT_WIRED', async () => {
    await expect(
      refreshAccessToken(OAUTH_PROVIDER_CONFIGS.didi, 'REFRESH'),
    ).rejects.toThrow('OAUTH_NOT_WIRED')
  })

  it('revokeToken 抛 OAUTH_NOT_WIRED', async () => {
    await expect(
      revokeToken(OAUTH_PROVIDER_CONFIGS.didi, 'TOKEN'),
    ).rejects.toThrow('OAUTH_NOT_WIRED')
  })
})

describe('已核实的 MCP 服务器地址（只写核实过的）', () => {
  it('滴滴生产 / 调试端点与官方文档一致', () => {
    expect(MCP_SERVICE_ENDPOINTS.didi.production).toBe(
      'https://mcp.didichuxing.com/mcp-servers',
    )
    expect(MCP_SERVICE_ENDPOINTS.didi.sandbox).toBe(
      'https://mcp.didichuxing.com/mcp-servers-sandbox',
    )
  })

  it('麦当劳服务器地址为官方地址；无独立沙箱端点，sandbox 与生产同地址', () => {
    expect(MCP_SERVICE_ENDPOINTS['mcdonalds-cn'].production).toBe('https://mcp.mcd.cn')
    expect(MCP_SERVICE_ENDPOINTS['mcdonalds-cn'].sandbox).toBe('https://mcp.mcd.cn')
  })

  it('两家 provider 的 OAuth 端点仍是占位符，未核实不进代码', () => {
    for (const serviceId of ['didi', 'mcdonalds-cn'] as const) {
      expect(OAUTH_PROVIDER_CONFIGS[serviceId].authorizeEndpoint).toBe(
        '__OAUTH_AUTHORIZE_ENDPOINT__',
      )
      expect(OAUTH_PROVIDER_CONFIGS[serviceId].tokenEndpoint).toBe(
        '__OAUTH_TOKEN_ENDPOINT__',
      )
      expect(OAUTH_PROVIDER_CONFIGS[serviceId].revocationEndpoint).toBeNull()
    }
  })
})
