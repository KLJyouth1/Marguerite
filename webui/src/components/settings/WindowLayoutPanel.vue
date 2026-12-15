<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

/**
 * 多屏布局（桌面窗口编排）设置面板。
 *
 * 接线 core 网关的五个真实 RPC（实现见 `core/src/gateway/window_host.rs`，此处逐字段对齐）：
 * - `window.monitors` 无参 → `{ok, monitors:[{index,name,primary,position,size,scaleFactor,workArea}], count}`
 * - `window.list`     无参 → `{ok, windows:[{label,title,route,visible,alwaysOnTop,monitor,position,size}], count}`
 * - `window.open`     `{view, label?, monitor?, rect?}` → `{ok, opened:{created,label,view,monitor}, verified, monitor, windowCount}`
 * - `window.place`    `{label, monitor, rect?}` → `{ok, label, monitor, verified, windowCount}`
 * - `window.close`    `{label}` → `{ok, label, existed, windowCount}`
 *
 * 语义纪律（来自 core，不在前端重造）：
 * - 没有桌面宿主（CLI / TUI / 纯网关）时五个方法一律 `UNAVAILABLE`，面板如实显示
 *   「当前环境没有桌面宿主」，不画一块假的第二屏。
 * - `created:false` = 窗口本来就在（已聚焦），不是失败；`existed:false` = 本来就不在，
 *   不报「已关闭」。
 * - 动作成功路径带写后回读：core 回的不是「调用没报错」，而是宿主窗口表的实况；
 *   回读不过关时 core 回 `INTERNAL`，面板照实显示失败。
 * - 编排面只管 `view-*` 视图窗口与主窗口；悬浮球 / 浮窗 / 桌宠 / 智能体层的位置由
 *   它们自己的布局逻辑决定，这里不给入口。
 */

type PanelState = 'loading' | 'unsupported' | 'no-host' | 'error' | 'ready'

interface MonitorRow {
  index: number
  name: string
  primary: boolean
  width: number
  height: number
  scaleFactor: number
  workWidth: number
  workHeight: number
}

interface WindowRow {
  label: string
  title: string
  route: string
  visible: boolean
  alwaysOnTop: boolean
  monitor: number | null
  width: number | null
  height: number | null
}

interface MonitorsResponse {
  ok?: boolean
  monitors?: unknown
  count?: unknown
}

interface WindowsResponse {
  ok?: boolean
  windows?: unknown
  count?: unknown
}

interface OpenResponse {
  ok?: boolean
  opened?: { created?: unknown; label?: unknown; view?: unknown; monitor?: unknown }
  verified?: unknown
  monitor?: unknown
  windowCount?: unknown
}

interface PlaceResponse {
  ok?: boolean
  label?: unknown
  monitor?: unknown
  verified?: unknown
  windowCount?: unknown
}

interface CloseResponse {
  ok?: boolean
  label?: unknown
  existed?: unknown
  windowCount?: unknown
}

/** 可开成窗口的控制台视图：都是真实存在的路由（`webui/src/router/sharedRoutes.ts`）。 */
const VIEW_OPTIONS = [
  { path: '/sessions', labelKey: 'settings.windowLayout.viewSessions' },
  { path: '/task', labelKey: 'settings.windowLayout.viewTask' },
  { path: '/artifacts', labelKey: 'settings.windowLayout.viewArtifacts' },
  { path: '/chat', labelKey: 'settings.windowLayout.viewChat' },
  { path: '/overview', labelKey: 'settings.windowLayout.viewOverview' },
  { path: '/deck', labelKey: 'settings.windowLayout.viewDeck' },
] as const

const { t } = useI18n()
const rpc = useRpcStore()

const panelState = ref<PanelState>('loading')
const monitors = ref<MonitorRow[]>([])
const windows = ref<WindowRow[]>([])
const loadError = ref('')
const actionStatus = ref('')
const actionError = ref('')
/** 当前在途动作：`open` / `place:<label>` / `close:<label>`；空串 = 空闲。 */
const busy = ref('')

const openView = ref<string>(VIEW_OPTIONS[0].path)
/** 目标屏；空串 = 不指定（主屏工作区）。 */
const openMonitor = ref('')
const placeTargets = ref<Record<string, string>>({})

const canOpen = computed(() => rpc.supportsMethod('window.open'))
const canPlace = computed(() => rpc.supportsMethod('window.place'))
const canClose = computed(() => rpc.supportsMethod('window.close'))

