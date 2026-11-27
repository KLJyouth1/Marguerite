/**
 * 桌面壳桥接：把 `window.MargueriteDesktop` 真正装上。
 *
 * # 背景（实机取证结论）
 *
 * `platform/capabilities.ts` 用 `window.MargueriteDesktop` 是否存在来判定
 * 「桌面端 / Web 端」。但全仓从来没有任何代码给它赋值 —— 类型声明在
 * `vite-env.d.ts`、测试里用 `setDesktopApi()` 注入，只有生产路径缺失。
 * 结果：**打包后的桌面应用一直跑在 web 平台分支**，所有 desktop-only 能力
 * （Runtime 设置、原生目录选择、桌面偏好等）全部降级或不可达。
 *
 * # 为什么在 WebUI 侧注入，而不是 Rust 初始化脚本
 *
 * Tauri 的 `initialization_script` 只有在「以代码创建窗口」时才方便挂载，而
 * 本项目主窗口来自 `tauri.conf.json`。改去 `on_page_load` 里 `eval` 会与
 * 前端模块求值竞争 —— `getPlatform()` 可能在脚本注入前就被调用。
 * 在 `main.ts` 第一行同步安装则没有竞态：任何组件 setup 之前桥已在位。
 *
 * # 诚实原则
 *
 * 只桥接**后端真实存在**的命令（`gui/src-tauri/src/lib.rs` 的 invoke_handler
 * 与已初始化的 `tauri-plugin-opener` / `tauri-plugin-dialog`）。
 * 没有对应命令的能力**不提供假实现**：`createDesktopPlatform()` 会按方法是否
 * 存在来收缩 capabilities，让 UI 走既有降级路径，而不是点了报 TypeError。
 */

import { restartDesktopSidecar } from '@/utils/desktopSidecar'
import type {
  AppVersionInfo,
  DesktopUpdateState,
  GatewayStatus,
  LicenseOrderResult,
  LicenseStatus,
  LicenseStoreSnapshot,
} from './types'

// ─────────────────────────── 桌面环境判据（唯一真源） ───────────────────────────
//
// 以前「是不是桌面壳」有两套判据：`utils/tauriBridge` 读 `window.__TAURI__`，
// `platform/capabilities` 读 `window.MargueriteDesktop`，两边各自解读形状。
// 现在只在下面 `detectDesktop()` 一处做特性检测（不做 UA 嗅探），
// `tauriBridge` / `capabilities` 的调用方经它间接取值。
//
// 兼容的注入形态：
//   · `window.__TAURI__.core.invoke`（Tauri 2 全局注入）
//   · `window.__TAURI__.invoke`（旧形状 / 精简注入）
//   · `window.MargueriteDesktop.invoke`（宿主自带的同名薄封装）
// 优先级固定为上述顺序：真壳 API 先于宿主封装，两种同时存在时行为可预期。

/** 桌面壳 invoke 的签名（与 Tauri 全局注入的 invoke 同形）。 */
export type DesktopInvoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

export type DesktopRuntime = 'tauri' | 'none'

export interface DesktopCapabilities {
  /** 有可调用的 invoke。 */
  invoke: boolean
  /** 有可订阅的事件 API（`event.listen`）。 */
  events: boolean
  /** 有窗口 API（`getByLabel` / `WebviewWindow` / `Window`）。 */
  windows: boolean
}

export interface DesktopDetection {
  available: boolean
  runtime: DesktopRuntime
  capabilities: DesktopCapabilities
}

interface DesktopEventApi {
  listen: (event: string, handler: (e: { payload: unknown }) => void) => Promise<() => void>
}

interface DesktopGlobals {
  tauri?: Record<string, unknown>
  bridge?: Record<string, unknown>
}

function desktopGlobals(): DesktopGlobals {
  if (typeof window === 'undefined') return {}
  const scope = window as unknown as Record<string, unknown>
  const rawTauri = (scope.__TAURI__ ?? scope.__TAURI_INTERNALS__) as Record<string, unknown> | undefined
  const rawBridge = scope.MargueriteDesktop as Record<string, unknown> | undefined
  return {
    tauri: rawTauri && typeof rawTauri === 'object' ? rawTauri : undefined,
    bridge: rawBridge && typeof rawBridge === 'object' ? rawBridge : undefined,
  }
}

