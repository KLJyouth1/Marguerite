<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { getPlatform } from '@/platform'
import { resolveBuildChannel } from '@/platform/edition'
import { getTauriInvoke } from '@/utils/tauriBridge'
import { clearUiStateSnapshot, restoreMissingUiState, snapshotUiState } from '@/utils/updateStatePreservation'

// 桌面端自动更新弹窗。与 UpdateBanner（被动横幅）互补：
// - 浏览器端：UpdateBanner 仍显示
// - 桌面端（Tauri）：本组件接管，启动后 5 秒自动检查，有更新时弹窗引导
//
// 更新链路（2026-11-02 加固）：
//   check_for_updates → update_preflight（缺什么当场说清）
//   → download_update（安装包落盘到本机）→ install_downloaded_update
//   → 下次启动 update_recovery_state（成功清理 / 失败给重试、安装包路径、回滚、诊断导出）

type DialogPhase =
  | 'idle'
  | 'available'
  | 'preflight'
  | 'blocked'
  | 'downloading'
  | 'ready'
  | 'installing'
  | 'installed'
  | 'error'
  | 'recovery'
  | 'rolling-back'

interface UpdateInfo {
  available: boolean
  version?: string
  date?: string | null
  body?: string | null
  error?: string
}

interface PreflightCheck {
  id: string
  ok: boolean
  detail: string
}

interface PreflightReport {
  ok: boolean
  available: boolean
  currentVersion?: string
  latestVersion?: string | null
  checks?: PreflightCheck[]
  blocking?: string[]
}

interface DownloadResult {
  ok: boolean
  version?: string
  path?: string
  bytes?: number
  logPath?: string
  code?: string
  error?: string
  installerPath?: string
  checks?: PreflightCheck[]
  blocking?: string[]
  rollbackAvailable?: boolean
}

interface RecoveryState {
  pending: boolean
  completed?: boolean
  phase?: string
  previousVersion?: string
  targetVersion?: string
  currentVersion?: string
  installerPath?: string
  failureCode?: string
  failureMessage?: string
  rollbackAvailable?: boolean
  backupExe?: string
  restored?: string[]
  logPath?: string
}

interface DiagnosticsResult {
  ok: boolean
  path?: string
  bytes?: number
  entries?: string[]
  excluded?: string[]
  collectionErrors?: string[]
  truncations?: string[]
  error?: string
}

const SUPPORT_URL = 'https://github.com/KLJyouth1/Marguerite/issues'

const platform = getPlatform()
const isDesktop = platform.id === 'desktop'
const { t } = useI18n()

const visible = ref(false)
const phase = ref<DialogPhase>('idle')
const latestVersion = ref('')
const releaseDate = ref('')
const releaseNotes = ref('')
const progress = ref(0)
const ignoredVersion = ref<string | null>(null)

const preflight = ref<PreflightReport | null>(null)
const updateVersion = ref('')
const installerPath = ref('')
const installerBytes = ref<number | null>(null)
const logPath = ref('')
const errorCode = ref('')
const errorMsg = ref('')
const rollbackAvailable = ref(false)
const recovery = ref<RecoveryState | null>(null)
const diagnostics = ref<DiagnosticsResult | null>(null)
const exportingDiagnostics = ref(false)

const IGNORE_KEY = 'Marguerite-update-ignored-version'

const CHECK_LABEL_KEYS: Record<string, string> = {
  version: 'updateFlow.checkVersion',
  gateway: 'updateFlow.checkGateway',
  tasks: 'updateFlow.checkTasks',
  disk: 'updateFlow.checkDisk',
  write: 'updateFlow.checkWrite',
  source: 'updateFlow.checkSource',
}

function readIgnored(): string | null {
  try {
    return localStorage.getItem(IGNORE_KEY)
  } catch {
    return null
  }
}

function setIgnored(version: string) {
  ignoredVersion.value = version
  try {
    localStorage.setItem(IGNORE_KEY, version)
  } catch {
    /* private mode — session-local only */
  }
}