function rpcErrorCode(error: unknown): string {
  return typeof (error as { code?: unknown } | undefined)?.code === 'string'
    ? (error as { code: string }).code
    : ''
}

/** 旧网关 / 未注册方法：方法表门控之外的兜底（与网关源码一致）。 */
function isMethodMissing(error: unknown): boolean {
  const code = rpcErrorCode(error)
  if (code === 'METHOD_NOT_FOUND' || code === 'NOT_IMPLEMENTED') return true
  const message = error instanceof Error ? error.message : String(error ?? '')
  return /method not found|unknown method|not registered/i.test(message)
}

/** 没有桌面宿主：core 如实回 UNAVAILABLE（不是失败重试能解决的）。 */
function isHostUnavailable(error: unknown): boolean {
  return rpcErrorCode(error) === 'UNAVAILABLE'
}

function errorDetail(error: unknown): string {
  const code = rpcErrorCode(error)
  const message = error instanceof Error ? error.message : String(error ?? '')
  return code
    ? `${message || code} ${t('settings.windowLayout.errorCodeSuffix', { code })}`
    : (message || t('settings.windowLayout.loadFailedTitle'))
}

function finiteNumber(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function textOf(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function sizeOf(value: unknown): { width: number; height: number } {
  const row = (value && typeof value === 'object' ? value : {}) as Record<string, unknown>
  return {
    width: finiteNumber(row.width) ?? 0,
    height: finiteNumber(row.height) ?? 0,
  }
}

function normalizeMonitor(value: unknown): MonitorRow | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const row = value as Record<string, unknown>
  const index = finiteNumber(row.index)
  if (index === null) return null
  const size = sizeOf(row.size)
  const workArea = sizeOf(row.workArea)
  return {
    index,
    name: textOf(row.name),
    primary: row.primary === true,
    width: size.width,
    height: size.height,
    scaleFactor: finiteNumber(row.scaleFactor) ?? 1,
    workWidth: workArea.width,
    workHeight: workArea.height,
  }
}

function normalizeWindow(value: unknown): WindowRow | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const row = value as Record<string, unknown>
  const label = textOf(row.label)
  if (!label) return null
  const size = sizeOf(row.size)
  return {
    label,
    title: textOf(row.title),
    route: textOf(row.route),
    visible: row.visible === true,
    alwaysOnTop: row.alwaysOnTop === true,
    monitor: finiteNumber(row.monitor),
    width: size.width > 0 ? size.width : null,
    height: size.height > 0 ? size.height : null,
  }
}

function monitorLabel(monitor: MonitorRow): string {
  const name = monitor.name || t('settings.windowLayout.monitorFallback', { index: monitor.index })
  return `${name} · ${monitor.width}×${monitor.height}`
}

function isViewWindow(label: string): boolean {
  return label.startsWith('view-')
}

function isPlaceable(label: string): boolean {
  return isViewWindow(label) || label === 'main'
}

function placeTargetFor(row: WindowRow): string {
  const draft = placeTargets.value[row.label]
  if (draft !== undefined) return draft
  if (row.monitor !== null) return String(row.monitor)
  return monitors.value.length > 0 ? String(monitors.value[0].index) : ''
}

function onPlaceTargetChange(label: string, event: Event): void {
  const value = (event.target as HTMLSelectElement).value
  placeTargets.value = { ...placeTargets.value, [label]: value }
}

async function fetchSnapshot(): Promise<{ monitorRes: MonitorsResponse; windowRes: WindowsResponse }> {
  const [monitorRes, windowRes] = await Promise.all([
    rpc.call<MonitorsResponse>('window.monitors', {}),
    rpc.call<WindowsResponse>('window.list', {}),
  ])
  return { monitorRes, windowRes }
}

function applySnapshot(monitorRes: MonitorsResponse, windowRes: WindowsResponse): void {
  const rawMonitors = Array.isArray(monitorRes?.monitors) ? monitorRes.monitors : []
  monitors.value = rawMonitors
    .map(normalizeMonitor)
    .filter((monitor): monitor is MonitorRow => monitor !== null)
  const rawWindows = Array.isArray(windowRes?.windows) ? windowRes.windows : []
  windows.value = rawWindows
    .map(normalizeWindow)
    .filter((window): window is WindowRow => window !== null)
}