/** 按固定优先级挑出 invoke；形状异常时如实返回 `undefined`。 */
function resolveDesktopInvoke(): DesktopInvoke | undefined {
  const { tauri, bridge } = desktopGlobals()
  try {
    if (tauri) {
      const core = tauri.core as Record<string, unknown> | undefined
      if (core && typeof core.invoke === 'function') {
        return (core.invoke as DesktopInvoke).bind(core)
      }
      if (typeof tauri.invoke === 'function') {
        return (tauri.invoke as DesktopInvoke).bind(tauri)
      }
    }
    if (bridge && typeof bridge.invoke === 'function') {
      return (bridge.invoke as DesktopInvoke).bind(bridge)
    }
  } catch (error) {
    // 全局对象形状异常 → 当作不可用，让调用方走既有降级分支。
    console.warn('[desktop] invoke 桥接对象形状异常，按不可用处理', error)
    return undefined
  }
  return undefined
}

function resolveDesktopEventApi(): DesktopEventApi | undefined {
  const { tauri } = desktopGlobals()
  if (!tauri) return undefined
  try {
    const core = tauri.core as Record<string, unknown> | undefined
    const candidates: unknown[] = [tauri.event, core?.event]
    for (const candidate of candidates) {
      if (candidate && typeof (candidate as { listen?: unknown }).listen === 'function') {
        return candidate as DesktopEventApi
      }
    }
  } catch (error) {
    console.warn('[desktop] event 桥接对象形状异常，按不可用处理', error)
    return undefined
  }
  return undefined
}

/** 取当前可用的 invoke（不在桌面壳里时返回 `undefined`）。 */
export function getDesktopInvoke(): DesktopInvoke | undefined {
  return resolveDesktopInvoke()
}

/**
 * 当前是否处于桌面壳，以及可用的原生能力位。
 *
 * `available` 也认「宿主注入了 `MargueriteDesktop` 但没给 invoke」的情形 ——
 * 那种环境里桌面能力仍然存在（只是不走 invoke），UI 不应误判成 Web。
 */
export function detectDesktop(): DesktopDetection {
  const { tauri, bridge } = desktopGlobals()
  const invoke = resolveDesktopInvoke()
  const available = Boolean(invoke || tauri || bridge)
  return {
    available,
    runtime: available ? 'tauri' : 'none',
    capabilities: {
      invoke: Boolean(invoke),
      events: resolveDesktopEventApi() !== undefined,
      windows: resolveWindowGetter() !== null,
    },
  }
}

/**
 * 转发一条桌面命令。没有可用 invoke 时抛固定错误（消息与既有桥内错误一致），
 * 调用方应先经 `detectDesktop()` / `getDesktopInvoke()` 判断而不是靠 catch 兜底。
 */
export function invokeDesktop(
  command: string,
  args?: Record<string, unknown>,
): Promise<unknown> {
  const invoke = getDesktopInvoke()
  if (!invoke) throw new Error('desktop bridge unavailable')
  // 无参数时不转发第二个 undefined：Tauri 的 invoke 签名是 (cmd, args?)，多传一个
  // undefined 会让「按参数断言」的调用方（单测、埋点包装）看到 (cmd, undefined)。
  return args === undefined ? invoke(command) : invoke(command, args)
}

/** 侧车状态 → UI 契约里的网关状态。语义一一对应，不做乐观映射。 */
const SIDECAR_STATE_TO_GATEWAY: Record<string, GatewayStatus['status']> = {
  running: 'ready',
  starting: 'starting',
  restarting: 'starting',
  stopping: 'stopped',
  stopped: 'stopped',
  failed: 'error',
  degraded: 'error',
}

const UNAVAILABLE_STATUS: GatewayStatus = {
  url: '',
  port: 0,
  owned: true,
  status: 'stopped',
  logPath: '',
}

interface SidecarStatusPayload {
  status?: string
  port?: number | null
  base_url?: string | null
}

interface GatewayHealth {
  status?: string
  version?: string
}