import { errorSummary } from '@/lib/describeError'

function errorMessage(error: unknown): string {
  return errorSummary(error)
}

function formatBytes(bytes?: number | null): string {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes <= 0) return '—'
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit + 1 < units.length) {
    value /= 1024
    unit += 1
  }
  return unit === 0 ? `${bytes} B` : `${value.toFixed(1)} ${units[unit]}`
}

function tauriEventListen(eventName: string, cb: (payload: unknown) => void): (() => void) | null {
  if (typeof window === 'undefined') return null
  const w = window as unknown as Record<string, unknown>
  const tauri = (w.__TAURI__ ?? w.__TAURI_INTERNALS__) as Record<string, unknown> | undefined
  if (!tauri) return null
  const eventApi = (tauri.event ?? (tauri.core as Record<string, unknown> | undefined)?.event) as
    | Record<string, unknown>
    | undefined
  if (!eventApi || typeof eventApi.listen !== 'function') return null
  try {
    const unlistenPromise = (eventApi.listen as (
      event: string,
      handler: (e: { payload: unknown }) => void,
    ) => Promise<() => void>)(eventName, (e) => cb(e.payload))
    return () => {
      void unlistenPromise
        .then((fn) => fn())
        .catch((error: unknown) => {
          console.warn('Update progress listener cleanup failed', error)
        })
    }
  } catch {
    return null
  }
}

let unlistenProgress: (() => void) | null = null
let checkTimer: ReturnType<typeof setTimeout> | null = null

async function invokeCommand<T>(command: string, args?: Record<string, unknown>): Promise<T | null> {
  const invoke = getTauriInvoke()
  if (!invoke) return null
  return await invoke(command, args) as T
}

async function checkRecovery(): Promise<boolean> {
  let state: RecoveryState | null = null
  try {
    state = await invokeCommand<RecoveryState>('update_recovery_state')
  } catch (error) {
    // 没有这条命令的窗口（例如多屏视图窗口）不发恢复弹窗：恢复态只在主窗口有意义。
    console.warn('[update] recovery state unavailable', error)
    return false
  }
  if (!state) return false
  recovery.value = state
  if (state.pending) {
    phase.value = 'recovery'
    visible.value = true
    return true
  }
  return false
}

async function doCheck(): Promise<void> {
  const invoke = getTauriInvoke()
  if (!invoke) return
  try {
    const raw = await invoke('check_for_updates') as UpdateInfo
    if (!raw || raw.available !== true) return
    latestVersion.value = raw.version ?? ''
    releaseDate.value = raw.date ?? ''
    releaseNotes.value = raw.body ?? ''
    if (ignoredVersion.value && ignoredVersion.value === latestVersion.value) return
    phase.value = 'available'
    visible.value = true
  } catch {
    // 网络错误或 updater 未配置——自动检查静默，不打扰用户；
    // 手动点「检查」时由设置页给出可读错误（那里有完整的错误码映射）。
  }
}

async function startPreflight(): Promise<void> {
  phase.value = 'preflight'
  visible.value = true
  preflight.value = null
  try {
    const report = await invokeCommand<PreflightReport>('update_preflight')
    if (!report) {
      phase.value = 'error'
      errorCode.value = 'bridge_unavailable'
      errorMsg.value = '桌面桥不可用，无法执行更新自检'
      return
    }
    preflight.value = report
    if (!report.available) {
      phase.value = 'available'
      return
    }
    if (!report.ok) {
      phase.value = 'blocked'
      return
    }
    void doDownload()
  } catch (err) {
    phase.value = 'error'
    errorCode.value = 'preflight_failed'
    errorMsg.value = errorMessage(err)
  }
}

