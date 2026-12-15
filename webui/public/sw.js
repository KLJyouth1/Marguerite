/* Marguerite 移动端伴侣 PWA — app shell service worker.
 *
 * 纪律（与 webui/src/pwa/registerServiceWorker.ts 成对阅读）：
 *   1. 只缓存 **app shell**：index.html、它引用的 hashed JS/CSS、图标、离线壳。
 *   2. 绝不缓存 RPC/WS/API 响应或任何敏感数据：
 *      - /api、/ws、/health* 一律**不拦截**（直接放行给浏览器）；
 *      - 非 GET、跨源、非静态 destination 的请求一律不拦截；
 *      - 网关会把 `data-ws-token` 注入首屏 HTML，落盘前先剥掉（见 sanitizeShell）。
 *   3. 只在生产环境注册（dev 注册会把 HMR 的旧壳钉住，制造"改了没生效"的假象）。
 *
 * 版本：改 CACHE_VERSION = 下次激活时清掉上一代 app shell；hashed 资源不会互相覆盖。
 */
const CACHE_PREFIX = 'mq-shell-'
const CACHE_VERSION = 'mq-shell-v1'

const SCOPE_URL = new URL(self.registration.scope)
const SHELL_URL = new URL('index.html', SCOPE_URL).href
const ROOT_URL = SCOPE_URL.href
const OFFLINE_URL = new URL('offline.html', SCOPE_URL).href
const SW_PATH = new URL(self.location.href).pathname

// 只缓存这些「静态资源」destination；其余（fetch/xhr/eventsource…）一概不碰。
const CACHEABLE_DESTINATIONS = new Set(['script', 'style', 'image', 'font', 'manifest'])
// 控制面：RPC、WS、健康探针永远不进 SW 缓存管道。
const CONTROL_PLANE_PREFIXES = ['/api', '/ws', '/health', '/healthz', '/ready', '/readyz']