async function load(): Promise<void> {
  panelState.value = 'loading'
  loadError.value = ''
  try {
    await rpc.waitForConnection()
    // 方法表里就没有（旧网关握手）→ 直接诚实降级，不发注定失败的调用。
    if (!rpc.supportsMethod('window.monitors') || !rpc.supportsMethod('window.list')) {
      panelState.value = 'unsupported'
      return
    }
    const { monitorRes, windowRes } = await fetchSnapshot()
    applySnapshot(monitorRes, windowRes)
    panelState.value = 'ready'
  } catch (error) {
    if (isMethodMissing(error)) {
      panelState.value = 'unsupported'
      return
    }
    if (isHostUnavailable(error)) {
      panelState.value = 'no-host'
      return
    }
    loadError.value = errorDetail(error)
    panelState.value = 'error'
  }
}

/** 动作后的静默刷新：失败不打断结果展示，保留旧视图（不谎报新状态）。 */
async function quietReload(): Promise<void> {
  try {
    const { monitorRes, windowRes } = await fetchSnapshot()
    applySnapshot(monitorRes, windowRes)
  } catch (error) {
    console.warn('[window-layout] quiet reload failed; window list stays stale', error)
  }
}

/** 把动作失败归类到面板状态；返回 true 表示已归类，调用方不再写内联错误。
 *  调用方在 catch 块内显式写内联错误赋值，使「失败一定会被呈现」在该块内可被机械核验。 */
function handleActionError(error: unknown): boolean {
  if (isMethodMissing(error)) {
    panelState.value = 'unsupported'
    return true
  }
  if (isHostUnavailable(error)) {
    panelState.value = 'no-host'
    return true
  }
  return false
}

async function openWindow(): Promise<void> {
  if (busy.value) return
  busy.value = 'open'
  actionStatus.value = ''
  actionError.value = ''
  try {
    const params: Record<string, unknown> = { view: openView.value }
    if (openMonitor.value !== '') params.monitor = Number(openMonitor.value)
    const response = await rpc.call<OpenResponse>('window.open', params)
    const label = textOf(response?.opened?.label)
    actionStatus.value = response?.opened?.created === true
      ? t('settings.windowLayout.openCreated', { label })
      : t('settings.windowLayout.openReused', { label })
    await quietReload()
  } catch (error) {
    if (!handleActionError(error)) actionError.value = errorDetail(error)
  } finally {
    busy.value = ''
  }
}

async function placeWindow(row: WindowRow): Promise<void> {
  if (busy.value) return
  const target = placeTargetFor(row)
  if (target === '') {
    actionError.value = t('settings.windowLayout.noMonitorToPlace')
    return
  }
  busy.value = `place:${row.label}`
  actionStatus.value = ''
  actionError.value = ''
  try {
    const response = await rpc.call<PlaceResponse>('window.place', {
      label: row.label,
      monitor: Number(target),
    })
    actionStatus.value = t('settings.windowLayout.placeDone', {
      label: textOf(response?.label) || row.label,
      index: finiteNumber(response?.monitor) ?? Number(target),
    })
    await quietReload()
  } catch (error) {
    if (!handleActionError(error)) actionError.value = errorDetail(error)
  } finally {
    busy.value = ''
  }
}

async function closeWindow(row: WindowRow): Promise<void> {
  if (busy.value) return
  busy.value = `close:${row.label}`
  actionStatus.value = ''
  actionError.value = ''
  try {
    const response = await rpc.call<CloseResponse>('window.close', { label: row.label })
    actionStatus.value = response?.existed === true
      ? t('settings.windowLayout.closeDone', { label: row.label })
      : t('settings.windowLayout.closeNoop', { label: row.label })
    await quietReload()
  } catch (error) {
    if (!handleActionError(error)) actionError.value = errorDetail(error)
  } finally {
    busy.value = ''
  }
}

onMounted(() => {
  void load()
})
</script>