async function doDownload(): Promise<void> {
  const invoke = getTauriInvoke()
  if (!invoke) return
  phase.value = 'downloading'
  progress.value = 0

  unlistenProgress = tauriEventListen('update://download-progress', (payload) => {
    const p = payload as { chunk?: number; total?: number | null }
    if (typeof p.total === 'number' && p.total > 0 && typeof p.chunk === 'number') {
      progress.value = Math.min(100, Math.round((p.chunk / p.total) * 100))
    }
  })

  try {
    const result = await invoke('download_update') as DownloadResult
    if (result?.ok) {
      updateVersion.value = result.version ?? latestVersion.value
      installerPath.value = result.path ?? ''
      installerBytes.value = typeof result.bytes === 'number' ? result.bytes : null
      logPath.value = result.logPath ?? ''
      rollbackAvailable.value = false
      phase.value = 'ready'
      return
    }
    errorCode.value = result?.code || 'download_failed'
    errorMsg.value = result?.error || t('updateFlow.downloadFailedBody')
    installerPath.value = result?.installerPath || installerPath.value
    logPath.value = result?.logPath || logPath.value
    phase.value = 'error'
  } catch (err) {
    errorCode.value = 'download_failed'
    errorMsg.value = errorMessage(err)
    phase.value = 'error'
  } finally {
    unlistenProgress?.()
    unlistenProgress = null
  }
}

async function doInstall(): Promise<void> {
  const invoke = getTauriInvoke()
  if (!invoke) return
  snapshotUiState()
  phase.value = 'installing'
  try {
    const result = await invoke('install_downloaded_update') as DownloadResult
    if (result?.ok) {
      phase.value = 'installed'
      return
    }
    errorCode.value = result?.code || 'install_failed'
    errorMsg.value = result?.error || t('updateFlow.installFailedBody')
    installerPath.value = result?.installerPath || installerPath.value
    logPath.value = result?.logPath || logPath.value
    rollbackAvailable.value = Boolean(result?.rollbackAvailable)
    if (Array.isArray(result?.checks) && result.checks.some(c => !c.ok)) {
      preflight.value = {
        ok: false,
        available: true,
        checks: result.checks,
        blocking: result.blocking ?? result.checks.filter(c => !c.ok).map(c => c.id),
      }
      phase.value = 'blocked'
      return
    }
    phase.value = 'error'
  } catch (err) {
    // Windows 上安装成功会直接退出进程；到这里的 reject 通常是「已退出」而非真失败。
    errorCode.value = 'install_interrupted'
    errorMsg.value = errorMessage(err)
    phase.value = 'error'
  }
}

async function doRollback(): Promise<void> {
  phase.value = 'rolling-back'
  try {
    const result = await invokeCommand<{ ok: boolean; error?: string; installerPath?: string }>('rollback_update')
    if (!result || !result.ok) {
      phase.value = 'error'
      errorCode.value = 'rollback_unavailable'
      errorMsg.value = result?.error || t('updateFlow.rollbackUnavailable', {
        version: recovery.value?.previousVersion || latestVersion.value || '—',
      })
      installerPath.value = result?.installerPath || installerPath.value
    }
    // 成功时旧进程会在 2 秒内替换当前进程，这里保持「正在切回…」状态即可。
  } catch (err) {
    phase.value = 'error'
    errorCode.value = 'rollback_failed'
    errorMsg.value = errorMessage(err)
  }
}

async function dismissRecovery(): Promise<void> {
  try {
    const result = await invokeCommand<{ ok?: boolean; code?: string; error?: string }>(
      'dismiss_update_recovery',
    )
    if (!result || result.ok !== true) {
      phase.value = 'error'
      errorCode.value = result?.code || 'recovery_dismiss_failed'
      errorMsg.value = result?.error || '桌面桥不可用或恢复状态归档失败'
      return
    }
    dismiss()
  } catch (err) {
    phase.value = 'error'
    errorCode.value = 'recovery_dismiss_failed'
    errorMsg.value = errorMessage(err)
  }
}

async function exportDiagnostics(): Promise<void> {
  if (exportingDiagnostics.value) return
  exportingDiagnostics.value = true
  diagnostics.value = null
  try {
    const result = await invokeCommand<DiagnosticsResult>('export_diagnostics_bundle')
    diagnostics.value = result
    if (result?.ok && result.path) {
      try {
        localStorage.setItem('marguerite.diagnostics.lastExportAt', String(Date.now()))
      } catch {
        /* private mode */
      }
    }
  } catch (err) {
    diagnostics.value = { ok: false, error: errorMessage(err) }
  } finally {
    exportingDiagnostics.value = false
  }
}