/**
 * 读网关自身的健康探针（同源，桌面壳里 origin 就是网关）。
 *
 * 为什么不能只信 `sidecar_status`：那条命令报告的是 **Python 侧车** 的状态，
 * 而本产品允许「Rust 引擎直接托管网关」（health.engine=rust）。实测安装版：
 * 网关健康、界面就是从 18790 加载的，而 `sidecar_status` 回 `idle`
 * （`AppState.py_sidecar` 为 None），Runtime 面板因此显示「无活动网关」。
 *
 * 判定口径：**能给这个页面提供服务的那个网关，才是活动网关** —— 用同源
 * `/api/health` 取证，比任何进程内状态都直接。
 */
async function readGatewayHealth(): Promise<GatewayHealth | null> {
  if (typeof fetch !== 'function') return null
  const controller = typeof AbortController === 'function' ? new AbortController() : null
  const timer = controller ? setTimeout(() => controller.abort(), 1500) : null
  try {
    const res = await fetch('/api/health', {
      cache: 'no-store',
      ...(controller ? { signal: controller.signal } : {}),
    })
    if (!res.ok) return null
    const body = (await res.json()) as GatewayHealth
    return body && body.status === 'ok' ? body : null
  } catch {
    return null
  } finally {
    if (timer) clearTimeout(timer)
  }
}

/** 当前网关的版本串（页面就是它提供的，因此这也是产品的运行版本）。 */
let lastKnownVersion = ''

// ───────────── 桌面更新状态（供设置页 / 顶栏指示器共用） ─────────────
//
// 壳里真实命令是 update_preflight / download_update / install_downloaded_update，
// 不是旧桥假设的 getUpdateState/checkForUpdates 那一套。这里在 WebUI 侧维护一份
// 与 `DesktopUpdateState` 同构的状态，让设置页不再显示「不可用」，也避免两个
// 更新入口各自说一套话。

const idleUpdateState = (): DesktopUpdateState => ({
  status: 'idle',
  currentVersion: '',
  latestVersion: null,
  progress: null,
  checkedAt: null,
  error: null,
  errorCode: null,
  snoozedUntil: null,
  canCheck: true,
  canNativeInstall: true,
  installMode: 'native',
  releaseUrl: null,
  source: null,
  fallbackUsed: false,
})

let bridgeUpdateState: DesktopUpdateState = idleUpdateState()
const updateListeners = new Set<(state: DesktopUpdateState) => void>()
let progressUnlisten: (() => void) | null = null

function emitUpdateState(): void {
  const snapshot = { ...bridgeUpdateState }
  for (const listener of updateListeners) listener(snapshot)
}

function patchUpdateState(patch: Partial<DesktopUpdateState>): DesktopUpdateState {
  bridgeUpdateState = { ...bridgeUpdateState, ...patch }
  emitUpdateState()
  return { ...bridgeUpdateState }
}

function classifyBridgeUpdateError(message: string): DesktopUpdateState['errorCode'] {
  const lower = message.toLowerCase()
  if (lower.includes('signature') || lower.includes('verify') || lower.includes('checksum')) {
    return 'integrity_failed'
  }
  if (lower.includes('denied') || lower.includes('permission') || lower.includes('os error 5')) {
    return 'install_failed'
  }
  if (lower.includes('timed out') || lower.includes('timeout')) return 'download_failed'
  if (lower.includes('network') || lower.includes('connect') || lower.includes('status: 404')) {
    return 'source_unreachable'
  }
  return 'download_failed'
}

function ensureProgressListener(): void {
  if (progressUnlisten) return
  if (typeof window === 'undefined') return
  const eventApi = resolveDesktopEventApi()
  if (!eventApi) return
  try {
    const unlistenPromise = eventApi.listen('update://download-progress', (event) => {
      const payload = event.payload as { chunk?: number; total?: number | null }
      if (typeof payload?.total !== 'number' || payload.total <= 0) return
      if (typeof payload.chunk !== 'number') return
      patchUpdateState({
        status: 'downloading',
        progress: Math.min(100, Math.round((payload.chunk / payload.total) * 100)),
      })
    })
    progressUnlisten = () => {
      void unlistenPromise
        .then((fn) => fn())
        .catch((error: unknown) => {
          console.warn('Desktop update progress listener cleanup failed', error)
        })
    }
    void unlistenPromise.catch((error: unknown) => {
      // ACL / shell registration can fail asynchronously. Keep the rejection
      // observable and allow the next subscription to retry instead of latching
      // a non-null progressUnlisten forever.
      progressUnlisten = null
      console.warn('Desktop update progress listener registration failed', error)
    })
  } catch (error) {
    progressUnlisten = null
    console.warn('Desktop update progress listener setup failed', error)
  }
}