function isControlPlane(pathname) {
  return CONTROL_PLANE_PREFIXES.some(
    (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`),
  )
}

function isCacheableResponse(response, href) {
  if (!response || !response.ok || response.status !== 200) return false
  if (response.type !== 'basic') return false
  const cacheControl = (response.headers.get('cache-control') || '').toLowerCase()
  if (cacheControl.includes('no-store') || cacheControl.includes('private')) return false
  const contentType = (response.headers.get('content-type') || '').toLowerCase()
  // 清单必须缓存，而 Rust 网关的 MIME 表里没有 .webmanifest（落到 octet-stream），
  // 所以按文件名放行 —— 它只是一份公开的 JSON 元数据，不含凭据。
  if (href && new URL(href).pathname.endsWith('manifest.webmanifest')) return true
  return (
    contentType.startsWith('text/css') ||
    contentType.startsWith('text/javascript') ||
    contentType.startsWith('application/javascript') ||
    contentType.startsWith('image/') ||
    contentType.startsWith('font/') ||
    contentType.startsWith('application/font') ||
    contentType.includes('manifest')
  )
}

/* 网关把 WS token 注入首屏 HTML（`data-ws-token="…"`）。缓存是**磁盘上的持久副本**，
 * 所以落盘前必须剥掉 —— app shell 只需要结构，不需要凭据；离线时也没有可连的网关。
 * 在线导航永远是 network-first，拿到的仍是带 token 的实时文档。 */
function sanitizeShell(html) {
  return html.replace(/\sdata-ws-token="[^"]*"/g, '')
}

/* 从 index.html 里收集同源、位于本 scope 下的静态引用（hashed JS/CSS/图标/manifest）。 */
function appShellUrlsFrom(html) {
  const urls = new Set()
  const reference = /\b(?:src|href)="([^"]+)"/g
  for (const match of html.matchAll(reference)) {
    const value = match[1]
    if (!value || value.startsWith('data:') || value.startsWith('#')) continue
    if (value.startsWith('http://') || value.startsWith('https://') || value.startsWith('//')) continue
    let url
    try {
      url = new URL(value, SCOPE_URL)
    } catch {
      continue
    }
    if (url.origin !== self.location.origin) continue
    if (!url.pathname.startsWith(SCOPE_URL.pathname)) continue
    if (url.pathname === SCOPE_URL.pathname || url.pathname.endsWith('/index.html')) continue
    urls.add(url.href)
  }
  return [...urls]
}

async function precacheShell() {
  const cache = await caches.open(CACHE_VERSION)
  const response = await fetch(new Request(SHELL_URL, { cache: 'reload' }))
  const contentType = response.headers.get('content-type') || ''
  // 网关的 SPA 回退在产物缺失时会拿 HTML 冒充任意路径；这里再确认一次类型，
  // 避免把错误页当成 app shell 钉进缓存。
  if (!response.ok || !contentType.includes('text/html')) {
    throw new Error(`app shell unavailable (${response.status} ${contentType})`)
  }
  const html = sanitizeShell(await response.text())

  await cache.put(SHELL_URL, new Response(html, { headers: { 'content-type': 'text/html; charset=utf-8' } }))
  await cache.put(ROOT_URL, new Response(html, { headers: { 'content-type': 'text/html; charset=utf-8' } }))

  const assets = [...appShellUrlsFrom(html), OFFLINE_URL]
  await Promise.all(
    assets.map(async (url) => {
      try {
        const asset = await fetch(new Request(url, { cache: 'reload' }))
        if (isCacheableResponse(asset, url) || url === OFFLINE_URL) await cache.put(url, asset)
      } catch {
        /* 单个资源失败不能拖垮整个 install：缺的那个走运行时缓存 */
      }
    }),
  )
}

self.addEventListener('install', (event) => {
  event.waitUntil(
    precacheShell()
      .then(() => self.skipWaiting())
      .catch(() => {
        /* 预热失败（例如网关刚好重启）不阻塞注册：导航仍走 network-first，
           下一次 successful navigation 会把 shell 补进缓存（见 navigationHandler）。 */
        return self.skipWaiting()
      }),
  )
})

self.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      const names = await caches.keys()
      await Promise.all(
        names
          .filter((name) => name.startsWith(CACHE_PREFIX) && name !== CACHE_VERSION)
          .map((name) => caches.delete(name)),
      )
      await self.clients.claim()
    })(),
  )
})

async function navigationHandler(request) {
  try {
    const response = await fetch(request)
    const contentType = (response.headers.get('content-type') || '').toLowerCase()
    if (response.ok && contentType.includes('text/html')) {
      // 只刷新 shell 本身；深链的 HTML 与逐路由副本没有价值，不进缓存。
      const url = new URL(request.url)
      if (url.pathname === SCOPE_URL.pathname || url.pathname === new URL(SHELL_URL).pathname) {
        const cache = await caches.open(CACHE_VERSION)
        const html = sanitizeShell(await response.clone().text())
        const shell = new Response(html, {
          headers: { 'content-type': 'text/html; charset=utf-8' },
        })
        await cache.put(SHELL_URL, shell.clone())
        await cache.put(ROOT_URL, shell)
      }
    }
    return response
  } catch {
    const cached = (await caches.match(SHELL_URL)) || (await caches.match(ROOT_URL))
    if (cached) return cached
    const offline = await caches.match(OFFLINE_URL)
    if (offline) return offline
    // 连离线壳都没有：仍然给一个可读的响应，绝不让浏览器显示网络错误白屏。
    return new Response(
      '<!doctype html><meta charset="utf-8"><title>Marguerite · offline</title>' +
        '<body style="font-family:system-ui,sans-serif;background:#07080B;color:#F4F6FA;padding:24px">' +
        '<h1>离线 · Offline</h1><p>没有网络，也没有可用的本地缓存。请恢复连接后重新加载。</p>' +
        '<p>No network and no cached shell. Reconnect and reload.</p></body>',
      { status: 503, headers: { 'content-type': 'text/html; charset=utf-8' } },
    )
  }
}

async function assetHandler(request) {
  const cached = await caches.match(request, { cacheName: CACHE_VERSION })
  if (cached) {
    // 命中即返回；后台再取一次，让下一次访问拿到新一代 hashed 资源。
    void fetch(request)
      .then(async (response) => {
        if (!isCacheableResponse(response, request.url)) return
        const cache = await caches.open(CACHE_VERSION)
        await cache.put(request, response)
      })
      .catch(() => {})
    return cached
  }
  try {
    const response = await fetch(request)
    if (isCacheableResponse(response, request.url)) {
      const cache = await caches.open(CACHE_VERSION)
      await cache.put(request, response.clone())
    }
    return response
  } catch {
    return new Response('', { status: 504, statusText: 'Offline' })
  }
}

self.addEventListener('fetch', (event) => {
  const request = event.request
  if (request.method !== 'GET') return

  const url = new URL(request.url)
  if (url.origin !== self.location.origin) return
  if (isControlPlane(url.pathname)) return
  if (url.pathname === SW_PATH) return

  if (request.mode === 'navigate') {
    event.respondWith(navigationHandler(request))
    return
  }
  if (!CACHEABLE_DESTINATIONS.has(request.destination)) return
  event.respondWith(assetHandler(request))
})