async function reveal(path: string): Promise<void> {
  if (!path) return
  await invokeCommand('reveal_path', { path })
}

async function openSupport(): Promise<void> {
  await invokeCommand('open_url', { url: SUPPORT_URL })
}

async function doRestart(): Promise<void> {
  const invoke = getTauriInvoke()
  if (!invoke) return
  try {
    await invoke('restart_app')
  } catch {
    /* restart 会立即退出进程，到不了这里 */
  }
}

function dismiss(): void {
  visible.value = false
  phase.value = 'idle'
  preflight.value = null
  diagnostics.value = null
  errorCode.value = ''
  errorMsg.value = ''
}

function snooze(): void {
  dismiss()
}

function ignoreVersion(): void {
  setIgnored(latestVersion.value)
  dismiss()
}

const failedChecks = computed(() =>
  (preflight.value?.checks ?? []).filter(check => !check.ok),
)

const failure = computed(() => {
  const code = errorCode.value
  if (code === 'disk_insufficient' || code === 'disk_write_failed') {
    return {
      titleKey: 'updateFlow.diskTitle',
      bodyKey: 'updateFlow.diskBody',
    }
  }
  if (code === 'install_permission' || code === 'write_permission') {
    return {
      titleKey: 'updateFlow.permissionTitle',
      bodyKey: 'updateFlow.permissionBody',
    }
  }
  if (code === 'active_tasks') {
    return {
      titleKey: 'updateFlow.tasksTitle',
      bodyKey: 'updateFlow.tasksBody',
    }
  }
  if (code === 'version_mismatch' || code === 'preflight_blocked') {
    return {
      titleKey: 'updateFlow.versionTitle',
      bodyKey: 'updateFlow.versionBody',
    }
  }
  if (code === 'source_unreachable' || code === 'download_timeout' || code === 'download_failed') {
    return {
      titleKey: 'updateFlow.downloadFailedTitle',
      bodyKey: 'updateFlow.downloadFailedBody',
    }
  }
  if (code === 'integrity_failed') {
    return {
      titleKey: 'updateFlow.integrityTitle',
      bodyKey: 'updateFlow.integrityBody',
    }
  }
  if (code === 'rollback_unavailable' || code === 'rollback_failed') {
    return {
      titleKey: 'updateFlow.rollbackFailedTitle',
      bodyKey: 'updateFlow.rollbackFailedBody',
    }
  }
  return {
    titleKey: 'updateFlow.installFailedTitle',
    bodyKey: 'updateFlow.installFailedBody',
  }
})

const canRetry = computed(() =>
  phase.value === 'error'
  && !['rollback_unavailable', 'rollback_failed'].includes(errorCode.value),
)

onMounted(async () => {
  if (!isDesktop) return
  // 通道先于任何更新命令确定：内测版压根不查更新（不是查失败再提示），
  // 因此连 update_recovery_state / check_for_updates 都不发起。
  const buildChannel = await resolveBuildChannel(platform)
  if (buildChannel === 'internal') return
  ignoredVersion.value = readIgnored()
  restoreMissingUiState()
  // 恢复只做一次：快照用完即清，避免以后用户主动清空某项偏好时又被旧快照翻回来。
  clearUiStateSnapshot()
  void checkRecovery().then((handled) => {
    if (handled) return
    // 启动后 5 秒自动检查，避免 splash 刚结束就弹窗抢注意力
    checkTimer = setTimeout(() => void doCheck(), 5000)
  })
})

