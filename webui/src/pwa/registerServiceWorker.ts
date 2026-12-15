// 移动端伴侣 PWA：service worker 的注册 / 注销。
//
// 只在**生产环境**注册：网关托管 `webui/dist` 时 `./sw.js` 一定存在；而 Vite dev
// 下模块 URL 不带 hash，service worker 会把 app shell 钉住，HMR 的改动看起来
// 像「改了没生效」。dev 反而主动注销残留注册（同一个 127.0.0.1 端口上跑过打包版
// 之后，浏览器里会留着旧的 SW）。
const SW_SCRIPT = 'sw.js'

/**
 * SW 脚本的绝对地址。
 *
 * 深链（如 `/control/settings/connection`）的 `document.baseURI` 是网关注入的
 * `<base href="/control/">`，所以相对解析在任意路由深度都落到 `/control/sw.js`；
 * scope 随之固定为 `/control/`，与页面 URL 的深度无关。
 */
export function serviceWorkerUrl(baseURI: string): string {
  return new URL(SW_SCRIPT, baseURI).href
}

export function isServiceWorkerSupported(): boolean {
  return typeof navigator !== 'undefined' && 'serviceWorker' in navigator
}

export function registerServiceWorker(): void {
  if (!import.meta.env.PROD || !isServiceWorkerSupported()) return
  const url = serviceWorkerUrl(document.baseURI)
  const register = () => {
    void navigator.serviceWorker.register(url).catch((error: unknown) => {
      // 注册失败不影响控制台本身：界面继续走网络，只是没有离线壳。
      console.warn('[pwa] service worker registration failed:', error)
    })
  }
  // 让首屏渲染与 RPC 握手先完成，再用空闲时间注册（不抢冷启动预算）。
  if (document.readyState === 'complete') register()
  else window.addEventListener('load', register, { once: true })
}

export function unregisterServiceWorkersInDev(): void {
  if (!import.meta.env.DEV || !isServiceWorkerSupported()) return
  void navigator.serviceWorker
    .getRegistrations()
    .then((registrations) => Promise.all(registrations.map((registration) => registration.unregister())))
    .catch(() => {})
}