async function bridgeGetUpdateState(): Promise<DesktopUpdateState> {
  const version = await readAppVersion()
  if (version && !bridgeUpdateState.currentVersion) {
    bridgeUpdateState = { ...bridgeUpdateState, currentVersion: version }
  }
  return { ...bridgeUpdateState }
}

async function bridgeCheckForUpdates(): Promise<DesktopUpdateState> {
  const invoke = getDesktopInvoke()
  if (!invoke) return bridgeGetUpdateState()
  const current = await readAppVersion()
  patchUpdateState({
    status: 'checking',
    currentVersion: current || bridgeUpdateState.currentVersion,
    error: null,
    errorCode: null,
    canCheck: true,
    canNativeInstall: true,
    installMode: 'native',
  })
  const raw = await invoke('check_for_updates') as {
    available?: boolean
    version?: string
    date?: string | null
    error?: string
  }
  if (raw?.available) {
    return patchUpdateState({
      status: 'available',
      latestVersion: raw.version || null,
      checkedAt: new Date().toISOString(),
      error: null,
      errorCode: null,
    })
  }
  if (raw?.error) {
    return patchUpdateState({
      status: 'error',
      error: raw.error,
      errorCode: classifyBridgeUpdateError(raw.error),
      checkedAt: new Date().toISOString(),
    })
  }
  return patchUpdateState({
    status: 'not-available',
    latestVersion: null,
    checkedAt: new Date().toISOString(),
    error: null,
    errorCode: null,
  })
}

async function bridgeDownloadUpdate(): Promise<DesktopUpdateState> {
  const invoke = getDesktopInvoke()
  if (!invoke) return bridgeGetUpdateState()
  ensureProgressListener()
  patchUpdateState({ status: 'downloading', progress: 0, error: null, errorCode: null })
  const result = await invoke('download_update') as {
    ok?: boolean
    version?: string
    path?: string
    bytes?: number
    code?: string
    error?: string
  }
  if (result?.ok) {
    return patchUpdateState({
      status: 'downloaded',
      latestVersion: result.version || bridgeUpdateState.latestVersion,
      progress: 100,
      error: null,
      errorCode: null,
    })
  }
  const message = result?.error || 'download failed'
  return patchUpdateState({
    status: 'error',
    error: message,
    errorCode: classifyBridgeUpdateError(message),
    progress: null,
  })
}

async function bridgeRelaunchToUpdate(): Promise<DesktopUpdateState> {
  const invoke = getDesktopInvoke()
  if (!invoke) return bridgeGetUpdateState()
  patchUpdateState({ status: 'applying', error: null, errorCode: null })
  const result = await invoke('install_downloaded_update') as {
    ok?: boolean
    code?: string
    error?: string
  }
  if (result?.ok) {
    // Windows 安装会直接退出；其他平台返回成功后必须真正重启，不能停留在
    // applying 让按钮看似完成却仍运行旧版本。
    await invoke('restart_app')
    return patchUpdateState({ status: 'applying', error: null, errorCode: null })
  }
  const message = result?.error || 'install failed'
  return patchUpdateState({
    status: 'error',
    error: message,
    errorCode: classifyBridgeUpdateError(message),
  })
}

async function bridgeDismissUpdate(): Promise<DesktopUpdateState> {
  return patchUpdateState({
    status: 'idle',
    error: null,
    errorCode: null,
    snoozedUntil: new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString(),
  })
}