onBeforeUnmount(() => {
  if (checkTimer !== null) {
    clearTimeout(checkTimer)
    checkTimer = null
  }
  unlistenProgress?.()
  unlistenProgress = null
})
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="update-dialog-overlay" @click.self="phase !== 'rolling-back' && dismiss()">
      <div class="update-dialog" role="dialog" aria-modal="true" aria-labelledby="update-dialog-title">
        <!-- 有更新：展示版本信息 -->
        <template v-if="phase === 'available'">
          <p class="update-dialog__eyebrow">{{ t('updates.dialog.newVersion') }}</p>
          <h2 class="update-dialog__version" id="update-dialog-title">v{{ latestVersion }}</h2>
          <p v-if="releaseDate" class="update-dialog__date">{{ releaseDate }}</p>
          <div v-if="releaseNotes" class="update-dialog__notes">{{ releaseNotes }}</div>
          <p class="update-dialog__preserve">{{ t('updateFlow.statePreserved') }}</p>
          <footer class="update-dialog__actions">
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" @click="ignoreVersion">
              {{ t('updates.dialog.skipVersion') }}
            </button>
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" @click="snooze">
              {{ t('updates.dialog.later') }}
            </button>
            <button type="button" class="update-dialog__btn update-dialog__btn--primary" data-testid="update-start-preflight" @click="startPreflight">
              {{ t('updates.dialog.updateNow') }}
            </button>
          </footer>
        </template>

        <!-- 自检中 -->
        <template v-else-if="phase === 'preflight'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updateFlow.preflightTitle') }}</h2>
          <p class="update-dialog__body">{{ t('updateFlow.preflightBody') }}</p>
          <div class="update-dialog__progress-track">
            <div class="update-dialog__progress-fill update-dialog__progress-fill--indeterminate"></div>
          </div>
        </template>

        <!-- 自检未通过：逐项说清缺什么 -->
        <template v-else-if="phase === 'blocked'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updateFlow.blockedTitle') }}</h2>
          <p class="update-dialog__body">{{ t('updateFlow.blockedBody') }}</p>
          <ul class="update-dialog__checks">
            <li v-for="check in failedChecks" :key="check.id" class="update-dialog__check is-failed">
              <span class="update-dialog__check-name">
                {{ t(CHECK_LABEL_KEYS[check.id] || 'updateFlow.checkOther') }}
              </span>
              <span class="update-dialog__check-detail">{{ check.detail }}</span>
            </li>
            <li v-for="check in (preflight?.checks ?? []).filter(c => c.ok)" :key="'ok-' + check.id" class="update-dialog__check">
              <span class="update-dialog__check-name">
                {{ t(CHECK_LABEL_KEYS[check.id] || 'updateFlow.checkOther') }}
              </span>
              <span class="update-dialog__check-detail">{{ t('updateFlow.checkOk') }} · {{ check.detail }}</span>
            </li>
          </ul>
          <footer class="update-dialog__actions">
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" @click="dismiss">
              {{ t('updates.dialog.close') }}
            </button>
            <button type="button" class="update-dialog__btn update-dialog__btn--primary" data-testid="update-retry-check" @click="startPreflight">
              {{ t('updateFlow.retryCheck') }}
            </button>
          </footer>
        </template>

        <!-- 下载中：进度条 -->
        <template v-else-if="phase === 'downloading'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updates.dialog.downloading') }}</h2>
          <p class="update-dialog__date">v{{ latestVersion }}</p>
          <div class="update-dialog__progress-track">
            <div class="update-dialog__progress-fill" :style="{ width: progress + '%' }"></div>
          </div>
          <p class="update-dialog__progress-label">{{ progress }}%</p>
        </template>

        <!-- 安装包已下载并校验：给出真实路径与下一步 -->
        <template v-else-if="phase === 'ready'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updateFlow.readyTitle') }}</h2>
          <p class="update-dialog__body">{{ t('updateFlow.readyBody', { version: updateVersion || latestVersion }) }}</p>
          <dl class="update-dialog__facts">
            <dt>{{ t('updateFlow.installerPathLabel') }}</dt>
            <dd><code>{{ installerPath || '—' }}</code></dd>
            <dt>{{ t('updateFlow.installerSizeLabel') }}</dt>
            <dd>{{ formatBytes(installerBytes) }}</dd>
          </dl>
          <p class="update-dialog__preserve">{{ t('updateFlow.statePreserved') }}</p>
          <footer class="update-dialog__actions">
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" @click="snooze">
              {{ t('updates.dialog.restartLater') }}
            </button>
            <button
              v-if="installerPath"
              type="button"
              class="update-dialog__btn update-dialog__btn--ghost"
              data-testid="update-reveal-installer"
              @click="reveal(installerPath)"
            >
              {{ t('updateFlow.revealInstaller') }}
            </button>
            <button
              type="button"
              class="update-dialog__btn update-dialog__btn--primary"
              data-testid="update-install-now"
              @click="doInstall"
            >
              {{ t('updateFlow.installNow') }}
            </button>
          </footer>
        </template>

        <!-- 安装中（Windows 上随后会退出进程） -->
        <template v-else-if="phase === 'installing'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updateFlow.installingTitle') }}</h2>
          <p class="update-dialog__body">{{ t('updateFlow.installingBody') }}</p>
          <div class="update-dialog__progress-track">
            <div class="update-dialog__progress-fill update-dialog__progress-fill--indeterminate"></div>
          </div>
        </template>

        <!-- 安装完成（非 Windows 需要手动重启） -->
        <template v-else-if="phase === 'installed'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updates.dialog.downloadedTitle') }}</h2>
          <p class="update-dialog__body">{{ t('updates.dialog.downloadedDesc', { version: updateVersion || latestVersion }) }}</p>
          <footer class="update-dialog__actions">
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" @click="dismiss">
              {{ t('updates.dialog.restartLater') }}
            </button>
            <button type="button" class="update-dialog__btn update-dialog__btn--primary" @click="doRestart">
              {{ t('updates.dialog.restartNow') }}
            </button>
          </footer>
        </template>

        <!-- 上次更新未完成：恢复入口 -->
        <template v-else-if="phase === 'recovery'">
          <p class="update-dialog__eyebrow">{{ t('updateFlow.recoveryEyebrow') }}</p>
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updateFlow.recoveryTitle') }}</h2>
          <p class="update-dialog__body">
            {{ t('updateFlow.recoveryBody', {
              current: recovery?.currentVersion || '—',
              target: recovery?.targetVersion || '—',
            }) }}
          </p>
          <p v-if="recovery?.failureMessage" class="update-dialog__detail-line">{{ recovery.failureMessage }}</p>
          <p v-if="recovery?.installerPath" class="update-dialog__path">
            <span>{{ t('updateFlow.installerPathLabel') }}</span>
            <code>{{ recovery.installerPath }}</code>
          </p>
          <div v-if="diagnostics" class="update-dialog__diagnostics" data-testid="update-diagnostics-result">
            <p v-if="diagnostics.ok" class="update-dialog__preserve">
              {{ t('updateFlow.exported', { path: diagnostics.path || '—', size: formatBytes(diagnostics.bytes) }) }}
            </p>
            <p v-else class="update-dialog__detail-line">
              {{ t('updateFlow.exportFailed', { error: diagnostics.error || '—' }) }}
            </p>
          </div>
          <footer class="update-dialog__actions">
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" data-testid="update-dismiss-recovery" @click="dismissRecovery">
              {{ t('updateFlow.recoveryDismiss') }}
            </button>
            <button
              type="button"
              class="update-dialog__btn update-dialog__btn--ghost"
              :disabled="exportingDiagnostics"
              data-testid="update-export-diagnostics"
              @click="exportDiagnostics"
            >
              {{ exportingDiagnostics ? t('updateFlow.exporting') : t('updateFlow.exportDiagnostics') }}
            </button>
            <button
              v-if="recovery?.rollbackAvailable"
              type="button"
              class="update-dialog__btn update-dialog__btn--ghost"
              data-testid="update-rollback"
              @click="doRollback"
            >
              {{ t('updateFlow.rollback') }}
            </button>
            <button
              type="button"
              class="update-dialog__btn update-dialog__btn--primary"
              data-testid="update-retry-install"
              @click="doInstall"
            >
              {{ t('updateFlow.recoveryRetry') }}
            </button>
          </footer>
        </template>

        <!-- 回滚中 -->
        <template v-else-if="phase === 'rolling-back'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t('updateFlow.rollingBack') }}</h2>
          <p class="update-dialog__body">{{ t('updateFlow.rollingBackBody') }}</p>
          <div class="update-dialog__progress-track">
            <div class="update-dialog__progress-fill update-dialog__progress-fill--indeterminate"></div>
          </div>
        </template>

        <!-- 错误：哪里断了 + 能做什么 -->
        <template v-else-if="phase === 'error'">
          <h2 class="update-dialog__version" id="update-dialog-title">{{ t(failure.titleKey) }}</h2>
          <p class="update-dialog__body">{{ t(failure.bodyKey) }}</p>
          <p v-if="errorMsg" class="update-dialog__detail-line">{{ errorMsg }}</p>
          <p v-if="installerPath" class="update-dialog__path">
            <span>{{ t('updateFlow.installerPathLabel') }}</span>
            <code>{{ installerPath }}</code>
          </p>
          <p v-if="logPath" class="update-dialog__path">
            <span>{{ t('updateFlow.logPathLabel') }}</span>
            <code>{{ logPath }}</code>
          </p>
          <div v-if="diagnostics" class="update-dialog__diagnostics" data-testid="update-diagnostics-result">
            <p v-if="diagnostics.ok" class="update-dialog__preserve">
              {{ t('updateFlow.exported', { path: diagnostics.path || '—', size: formatBytes(diagnostics.bytes) }) }}
            </p>
            <p v-else class="update-dialog__detail-line">
              {{ t('updateFlow.exportFailed', { error: diagnostics.error || '—' }) }}
            </p>
          </div>
          <p class="update-dialog__support">
            {{ t('updateFlow.supportHint') }}
            <button type="button" class="update-dialog__link" data-testid="update-support-channel" @click="openSupport">
              {{ SUPPORT_URL }}
            </button>
          </p>
          <footer class="update-dialog__actions">
            <button type="button" class="update-dialog__btn update-dialog__btn--ghost" @click="dismiss">
              {{ t('updates.dialog.close') }}
            </button>
            <button
              v-if="installerPath"
              type="button"
              class="update-dialog__btn update-dialog__btn--ghost"
              @click="reveal(installerPath)"
            >
              {{ t('updateFlow.revealInstaller') }}
            </button>
            <button
              type="button"
              class="update-dialog__btn update-dialog__btn--ghost"
              :disabled="exportingDiagnostics"
              data-testid="update-export-diagnostics"
              @click="exportDiagnostics"
            >
              {{ exportingDiagnostics ? t('updateFlow.exporting') : t('updateFlow.exportDiagnostics') }}
            </button>
            <button
              v-if="rollbackAvailable"
              type="button"
              class="update-dialog__btn update-dialog__btn--ghost"
              data-testid="update-rollback"
              @click="doRollback"
            >
              {{ t('updateFlow.rollback') }}
            </button>
            <button
              v-if="canRetry"
              type="button"
              class="update-dialog__btn update-dialog__btn--primary"
              data-testid="update-retry"
              @click="errorCode === 'preflight_failed' ? startPreflight() : doDownload()"
            >
              {{ t('updateFlow.retry') }}
            </button>
          </footer>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.update-dialog-overlay {
  position: fixed;
  inset: 0;
  z-index: var(--layer-modal);
  display: grid;
  place-items: center;
  background: var(--scrim);
  backdrop-filter: blur(8px);
}

