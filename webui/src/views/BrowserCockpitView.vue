<template>
  <div class="control-stage cockpit-stage" :class="{ 'cockpit-stage--focus': focusMode }">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('cockpit.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('cockpit.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <!-- 与 TerminalView 同一款专注模式：工作面打开后，标题头是死垂直空间 -->
        <button
          class="btn btn--ghost"
          :aria-pressed="focusMode"
          :title="focusMode ? t('chrome.focusModeOff') : t('chrome.focusMode')"
          @click="focusMode = !focusMode"
        >
          <Icon :name="focusMode ? 'collapse' : 'expand'" :size="16" />
          <span>{{ focusMode ? t('chrome.focusModeOff') : t('chrome.focusMode') }}</span>
        </button>
        <button class="btn btn--ghost" :disabled="busy" @click="loadStatus">
          <Icon name="refresh" :size="16" /><span>{{ t('cockpit.detect') }}</span>
        </button>
        <button v-if="sessionId" class="btn btn--ghost" :disabled="busy" @click="closeSession">
          <Icon name="x" :size="16" /><span>{{ t('cockpit.closeSession') }}</span>
        </button>
      </div>
    </header>

    <section v-if="statusLoading && !status" class="cockpit-empty" role="status">{{ t('shared.loading') }}</section>
    <section v-else-if="error" class="cockpit-error">{{ error }}</section>
    <section v-else-if="status && !status.available" class="cockpit-error">{{ status.reason }}</section>
    <section v-else-if="!status" class="cockpit-error">
      <span>{{ t('cockpit.statusMissing') }}</span>
      <button class="btn btn--sm" type="button" @click="loadStatus">{{ t('cockpit.detect') }}</button>
    </section>

    <template v-if="status && status.available">
      <section class="cockpit-bar">
        <input v-model="url" class="cockpit-url" :placeholder="t('cockpit.urlPlaceholder')" @keyup.enter="openPage" />
        <button class="btn btn--primary" :disabled="busy || !sessionId" @click="navigate">{{ t('cockpit.navigate') }}</button>
        <button class="btn btn--ghost" :disabled="busy" @click="openPage">{{ t('cockpit.open') }}</button>
        <span class="cockpit-meta" v-if="title">{{ t('cockpit.pageTitle', { title }) }}</span>
      </section>
      <!-- 没有可推导的工作区地址时给出手动输入指引，而不是塞一个假域名 -->
      <p v-if="urlHintVisible && !url.trim()" class="cockpit-hint">{{ urlHintText }}</p>

      <div class="cockpit-layout">
        <section class="cockpit-view">
          <div v-if="!sessionId" class="cockpit-empty">{{ t('cockpit.emptyCdp') }}</div>
          <div v-else class="cockpit-shot-wrap" @click="onShotClick">
            <img v-if="screenshot" :src="screenshot" class="cockpit-shot" alt="screenshot" />
            <div v-else class="cockpit-empty">{{ t('cockpit.emptyShot') }}</div>
            <div v-if="screenshot" class="cockpit-shot-overlay">{{ t('cockpit.shotOverlay') }}</div>
          </div>
          <div class="cockpit-actions">
            <button class="btn btn--sm btn--ghost" :disabled="busy || !sessionId" @click="refreshShot">{{ t('cockpit.refreshShot') }}</button>
            <button class="btn btn--sm btn--ghost" :disabled="busy || !sessionId" @click="dumpDom">{{ t('cockpit.dumpDom') }}</button>
          </div>
          <pre v-if="domDump" class="cockpit-dom">{{ domDump }}</pre>
        </section>

        <aside class="cockpit-side">
          <section class="cockpit-panel">
            <div class="cockpit-panel__title">{{ t('cockpit.consoleTitle') }}</div>
            <textarea v-model="expression" class="cockpit-console" spellcheck="false" placeholder="document.title"></textarea>
            <button class="btn btn--sm btn--primary" :disabled="busy || !sessionId" @click="evaluate">{{ t('cockpit.run') }}</button>
            <pre v-if="consoleOut" class="cockpit-out">{{ consoleOut || t('cockpit.consoleEmpty') }}</pre>
          </section>
          <section class="cockpit-panel">
            <div class="cockpit-panel__title">{{ t('cockpit.a11yTitle') }}</div>
            <button class="btn btn--sm btn--ghost" :disabled="busy || !sessionId" @click="a11y">{{ t('cockpit.a11yRead') }}</button>
            <ul class="cockpit-a11y">
              <li v-for="n in a11yNodes" :key="n.id"><code>{{ n.role }}</code> — {{ n.name }}</li>
            </ul>
          </section>
        </aside>
      </div>

      <section class="cockpit-panel cockpit-network">
        <div class="cockpit-panel__title">{{ t('cockpit.networkTitle') }}</div>
        <div class="cockpit-network__bar">
          <button class="btn btn--sm btn--ghost" :disabled="busy || !sessionId" @click="captureNetwork">{{ t('cockpit.capture') }}</button>
          <button class="btn btn--sm btn--ghost" :disabled="busy || !sessionId" @click="clearNetwork">{{ t('cockpit.clear') }}</button>
          <span class="cockpit-network__meta">{{ t('cockpit.networkMeta', { n: networkRows.length }) }}</span>
        </div>
        <table v-if="networkRows.length" class="cockpit-network__table">
          <thead><tr><th>{{ t('cockpit.thResource') }}</th><th>{{ t('cockpit.thType') }}</th><th>{{ t('cockpit.thDuration') }}</th><th>{{ t('cockpit.thSize') }}</th></tr></thead>
          <tbody>
            <tr v-for="(n, i) in networkRows" :key="i">
              <td><code :title="n.name">{{ truncate(n.name) }}</code></td>
              <td>{{ n.type }}</td>
              <td>{{ n.duration }} ms</td>
              <td>{{ fmtSize(n.size) }}</td>
            </tr>
          </tbody>
        </table>
        <div v-else class="cockpit-network__empty">{{ t('cockpit.networkEmpty') }}</div>
      </section>

      <section class="cockpit-panel cockpit-iframe">
        <div class="cockpit-panel__title">{{ t('cockpit.iframeTitle') }}</div>
        <div class="cockpit-bar">
          <input v-model="iframeUrl" class="cockpit-url" :placeholder="t('cockpit.urlPlaceholder')" @keyup.enter="goIframe" />
          <button class="btn btn--primary" :disabled="busy || !iframeUrl.trim()" @click="goIframe">{{ t('cockpit.load') }}</button>
        </div>
        <div class="cockpit-iframe-wrap">
          <iframe v-if="iframeActive" :src="iframeActive" class="cockpit-iframe" title="iframe" sandbox="allow-scripts allow-same-origin allow-forms allow-popups" />
          <div v-else class="cockpit-empty">{{ t('cockpit.iframeEmpty') }}</div>
        </div>
        <p class="cockpit-iframe__note">{{ t('cockpit.iframeNote') }}</p>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

interface CockpitProps {
  /** 路由/父级直接给的目标网址（优先于工作区推导）。 */
  url?: string
  /** 父级已知的工作区根，用来生成 file:// 预览地址。 */
  workspacePath?: string
}
const props = withDefaults(defineProps<CockpitProps>(), { url: '', workspacePath: '' })

const rpc = useRpcStore()
const { t, locale } = useI18n()
/** 专注模式：隐藏标题头，给截图/面板让出垂直空间（视图内瞬态，不持久化）。 */
const focusMode = ref(false)

interface Status { available: boolean; reason?: string }
interface OpenResult { sessionId: string; title: string; url: string }
interface EvalResult { result?: string }
interface ShotResult { dataUrl: string }
interface A11yResult { nodes: Array<{ id: string; role: string; name: string }> }
interface WorkspaceStatus { bound?: boolean; root?: string }

const status = ref<Status | null>(null)
// 不再用 example.com 冒充默认页：能从路由/工作区推导就预填，否则留空并提示手动输入。
const url = ref('')
/** true = 没有可推导地址，展示「输入网址，或从当前工作区打开」。 */
const urlHintVisible = ref(false)
const urlHintText = computed(() => String(locale.value).startsWith('zh')
  ? '输入网址，或从当前工作区打开'
  : 'Enter a URL, or open it from the current workspace')
const sessionId = ref('')
const title = ref('')
const screenshot = ref('')
const expression = ref('document.title')
const consoleOut = ref('')
const domDump = ref('')
const a11yNodes = ref<Array<{ id: string; role: string; name: string }>>([])
interface NetworkEntry { name: string; duration: number; size: number; type: string }
const networkRows = ref<NetworkEntry[]>([])
const busy = ref(false)
const error = ref('')
/** 首次拉取浏览器状态：区分「还在读」与「读完了但没有状态」，避免首屏三栏全空。 */
const statusLoading = ref(true)

async function safe<T>(fn: () => Promise<T>): Promise<T | null> {
  try { return await fn() } catch (e) { error.value = e instanceof Error ? e.message : String(e); return null }
}

async function loadStatus() {
  // 冷加载竞态守卫：WS 仍处于 connecting 时先等连接就绪。否则 `safe()` 会把
  // `not connected (state: connecting)` 当成加载失败，直接渲染成红错误条。
  statusLoading.value = true
  error.value = ''
  try {
    if (!rpc.isConnected) await safe(() => rpc.waitForConnection(10_000))
    const s = await safe(() => rpc.call<Status>('browser.status', {}))
    if (s) status.value = s
  } finally {
    statusLoading.value = false
  }
}

async function openPage() {
  busy.value = true; error.value = ''
  try {
    const r = await safe(() => rpc.call<OpenResult>('browser.open', { url: url.value || 'about:blank' }))
    if (!r) return
    sessionId.value = r.sessionId
    title.value = r.title || ''
    url.value = r.url || url.value
    await refreshShot()
  } finally { busy.value = false }
}

async function navigate() {
  busy.value = true; error.value = ''
  try {
    const r = await safe(() => rpc.call<OpenResult>('browser.navigate', { sessionId: sessionId.value, url: url.value }))
    if (!r) return
    title.value = r.title || ''
    url.value = r.url || url.value
    await refreshShot()
  } finally { busy.value = false }
}

async function refreshShot() {
  busy.value = true; error.value = ''
  try {
    const r = await safe(() => rpc.call<ShotResult>('browser.screenshot', { sessionId: sessionId.value }))
    if (r) screenshot.value = r.dataUrl || ''
  } finally { busy.value = false }
}

async function evaluate() {
  busy.value = true; error.value = ''
  try {
    const r = await safe(() => rpc.call<EvalResult>('browser.evaluate', { sessionId: sessionId.value, expression: expression.value, awaitPromise: true }))
    consoleOut.value = r?.result ?? ''
  } finally { busy.value = false }
}

async function dumpDom() {
  busy.value = true; error.value = ''
  try {
    const r = await safe(() => rpc.call<EvalResult>('browser.evaluate', { sessionId: sessionId.value, expression: 'document.documentElement.outerHTML.slice(0, 6000)', awaitPromise: false }))
    domDump.value = String(r?.result ?? '').slice(0, 6000)
  } finally { busy.value = false }
}

async function a11y() {
  busy.value = true; error.value = ''
  try {
    const r = await safe(() => rpc.call<A11yResult>('browser.a11y', { sessionId: sessionId.value, max: 60 }))
    a11yNodes.value = r?.nodes ?? []
  } finally { busy.value = false }
}

async function onShotClick(e: MouseEvent) {
  if (!screenshot.value) return
  const img = e.target as HTMLImageElement
  const rect = img.getBoundingClientRect()
  const scale = img.naturalWidth > 0 ? img.naturalWidth / rect.width : 1
  const x = (e.clientX - rect.left) * scale
  const y = (e.clientY - rect.top) * scale
  busy.value = true; error.value = ''
  try {
    await rpc.call('browser.click', { sessionId: sessionId.value, x, y })
    await refreshShot()
  } catch (err) { error.value = err instanceof Error ? err.message : String(err) } finally { busy.value = false }
}

async function closeSession() {
  busy.value = true
  const result = await safe(() => rpc.call<{ ok?: boolean }>('browser.close', { sessionId: sessionId.value }))
  if (result?.ok) {
    sessionId.value = ''; screenshot.value = ''; consoleOut.value = ''; domDump.value = ''; a11yNodes.value = []
  }
  busy.value = false
}

const NETWORK_EXPR = 'JSON.stringify(performance.getEntriesByType("resource").slice(-100).map(function(e){return {name:e.name,duration:Math.round(e.duration),size:e.transferSize||e.encodedBodySize||0,type:e.initiatorType}}))'

function truncate(s: string): string {
  return s.length > 72 ? s.slice(0, 72) + "..." : s
}

function fmtSize(n: number): string {
  if (n <= 0) return "—"
  if (n < 1024) return n + " B"
  if (n < 1048576) return (n / 1024).toFixed(1) + " KB"
  return (n / 1048576).toFixed(2) + " MB"
}

async function captureNetwork(): Promise<void> {
  busy.value = true
  error.value = ''
  try {
    const r = await safe(() => rpc.call<EvalResult>('browser.evaluate', { sessionId: sessionId.value, expression: NETWORK_EXPR, awaitPromise: false }))
    if (r) {
      const raw = String(r.result ?? '')
      try {
        networkRows.value = JSON.parse(raw) as NetworkEntry[]
      } catch (e) {
        networkRows.value = []
        error.value = `网络记录解析失败：${e instanceof Error ? e.message : String(e)}`
      }
    }
  } finally { busy.value = false }
}

async function clearNetwork(): Promise<void> {
  try {
    await rpc.call('browser.evaluate', { sessionId: sessionId.value, expression: 'performance.clearResourceTimings()', awaitPromise: false })
    networkRows.value = []
  } catch (e) {
    error.value = `清空网络记录失败：${e instanceof Error ? e.message : String(e)}`
  }
}

// 内置浏览器（iframe 直载）
const iframeUrl = ref('')
const iframeActive = ref('')
function goIframe() {
  iframeActive.value = iframeUrl.value.trim()
}

/** 读路由 query（history 模式下与 router 的 route.query 同源）。 */
function queryValue(keys: string[]): string {
  if (typeof window === 'undefined') return ''
  try {
    const params = new URLSearchParams(window.location.search)
    for (const key of keys) {
      const value = params.get(key)?.trim()
      if (value) return value
    }
  } catch (error) {
    console.warn('[cockpit] 查询串解析失败，按未提供处理', error)
  }
  return ''
}

/** 工作区绝对路径 → file:// 预览地址；相对路径/空返回空串。 */
function fileUrlFromPath(path: string): string {
  const value = path.trim()
  if (!value) return ''
  if (/^file:\/\//i.test(value)) return value
  const isWindows = /^[A-Za-z]:[\\/]/.test(value)
  const isPosix = value.startsWith('/') && !value.startsWith('//')
  const isUnc = value.startsWith('\\\\') || value.startsWith('//')
  if (!isWindows && !isPosix && !isUnc) return ''
  const normalized = value.replace(/\\/g, '/')
  const prefix = isWindows ? '/' : ''
  return encodeURI(`file://${prefix}${normalized}`)
}

/**
 * 冷启动预填目标地址：显式 url → 本地 dev server → 工作区/项目根的 file:// 预览
 * （query 或 props 给路径，或按 sessionKey 查 workspace.status 的绑定根）。
 * 拿不到就留空，由模板给出手动输入提示。
 */
async function applyInitialUrl(): Promise<void> {
  const explicit = queryValue(['url', 'target']) || props.url.trim()
  const localServer = queryValue(['devServer', 'previewUrl', 'localUrl'])
  const fromWorkspace = fileUrlFromPath(
    queryValue(['workspace', 'projectPath', 'root']) || props.workspacePath,
  )
  let candidate = explicit || localServer || fromWorkspace
  if (!candidate) {
    const sessionKey = queryValue(['sessionKey', 'session'])
    if (sessionKey) {
      try {
        const res = await rpc.call<WorkspaceStatus>('workspace.status', { sessionKey })
        if (res?.bound === true && res.root) candidate = fileUrlFromPath(res.root)
      } catch (error) {
        console.warn('[cockpit] 无法从会话推导工作区路径，保留手动输入', error)
      }
    }
  }
  if (candidate) {
    url.value = candidate
    iframeUrl.value = candidate
    urlHintVisible.value = false
  } else {
    urlHintVisible.value = true
  }
}

onMounted(() => {
  void applyInitialUrl()
  void loadStatus()
})
</script>

<style scoped>
.cockpit-stage { padding: 24px 28px; max-width: 1340px; margin: 0 auto; }
.cockpit-stage--focus .control-stage__header { display: none; }
.cockpit-error { margin: var(--sp-3) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.cockpit-bar { display: flex; gap: var(--sp-2); align-items: center; margin-bottom: var(--sp-4); }
.cockpit-url { flex: 1; min-width: 0; padding: 9px 12px; border: 1px solid var(--hairline); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-size: var(--fs-xs); }
.cockpit-meta { font-size: var(--fs-xs); color: var(--text-dim); white-space: nowrap; }
.cockpit-hint { margin: -6px 0 14px; font-size: var(--fs-2xs); color: var(--text-dim); }
.cockpit-layout { display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(280px, 1fr); gap: var(--sp-4); }
.cockpit-view { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-3); }
.cockpit-shot-wrap { position: relative; margin-top: var(--sp-3); }
.cockpit-shot { width: 100%; border-radius: var(--radius-sm); border: 1px solid var(--hairline); cursor: crosshair; }
.cockpit-shot-overlay { position: absolute; left: 10px; bottom: 10px; padding: var(--sp-1) var(--sp-2); background: color-mix(in srgb, var(--bg) 70%, transparent); border-radius: 999px; font-size: var(--fs-2xs); color: var(--text-dim); pointer-events: none; }
.cockpit-actions { display: flex; gap: var(--sp-2); margin-top: var(--sp-3); }
/* 固定 260px 的 DOM 快照是拥挤感的主源之一：改随视口生长并夹住上下界 */
.cockpit-dom { margin-top: var(--sp-3); height: clamp(200px, 42vh, 560px); overflow: auto; padding: var(--sp-3); background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-sm); font-family: var(--font-mono); font-size: var(--fs-2xs); white-space: pre-wrap; }
.cockpit-side { display: flex; flex-direction: column; gap: var(--sp-4); }
.cockpit-panel { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-3); }
.cockpit-panel__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-2); }
.cockpit-console { width: 100%; min-height: clamp(90px, 15vh, 200px); padding: var(--sp-2); border: 1px solid var(--hairline); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-family: var(--font-mono); font-size: var(--fs-xs); }
.cockpit-out { margin-top: var(--sp-2); max-height: clamp(220px, 36vh, 520px); overflow: auto; padding: var(--sp-2); background: var(--bg); border: 1px solid var(--hairline); border-radius: var(--radius-sm); font-family: var(--font-mono); font-size: var(--fs-2xs); white-space: pre-wrap; }
.cockpit-a11y { margin: var(--sp-2) 0 0; padding: 0; list-style: none; font-size: var(--fs-xs); max-height: clamp(240px, 42vh, 560px); overflow: auto; }
.cockpit-a11y li { padding: var(--sp-1) 0; border-bottom: 1px solid var(--hairline); }
.cockpit-a11y code { color: var(--accent); }
.cockpit-empty { padding: 20px; text-align: center; color: var(--text-dim); font-size: var(--fs-xs); }
.cockpit-network { margin-top: var(--sp-4); }
.cockpit-iframe-wrap { margin-top: var(--sp-3); border: 1px solid var(--hairline); border-radius: var(--radius-sm); overflow: hidden; background: var(--bg); }
.cockpit-iframe { width: 100%; height: clamp(420px, 64vh, 960px); border: 0; display: block; }
.cockpit-iframe__note { margin: var(--sp-2) 0 0; font-size: var(--fs-2xs); color: var(--text-dim); }
.cockpit-network__bar { display: flex; align-items: center; gap: var(--sp-2); margin-bottom: var(--sp-2); }
.cockpit-network__meta { font-size: var(--fs-2xs); color: var(--text-dim); }
.cockpit-network__table { width: 100%; border-collapse: collapse; font-size: var(--fs-xs); }
.cockpit-network__table th, .cockpit-network__table td { text-align: left; padding: var(--sp-2) var(--sp-2); border-bottom: 1px solid var(--hairline); }
.cockpit-network__table th { color: var(--text-dim); font-weight: 600; }
.cockpit-network__table code { font-family: var(--font-mono); font-size: var(--fs-2xs); color: var(--accent); }
.cockpit-network__empty { padding: var(--sp-4); font-size: var(--fs-xs); color: var(--text-dim); }
</style>