<template>
  <section class="control-section window-layout" :aria-busy="Boolean(busy)">
    <div class="control-section__head window-layout__head">
      <div>
        <h3 class="control-section__title" data-testid="window-layout-title">
          {{ t('settings.windowLayout.title') }}
        </h3>
        <p class="control-section__desc">{{ t('settings.windowLayout.desc') }}</p>
      </div>
      <button
        type="button"
        class="btn btn--ghost"
        :disabled="panelState === 'loading' || Boolean(busy)"
        data-testid="window-layout-refresh"
        @click="load"
      >
        <Icon name="refresh" :size="15" aria-hidden="true" />
        {{ t('settings.windowLayout.refresh') }}
      </button>
    </div>

    <div
      v-if="panelState === 'unsupported'"
      class="window-layout__state is-degraded"
      role="status"
      data-testid="window-layout-unsupported"
    >
      <strong>{{ t('settings.windowLayout.unsupportedTitle') }}</strong>
      <p>{{ t('settings.windowLayout.unsupportedDesc') }}</p>
    </div>

    <div
      v-else-if="panelState === 'no-host'"
      class="window-layout__state is-degraded"
      role="status"
      data-testid="window-layout-no-host"
    >
      <strong>{{ t('settings.windowLayout.noHostTitle') }}</strong>
      <p>{{ t('settings.windowLayout.noHostDesc') }}</p>
    </div>

    <div
      v-else-if="panelState === 'loading'"
      class="window-layout__state"
      role="status"
      data-testid="window-layout-loading"
    >
      {{ t('settings.windowLayout.loading') }}
    </div>

    <div
      v-else-if="panelState === 'error'"
      class="window-layout__state"
      role="alert"
      data-testid="window-layout-error"
    >
      <strong>{{ t('settings.windowLayout.loadFailedTitle') }}</strong>
      <p v-if="loadError">{{ loadError }}</p>
      <button type="button" class="btn" @click="load">
        {{ t('settings.windowLayout.retry') }}
      </button>
    </div>

    <template v-else>
      <div class="window-layout__block">
        <h4 class="window-layout__subhead">
          {{ t('settings.windowLayout.monitorsTitle', { count: monitors.length }) }}
        </h4>
        <ul class="window-layout__list">
          <li
            v-for="monitor in monitors"
            :key="monitor.index"
            class="window-layout__monitor"
            :data-testid="`window-layout-monitor-${monitor.index}`"
          >
            <div class="window-layout__monitor-main">
              <strong>{{ monitor.name || t('settings.windowLayout.monitorFallback', { index: monitor.index }) }}</strong>
              <span v-if="monitor.primary" class="window-layout__badge">
                {{ t('settings.windowLayout.primaryBadge') }}
              </span>
            </div>
            <div class="window-layout__monitor-meta">
              <span>{{ monitor.width }}×{{ monitor.height }}</span>
              <span>{{ t('settings.windowLayout.scale', { scale: monitor.scaleFactor }) }}</span>
              <span>{{ t('settings.windowLayout.workArea', { width: monitor.workWidth, height: monitor.workHeight }) }}</span>
            </div>
          </li>
        </ul>
      </div>

      <div v-if="canOpen" class="window-layout__block">
        <h4 class="window-layout__subhead">{{ t('settings.windowLayout.openTitle') }}</h4>
        <div class="window-layout__controls">
          <select
            v-model="openView"
            class="control-input"
            :aria-label="t('settings.windowLayout.openViewAria')"
            data-testid="window-layout-open-view"
          >
            <option v-for="view in VIEW_OPTIONS" :key="view.path" :value="view.path">
              {{ t(view.labelKey) }}
            </option>
          </select>
          <select
            v-model="openMonitor"
            class="control-input"
            :aria-label="t('settings.windowLayout.openMonitorAria')"
            data-testid="window-layout-open-monitor"
          >
            <option value="">{{ t('settings.windowLayout.monitorDefault') }}</option>
            <option v-for="monitor in monitors" :key="monitor.index" :value="String(monitor.index)">
              {{ monitorLabel(monitor) }}
            </option>
          </select>
          <button
            type="button"
            class="btn btn--primary"
            :disabled="Boolean(busy)"
            data-testid="window-layout-open-btn"
            @click="openWindow"
          >
            {{ busy === 'open' ? t('settings.windowLayout.openBusy') : t('settings.windowLayout.openAction') }}
          </button>
        </div>
      </div>

      <p
        v-if="actionStatus"
        class="window-layout__action"
        role="status"
        data-testid="window-layout-action-status"
      >{{ actionStatus }}</p>
      <p
        v-if="actionError"
        class="window-layout__error"
        role="alert"
        data-testid="window-layout-action-error"
      >{{ actionError }}</p>

      <div class="window-layout__block">
        <h4 class="window-layout__subhead">
          {{ t('settings.windowLayout.windowsTitle', { count: windows.length }) }}
        </h4>
        <p
          v-if="windows.length === 0"
          class="window-layout__empty"
          data-testid="window-layout-empty"
        >{{ t('settings.windowLayout.emptyWindows') }}</p>
        <ul v-else class="window-layout__list">
          <li
            v-for="row in windows"
            :key="row.label"
            class="window-layout__window"
            :data-testid="`window-layout-window-${row.label}`"
          >
            <div class="window-layout__window-main">
              <strong>{{ row.title || row.label }}</strong>
              <code class="window-layout__window-label">{{ row.label }}</code>
              <span v-if="row.route" class="window-layout__window-route">{{ row.route }}</span>
            </div>
            <div class="window-layout__window-meta">
              <span>{{ row.visible ? t('settings.windowLayout.visible') : t('settings.windowLayout.hidden') }}</span>
              <span>{{ row.monitor === null
                ? t('settings.windowLayout.monitorUnknown')
                : t('settings.windowLayout.onMonitor', { index: row.monitor }) }}</span>
              <span v-if="row.width !== null && row.height !== null">{{ row.width }}×{{ row.height }}</span>
            </div>
            <div class="window-layout__window-actions">
              <template v-if="canPlace && isPlaceable(row.label)">
                <select
                  class="control-input window-layout__place-select"
                  :value="placeTargetFor(row)"
                  :aria-label="t('settings.windowLayout.placeAria', { label: row.label })"
                  :data-testid="`window-layout-place-select-${row.label}`"
                  @change="onPlaceTargetChange(row.label, $event)"
                >
                  <option v-for="monitor in monitors" :key="monitor.index" :value="String(monitor.index)">
                    {{ monitorLabel(monitor) }}
                  </option>
                </select>
                <button
                  type="button"
                  class="btn btn--ghost"
                  :disabled="Boolean(busy)"
                  :data-testid="`window-layout-place-btn-${row.label}`"
                  @click="placeWindow(row)"
                >
                  {{ busy === `place:${row.label}`
                    ? t('settings.windowLayout.placeBusy')
                    : t('settings.windowLayout.placeAction') }}
                </button>
              </template>
              <button
                v-if="canClose && isViewWindow(row.label)"
                type="button"
                class="btn btn--ghost"
                :disabled="Boolean(busy)"
                :data-testid="`window-layout-close-btn-${row.label}`"
                @click="closeWindow(row)"
              >
                {{ busy === `close:${row.label}`
                  ? t('settings.windowLayout.closeBusy')
                  : t('settings.windowLayout.closeAction') }}
              </button>
            </div>
          </li>
        </ul>
      </div>
    </template>
  </section>