.update-dialog {
  width: min(92vw, 460px);
  max-height: 88vh;
  overflow-y: auto;
  padding: var(--glass-gap);
  border-radius: var(--glass-radius);
  border: 1px solid color-mix(in srgb, var(--glass-edge) transparent);
  background: color-mix(in srgb, var(--bg-elevated) 60%, transparent);
  backdrop-filter: blur(var(--glass-blur)) saturate(var(--glass-saturate));
  -webkit-backdrop-filter: blur(var(--glass-blur)) saturate(var(--glass-saturate));
  box-shadow: var(--shadow-md);
  color: var(--text);
}

.update-dialog__eyebrow {
  margin: 0 0 var(--sp-1);
  font-size: var(--fs-xs);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--accent-secondary);
}

.update-dialog__version {
  margin: 0 0 var(--sp-1);
  font-size: var(--fs-xl);
  font-weight: 700;
}

.update-dialog__date {
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-sm);
  color: var(--text-muted);
}

.update-dialog__body {
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-sm);
  line-height: 1.6;
  color: var(--text);
}

.update-dialog__notes {
  margin: 0 0 var(--sp-4);
  max-height: 200px;
  overflow-y: auto;
  padding: var(--sp-3);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg-surface) 60%, transparent);
  font-size: var(--fs-sm);
  line-height: 1.6;
  white-space: pre-wrap;
  color: var(--text-muted);
}