async function readGatewayStatus(): Promise<GatewayStatus> {
  const invoke = getDesktopInvoke()
  if (!invoke) return { ...UNAVAILABLE_STATUS }
  try {
    // 三条信息互不依赖，并行取；日志目录/健康探针取不到时各自降级，
    // 而不是让整块状态读取失败。
    const [raw, logDir, health] = await Promise.all([
      invoke('sidecar_status') as Promise<SidecarStatusPayload | null>,
      (invoke('sidecar_log_dir') as Promise<unknown>).catch(() => ''),
      readGatewayHealth(),
    ])
    const port = Number(raw?.port ?? 0) || 0
    if (health) lastKnownVersion = String(health.version ?? '')
    return {
      // 网关在服务这个页面 ⇒ origin 就是它的真实地址与端口。
      url: health && typeof location !== 'undefined'
        ? location.origin
        : raw?.base_url || (port > 0 ? `http://127.0.0.1:${port}` : ''),
      port: health && typeof location !== 'undefined'
        ? Number(location.port) || 0
        : port,
      owned: true,
      status: health ? 'ready' : SIDECAR_STATE_TO_GATEWAY[String(raw?.status ?? '')] ?? 'stopped',
      // 与 `core/src/pyengine/sidecar.rs` 的 `sidecar_log_dir()` 同源：
      // 侧车的 stdout/stderr 落在该目录的 `sidecar-{port}.{out,err}.log`。
      logPath: typeof logDir === 'string' ? logDir : '',
    }
  } catch (error) {
    return {
      ...UNAVAILABLE_STATUS,
      status: 'error',
      error: error instanceof Error ? error.message : String(error),
    }
  }
}

/** 运行版本：优先用健康探针（同一进程的真实版本），退化为最近一次读到的值。 */
async function readAppVersion(): Promise<string | undefined> {
  const health = await readGatewayHealth()
  if (health?.version) lastKnownVersion = String(health.version)
  return lastKnownVersion || undefined
}

/**
 * 原生目录选择：走已初始化的 `tauri-plugin-dialog`。
 * 该插件命令在 v2 里的调用形状是 `plugin:dialog|open` + `{ options }`。
 */
async function chooseProjectDirectory(
  request?: { initialPath?: string },
): Promise<{ path: string } | null> {
  const invoke = getDesktopInvoke()
  if (!invoke) return null
  const picked = await invoke('plugin:dialog|open', {
    options: {
      directory: true,
      multiple: false,
      ...(request?.initialPath ? { defaultPath: request.initialPath } : {}),
    },
  })
  const path = typeof picked === 'string'
    ? picked
    : Array.isArray(picked) && typeof picked[0] === 'string' ? picked[0] : null
  return path ? { path } : null
}

/**
 * 多智能体桌面层的两个窗口（`agent-layer` / `agent-dock`）由 `tauri.conf.json`
 * 声明为 transparent + alwaysOnTop + visible:false，这里只做显隐透传。
 *
 * 为什么不走 invoke：壳里没有（也不该新增）Rust 命令；窗口已在配置里声明，
 * Tauri 的 window API 就是真实能力。取不到 API 时返回明确错误，不假装成功。
 */
interface TauriWindowHandle {
  show?: () => Promise<void>
  hide?: () => Promise<void>
  isVisible?: () => Promise<boolean>
  setIgnoreCursorEvents?: (value: boolean) => Promise<void>
}
interface TauriWindowModule {
  getByLabel?: (label: string) => Promise<TauriWindowHandle | null>
  WebviewWindow?: { getByLabel?: (label: string) => Promise<TauriWindowHandle | null> }
  Window?: { getByLabel?: (label: string) => Promise<TauriWindowHandle | null> }
}

function resolveWindowGetter(): ((label: string) => Promise<TauriWindowHandle | null>) | null {
  const tauri = desktopGlobals().tauri as
    | { window?: TauriWindowModule; webviewWindow?: TauriWindowModule }
    | undefined
  const candidates: TauriWindowModule[] = [tauri?.webviewWindow ?? {}, tauri?.window ?? {}]
  for (const mod of candidates) {
    if (typeof mod.WebviewWindow?.getByLabel === 'function') {
      return (label) => mod.WebviewWindow!.getByLabel!(label)
    }
    if (typeof mod.Window?.getByLabel === 'function') {
      return (label) => mod.Window!.getByLabel!(label)
    }
    if (typeof mod.getByLabel === 'function') {
      return (label) => mod.getByLabel!(label)
    }
  }
  return null
}

