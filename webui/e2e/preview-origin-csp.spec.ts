import { createServer } from 'node:http'
import { createServer as createSecureServer } from 'node:https'
import { once } from 'node:events'
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'

import { test, expect, type BrowserContext } from '@playwright/test'

/**
 * 显式解析一个「真能用」的 openssl。
 *
 * 为什么不能直接 `spawnSync('openssl', …)`：本机（及同类装了 Anaconda 的机器）PATH
 * 首位是 Win32 版 openssl，其编译期默认配置指向不存在的
 * `C:\Program Files\Common Files\ssl/openssl.cnf`，`openssl req` 直接报
 * `Can't open … for reading` —— 这是环境缺失，不是产品回归（2026-11-09 实测）。
 * Git for Windows 自带的 `usr/bin/openssl.exe` 有完整 mingw64 配置，因此按
 * 「Git 安装目录 → 常见安装位置 → PATH」顺序解析，并用一次真实的 `req` 探活确认可用。
 */
function gitOpensslCandidates(): string[] {
  const candidates: string[] = []
  const execPath = spawnSync('git', ['--exec-path'], { encoding: 'utf8' })
  if (execPath.status === 0 && execPath.stdout.trim()) {
    // <git-root>/mingw64/libexec/git-core → 上溯三级拿到 Git 根目录
    const gitRoot = join(execPath.stdout.trim(), '..', '..', '..')
    candidates.push(
      join(gitRoot, 'usr', 'bin', 'openssl.exe'),
      join(gitRoot, 'usr', 'bin', 'openssl'),
      join(gitRoot, 'mingw64', 'bin', 'openssl.exe'),
    )
  }
  candidates.push(
    'C:\\Program Files\\Git\\usr\\bin\\openssl.exe',
    'C:\\Program Files\\Git\\mingw64\\bin\\openssl.exe',
  )
  return candidates.filter((candidate) => existsSync(candidate))
}

function generateCert(openssl: string, keyPath: string, certificatePath: string) {
  return spawnSync(openssl, [
    'req',
    '-x509',
    '-newkey',
    'rsa:2048',
    '-sha256',
    '-nodes',
    '-keyout',
    keyPath,
    '-out',
    certificatePath,
    '-days',
    '1',
    '-subj',
    '/CN=127.0.0.1',
    '-addext',
    'subjectAltName=IP:127.0.0.1',
  ], { encoding: 'utf8' })
}

/** 返回第一个能真正签发证书的 openssl；全都不可用时返回失败原因。 */
function resolveUsableOpenssl(keyPath: string, certificatePath: string): {
  bin?: string
  reason?: string
} {
  const diagnostics: string[] = []
  for (const bin of [...gitOpensslCandidates(), 'openssl']) {
    const result = generateCert(bin, keyPath, certificatePath)
    if (result.status === 0) return { bin }
    diagnostics.push(`${bin}: ${(result.stderr || result.stdout || '').trim().split('\n')[0]}`)
  }
  return { reason: diagnostics.join(' | ') }
}