.update-dialog__preserve {
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--ok);
}

.update-dialog__actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: var(--sp-2);
  margin-top: var(--sp-4);
}

.update-dialog__btn {
  padding: var(--sp-2) var(--sp-4);
  border-radius: var(--radius-control);
  border: 1px solid transparent;
  font-size: var(--fs-sm);
  font-weight: 600;
  cursor: pointer;
  transition: opacity var(--dur-fast) var(--ease-standard);
}

.update-dialog__btn--primary {
  background: var(--accent);
  color: var(--accent-foreground);
}

.update-dialog__btn--primary:hover {
  opacity: 0.9;
}

.update-dialog__btn--ghost {
  background: transparent;
  border-color: color-mix(in srgb, var(--border) 60%, transparent);
  color: var(--text);
}

.update-dialog__btn--ghost:hover {
  background: var(--bg-hover);
}

.update-dialog__btn:disabled {
  opacity: 0.55;
  cursor: progress;
}

.update-dialog__progress-track {
  margin: var(--sp-3) 0 var(--sp-2);
  height: 8px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--bg-surface) 80%, transparent);
  overflow: hidden;
}

.update-dialog__progress-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  transition: width var(--dur-base) var(--ease-out);
}

.update-dialog__progress-fill--indeterminate {
  width: 35%;
  animation: update-indeterminate var(--dur-ambient-1300) ease-in-out infinite;
}