</template>

<style scoped>
.window-layout__head,
.window-layout__controls,
.window-layout__monitor-main,
.window-layout__monitor-meta,
.window-layout__window,
.window-layout__window-main,
.window-layout__window-meta,
.window-layout__window-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.window-layout__head {
  justify-content: space-between;
}

.window-layout__head > div {
  min-width: 0;
}

.window-layout__state,
.window-layout__block {
  display: grid;
  gap: var(--sp-2);
}

.window-layout__state {
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}

.window-layout__state.is-degraded {
  border-color: color-mix(in srgb, var(--warn) 45%, var(--border));
}

.window-layout__state p,
.window-layout__desc,
.window-layout__empty,
.window-layout__action {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-sm);
}

.window-layout__subhead {
  margin: var(--sp-2) 0 0;
}

.window-layout__list {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.window-layout__monitor,
.window-layout__window {
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg);
}

.window-layout__monitor {
  display: grid;
  gap: var(--sp-1);
}

.window-layout__window {
  justify-content: space-between;
}

.window-layout__badge {
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
  border-radius: 999px;
  color: var(--accent);
  font-size: var(--fs-xs);
}

.window-layout__monitor-meta,
.window-layout__window-meta {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.window-layout__window-main {
  min-width: 0;
}

.window-layout__window-label,
.window-layout__window-route {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.window-layout__window-actions {
  margin-left: auto;
}

.window-layout__place-select {
  flex: 0 1 auto;
  min-width: 0;
}

.window-layout__error {
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--danger);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 8%, transparent);
  color: var(--danger);
  font-size: var(--fs-sm);
}
</style>