test('Control UI CSP admits the isolated localhost preview and cleanup transport', async ({
  browser,
  request,
}, testInfo) => {
  const controlResponse = await request.get('/control/')
  expect(controlResponse.ok()).toBe(true)
  const csp = controlResponse.headers()['content-security-policy'] || ''
  expect(csp).toContain('frame-src \'self\' blob: http://*.localhost:*')
  expect(csp).toContain('connect-src \'self\' ws: wss: http://*.localhost:*')

  const keyPath = testInfo.outputPath('loopback-preview-key.pem')
  const certificatePath = testInfo.outputPath('loopback-preview-cert.pem')
  // 探活会写临时证书；解析失败时把它们清掉，避免把半成品当证据留下。
  const probeDir = mkdtempSync(join(tmpdir(), 'openssl-probe-'))
  const usable = resolveUsableOpenssl(
    join(probeDir, 'key.pem'),
    join(probeDir, 'cert.pem'),
  )
  rmSync(probeDir, { recursive: true, force: true })
  // 环境缺失按 SKIP 处理（显式写明原因），绝不判 PASS：这条用例守的是 CSP 放行，
  // 拿不到自签证书时它根本没跑到被守护的断言。
  test.skip(!usable.bin, `openssl 不可用（PATH 与 Git 安装目录均无法签发证书）：${usable.reason}`)
  const certificate = generateCert(usable.bin!, keyPath, certificatePath)
  expect(certificate.status, certificate.stderr || certificate.stdout).toBe(0)

  const token = '0123456789abcdef0123456789abcdef'
  let documentRequests = 0
  let cleanupRequests = 0
  const previewServer = createServer((incoming, response) => {
    const expectedHostPrefix = `p-${token}.localhost:`
    if (!String(incoming.headers.host || '').startsWith(expectedHostPrefix)) {
      response.writeHead(404).end()
      return
    }
    if (incoming.url === '/.opensquilla/clear-site-data') {
      cleanupRequests += 1
      response.writeHead(204, {
        'Cache-Control': 'no-store',
        'Clear-Site-Data': '"cache", "cookies", "storage"',
      }).end()
      return
    }
    documentRequests += 1
    response.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
    }).end(
      '<!doctype html><script>parent.postMessage("opensquilla-preview-loaded","*")</script>',
    )
  })
  previewServer.listen(0, '127.0.0.1')
  await once(previewServer, 'listening')

  const secureControlServer = createSecureServer({
    key: readFileSync(keyPath),
    cert: readFileSync(certificatePath),
  }, (_incoming, response) => {
    response.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Content-Security-Policy': csp,
    }).end('<!doctype html><title>Preview CSP probe</title>')
  })
  secureControlServer.listen(0, '127.0.0.1')
  await once(secureControlServer, 'listening')

  // 断言一旦抛出，下面 try 里的 context.close() 就被跳过，浏览器与 secureControlServer
  // 之间的 TLS 长连接会让 close() 永远等不到 'close' 事件 —— 真实的断言失败被 60s
  // 超时吞掉（2026-11-18 闸门实例：输出目录只剩两张 pem，没有截图、没有原因）。
  // 因此 context 在 finally 里兜底关闭，服务器先 closeAllConnections 再等 close。
  let context: BrowserContext | undefined
  try {
    const address = previewServer.address()
    if (!address || typeof address === 'string') throw new Error('preview server has no TCP port')
    const previewOrigin = `http://p-${token}.localhost:${address.port}`
    const controlAddress = secureControlServer.address()
    if (!controlAddress || typeof controlAddress === 'string') {
      throw new Error('secure Control UI probe has no TCP port')
    }
    context = await browser.newContext({ ignoreHTTPSErrors: true })
    const page = await context.newPage()
    const browserDiagnostics: string[] = []
    page.on('console', message => browserDiagnostics.push(
      `console:${message.type()}:${message.text()}`,
    ))
    page.on('requestfailed', request => browserDiagnostics.push(
      `requestfailed:${request.url()}:${request.failure()?.errorText || 'unknown'}`,
    ))
    const secureControlUrl = `https://127.0.0.1:${controlAddress.port}/control/`
    await page.goto(secureControlUrl)
    await page.evaluate((url) => {
      ;(window as typeof window & { __opensquillaPreviewLoaded?: boolean })
        .__opensquillaPreviewLoaded = false
      window.addEventListener('message', (event) => {
        if (event.data === 'opensquilla-preview-loaded') {
          ;(window as typeof window & { __opensquillaPreviewLoaded?: boolean })
            .__opensquillaPreviewLoaded = true
        }
      })
      const frame = document.createElement('iframe')
      frame.src = `${url}/index.html`
      document.body.append(frame)
    }, previewOrigin)
    try {
      await page.waitForFunction(
        () => (window as typeof window & { __opensquillaPreviewLoaded?: boolean })
          .__opensquillaPreviewLoaded === true,
        undefined,
        { timeout: 10_000 },
      )
    } catch {
      throw new Error(
        `preview iframe did not load; requests=${documentRequests}; `
        + browserDiagnostics.join('\n'),
      )
    }
    expect(documentRequests).toBe(1)

    const cleanupReached = await page.evaluate(async (url) => {
      try {
        await fetch(`${url}/.opensquilla/clear-site-data`, {
          cache: 'no-store',
          mode: 'no-cors',
        })
        return true
      } catch {
        return false
      }
    }, previewOrigin)
    expect(cleanupReached).toBe(true)
    await expect.poll(() => cleanupRequests).toBe(1)
    await context.close()
  } finally {
    await context?.close().catch(() => {})
    const closing = [
      once(previewServer, 'close'),
      once(secureControlServer, 'close'),
    ]
    // keep-alive 连接只能先掐断再等 close，否则 finally 本身可能永久挂起。
    previewServer.closeAllConnections()
    secureControlServer.closeAllConnections()
    previewServer.close()
    secureControlServer.close()
    await Promise.all(closing)
  }
})