@keyframes update-indeterminate {
  0% { transform: translateX(-100%); }
  100% { transform: translateX(320%); }
}

.update-dialog__progress-label {
  margin: 0;
  text-align: center;
  font-size: var(--fs-sm);
  color: var(--text-muted);
}

.update-dialog__checks {
  list-style: none;
  margin: 0 0 var(--sp-3);
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.update-dialog__check {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg-surface) 55%, transparent);
  font-size: var(--fs-xs);
}

.update-dialog__check.is-failed {
  border: 1px solid color-mix(in srgb, var(--danger) 35%, var(--border));
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
}

.update-dialog__check-name {
  font-weight: 600;
  white-space: nowrap;
}

.update-dialog__check-detail {
  color: var(--text-muted);
  overflow-wrap: anywhere;
}

.update-dialog__facts {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: var(--sp-1) var(--sp-3);
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-xs);
}

.update-dialog__facts dt {
  color: var(--text-muted);
  white-space: nowrap;
}

.update-dialog__facts dd {
  margin: 0;
  overflow-wrap: anywhere;
}

.update-dialog__path {
  display: grid;
  gap: 2px;
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

.update-dialog__path code {
  overflow-wrap: anywhere;
  color: var(--text);
}

.update-dialog__detail-line {
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--danger);
  overflow-wrap: anywhere;
}

.update-dialog__diagnostics {
  margin: 0 0 var(--sp-2);
}

.update-dialog__support {
  margin: var(--sp-3) 0 0;
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--text-muted);
}

.update-dialog__link {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent);
  font-size: inherit;
  text-decoration: underline;
  cursor: pointer;
}
</style>