async function agentLayerWindows(): Promise<{ layer: TauriWindowHandle; dock: TauriWindowHandle } | { error: string }> {
  const getByLabel = resolveWindowGetter()
  if (!getByLabel) return { error: 'desktop-shell-required' }
  try {
    const [layer, dock] = await Promise.all([getByLabel('agent-layer'), getByLabel('agent-dock')])
    if (!layer || !dock) return { error: 'window-not-declared' }
    return { layer, dock }
  } catch (error) {
    console.warn('[F10] swallowed error at webui/src/platform/desktopBridge.ts:414', error)
    return { error: error instanceof Error ? error.message : String(error) }
  }
}

function buildBridge() {  return {
    // WebView 的 locale 就是宿主 OS 的 locale；壳里没有单独的命令。
    getOsLocale: async (): Promise<string | undefined> => navigator.language || undefined,
    getGatewayStatus: readGatewayStatus,
    // 版本来自同源健康探针（与网关同进程），供 Runtime 面板「当前版本」显示；
    // 壳本身没有 updater 命令，这里不伪造更新能力。
    getAppVersion: readAppVersion,
    getAppVersionInfo: async (): Promise<AppVersionInfo> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw { code: 'LICENSE_CHANNEL_UNAVAILABLE', message: 'Desktop bridge unavailable' }
      return await invoke('app_version_info') as AppVersionInfo
    },
    retryStartup: async () => {
      const result = await restartDesktopSidecar()
      return result.ok ? { ok: true } : { ok: false, error: result.error ?? result.reason }
    },
    chooseProjectDirectory,
    // 本壳自 2026-10-29 起启用 tauri-plugin-updater：桌面端更新由 UpdateDialog.vue
    // 接管（启动后自动检查 + 下载进度 + 重启引导）。这两个能力位必须返回 true，
    // 否则 UpdateBanner 会以为"壳不托管更新"而在桌面端再叠一层被动横幅。
    isAutoUpdateEnabled: async (): Promise<boolean> => true,
    isDesktopUpdateManaged: async (): Promise<boolean> => true,
    // 更新状态：设置页与顶栏指示器共用同一份桥内状态。
    // 壳里没有 getUpdateState 这类命令，这里用真实存在的
    // update_preflight / download_update / install_downloaded_update 组合出
    // 与 `DesktopUpdateState` 同构的结果，不伪造「已安装」。
    getUpdateState: bridgeGetUpdateState,
    checkForUpdates: bridgeCheckForUpdates,
    downloadUpdate: bridgeDownloadUpdate,
    relaunchToUpdate: bridgeRelaunchToUpdate,
    dismissUpdate: bridgeDismissUpdate,
    onUpdateState: (callback: (payload: unknown) => void) => {
      const listener = (state: DesktopUpdateState) => callback(state)
      updateListeners.add(listener)
      ensureProgressListener()
      return () => { updateListeners.delete(listener) }
    },
    // 桌面桌宠悬浮窗：壳里真实存在 pet_overlay_show/hide/toggle（lib.rs:587/633/643）。
    // 以前桥没暴露这三条命令，UI 也就无法打开悬浮窗 —— 用户只能从托盘菜单找，
    // 「桌宠不显示」的根因之一。这里只做透传，不伪造成功。
    petOverlayShow: async () => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('pet_overlay_show') as { created: boolean; visible?: boolean; label: string }
    },
    petOverlayHide: async () => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      await invoke('pet_overlay_hide')
    },
    petOverlayToggle: async () => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('pet_overlay_toggle') as { created: boolean; visible?: boolean; label: string }
    },
    // WebGL 上下文丢失后，WebView2 合成面会变不透明黑底；CSS 改不了原生控制器，
    // 只能由壳重设 DefaultBackgroundColor。失败如实抛给调用方，由调用方留日志。
    petOverlayResetBackground: async () => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      await invoke('pet_overlay_reset_background')
    },
    // 多智能体桌面可视化层：两个窗口已在 tauri.conf.json 声明（transparent +
    // alwaysOnTop + visible:false）。这里用真实的 window API 显隐，不新增 Rust
    // 命令；窗口缺失/壳不提供时返回明确错误，UI 如实展示。
    agentLayerSupported: () => resolveWindowGetter() !== null,
    agentLayerShow: async () => {
      const wins = await agentLayerWindows()
      if ('error' in wins) return { ok: false, error: wins.error }
      try {
        await wins.dock.show?.()
        await wins.layer.show?.()
        // 指针层必须点击穿透，否则整块屏幕的点击都会被它吃掉
        await wins.layer.setIgnoreCursorEvents?.(true)
        return { ok: true, visible: true }
      } catch (error) {
        console.warn('[F10] swallowed error at webui/src/platform/desktopBridge.ts:494', error)
        return { ok: false, error: error instanceof Error ? error.message : String(error) }
      }
    },
    agentLayerHide: async () => {
      const wins = await agentLayerWindows()
      if ('error' in wins) return { ok: false, error: wins.error }
      try {
        await wins.layer.hide?.()
        await wins.dock.hide?.()
        return { ok: true, visible: false }
      } catch (error) {
        console.warn('[F10] swallowed error at webui/src/platform/desktopBridge.ts:505', error)
        return { ok: false, error: error instanceof Error ? error.message : String(error) }
      }
    },
    agentLayerToggle: async () => {
      const wins = await agentLayerWindows()
      if ('error' in wins) return { ok: false, error: wins.error }
      try {
        const visible = await wins.dock.isVisible?.().catch(() => false)
        if (visible) {
          await wins.layer.hide?.()
          await wins.dock.hide?.()
          return { ok: true, visible: false }
        }
        await wins.dock.show?.()
        await wins.layer.show?.()
        await wins.layer.setIgnoreCursorEvents?.(true)
        return { ok: true, visible: true }
      } catch (error) {
        console.warn('[F10] swallowed error at webui/src/platform/desktopBridge.ts:523', error)
        return { ok: false, error: error instanceof Error ? error.message : String(error) }
      }
    },
    // 视频下载器：壳里真实存在 launch_downloader（lib.rs）。只在壳里转发；
    // 找不到时把 searched 数组原样带回，UI 展示真实搜索路径而不是「失败」两个字。
    launchDownloader: async (options?: { url?: string }) => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('launch_downloader', {
        url: options?.url ?? null,
      }) as {
        ok: boolean
        launched: boolean
        code?: string
        message?: string
        path?: string
        searched?: string[]
      }
    },
    licenseStatus: async (): Promise<LicenseStatus> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_status') as LicenseStatus
    },
    licenseDeviceStart: async () => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_device_start') as {
        deviceCode: string
        userCode: string
        verificationUri: string
        expiresIn: number
        interval: number
      }
    },
    licenseDevicePoll: async (deviceCode: string) => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_device_poll', { deviceCode }) as LicenseStatus | {
        state: 'pending'
        buildChannel: 'public' | 'internal'
        features: string[]
        supportCommercial: 'not_integrated'
      }
    },
    licenseActivate: async (payload: { email: string; password?: string; inviteCode?: string }): Promise<LicenseStatus> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_activate', payload) as LicenseStatus
    },
    licenseRefresh: async (): Promise<LicenseStatus> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_refresh') as LicenseStatus
    },
    licenseLogout: async (): Promise<LicenseStatus> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_logout') as LicenseStatus
    },
    licenseStore: async (): Promise<LicenseStoreSnapshot> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_store') as LicenseStoreSnapshot
    },
    licenseOrder: async (planCode: string, idempotencyKey: string): Promise<LicenseOrderResult> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_order', { planCode, idempotencyKey }) as LicenseOrderResult
    },
    licensePurchases: async (): Promise<unknown> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_purchases')
    },
    licenseAssetsList: async (): Promise<unknown> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_assets_list')
    },
    licenseAssetDownload: async (assetId: string): Promise<{ id: string; contentBase64: string }> => {
      const invoke = getDesktopInvoke()
      if (!invoke) throw new Error('desktop bridge unavailable')
      return await invoke('license_asset_download', { assetId }) as { id: string; contentBase64: string }
    },
  }
}

/**
 * 幂等安装。返回是否「此刻处于桌面桥可用状态」。
 * 已有桥（真壳或测试注入）时不覆盖。
 */
export function installDesktopBridge(): boolean {
  if (typeof window === 'undefined') return false
  const target = window as unknown as {
    MargueriteDesktop?: unknown
    __TAURI__?: unknown
    __TAURI_INTERNALS__?: unknown
  }
  if (target.MargueriteDesktop) return true
  if (!getDesktopInvoke()) return false
  target.MargueriteDesktop = buildBridge()
  return true
}
