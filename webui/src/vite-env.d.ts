/// <reference types="vite/client" />

import type {
  ArtifactNativeOpenResult,
  ArtifactOpenRequest,
  DesktopMainWindowCloseBehavior,
  DesktopPreferences,
  DesktopRetryStartupResult,
  DesktopUpdateState,
  DesktopSettings,
  DesktopSettingsPayload,
  NativeArtifactPreviewLeaseBrokerResult,
  NativeArtifactPreviewLeaseControlRequest,
  NativeArtifactPreviewLeaseCreateRequest,
  NativeWorkbenchCreateSurfaceRequest,
  NativeWorkbenchNavigateRequest,
  NativeWorkbenchPermissionResponse,
  NativeWorkbenchSurfaceEvent,
  NativeWorkbenchSurfaceRectRequest,
  NativeWorkbenchSurfaceResult,
  ProjectDirectoryPickerRequest,
  WorkbenchPreviewMode,
} from './platform/types'

type MigrationSourceKind = 'cli-home' | 'desktop-home' | 'windows-portable'
type DesktopCleanupMode = 'reset-current-settings' | 'delete-current-profile' | 'delete-all-user-data'
interface DesktopCleanupReport {
  schema_version: 1
  outcome: 'ready' | 'blocked' | 'complete' | 'partial'
  stable_code: string
  mode: DesktopCleanupMode
  items: Array<{ kind: string; path: string; exists: boolean; identity: string | null }>
  transaction_id: string
  revision: number
  scope_fingerprint: string
}

declare global {
  interface MargueriteDesktopApi {
    getOsLocale: () => Promise<string | undefined>
    isAutoUpdateEnabled: () => Promise<boolean>
    isDesktopUpdateManaged?: () => Promise<boolean>
    getUpdateState?: () => Promise<DesktopUpdateState>
    checkForUpdates?: () => Promise<DesktopUpdateState>
    downloadUpdate?: () => Promise<DesktopUpdateState>
    relaunchToUpdate?: () => Promise<DesktopUpdateState>
    dismissUpdate?: () => Promise<DesktopUpdateState>
    onUpdateState?: (callback: (payload: unknown) => void) => () => void
    getGatewayStatus: () => Promise<DesktopSettings['gateway']>
    getAppVersion?: () => Promise<string | undefined>
    getCliInvocation?: () => Promise<unknown>
    revealGatewayLog: () => Promise<boolean>
    getDesktopSettings: () => Promise<DesktopSettings>
    saveDesktopSettings: (payload: DesktopSettingsPayload) => Promise<DesktopSettings>
    resetDesktopSettings: () => Promise<{ ok: boolean }>
    getDesktopPreferences?: () => Promise<DesktopPreferences>
    saveDesktopPreferences?: (
      payload: {
        mainWindowCloseBehavior?: DesktopMainWindowCloseBehavior
        workbenchPreviewMode?: WorkbenchPreviewMode
        workbenchPreviewNoticeShown?: boolean
        sandboxUnavailableWarningSuppressed?: boolean
      },
    ) => Promise<DesktopPreferences>
    reportSandboxUnavailable?: (
      payload: { state: 'failed' | 'unavailable'; message?: string },
    ) => Promise<{ shown: boolean; suppressed: boolean }>
    onWindowHidden?: (callback: () => void) => () => void
    inspectDesktopCleanup?: (payload: { mode: DesktopCleanupMode }) => Promise<{
      ok: boolean
      previewId: string | null
      report: DesktopCleanupReport
      profile: { kind: 'primary'; recoveryId: null }
    }>
    discardDesktopCleanup?: (payload: { previewId: string }) => Promise<boolean>
    applyDesktopCleanup?: (payload: {
      previewId: string
      acknowledged: boolean
      confirmation: string
    }) => Promise<{
      ok: boolean
      aborted?: boolean
      scheduled?: boolean
      partial?: boolean
      previewId?: string | null
      report?: DesktopCleanupReport
      profile?: { kind: 'primary'; recoveryId: null }
      detail?: string
    }>
    revealDesktopUserData?: () => Promise<boolean>
    abandonCleanupTransaction?: () => Promise<unknown>
    setNativeTheme?: (payload: { source: 'light' | 'dark' | 'system' }) => Promise<unknown>
    openArtifact: (payload: ArtifactOpenRequest) => Promise<ArtifactNativeOpenResult>
    chooseProjectDirectory: (
      request?: ProjectDirectoryPickerRequest,
    ) => Promise<{ path: string } | null>
    createWorkbenchSurface?: (
      payload: NativeWorkbenchCreateSurfaceRequest,
    ) => Promise<NativeWorkbenchSurfaceResult>
    createArtifactPreviewLease?: (
      payload: NativeArtifactPreviewLeaseCreateRequest,
    ) => Promise<NativeArtifactPreviewLeaseBrokerResult>
    renewArtifactPreviewLease?: (
      payload: NativeArtifactPreviewLeaseControlRequest,
    ) => Promise<NativeArtifactPreviewLeaseBrokerResult>
    revokeArtifactPreviewLease?: (
      payload: NativeArtifactPreviewLeaseControlRequest,
    ) => Promise<NativeArtifactPreviewLeaseBrokerResult>
    getWorkbenchCapabilities?: () => Promise<unknown>
    navigateWorkbenchSurface?: (
      payload: NativeWorkbenchNavigateRequest,
    ) => Promise<NativeWorkbenchSurfaceResult>
    respondToWorkbenchPermission?: (
      payload: NativeWorkbenchPermissionResponse,
    ) => Promise<NativeWorkbenchSurfaceResult>
    setWorkbenchSurfaceRect?: (
      payload: NativeWorkbenchSurfaceRectRequest,
    ) => Promise<NativeWorkbenchSurfaceResult>
    activateWorkbenchSurface?: (surfaceId: string) => Promise<NativeWorkbenchSurfaceResult>
    destroyWorkbenchSurface?: (surfaceId: string) => Promise<NativeWorkbenchSurfaceResult>
    onWorkbenchSurfaceEvent?: (
      callback: (payload: NativeWorkbenchSurfaceEvent) => void,
    ) => () => void
    getOnboardingDefaults: () => Promise<unknown>
    saveOnboarding: (payload: unknown) => Promise<unknown>
    cancelOnboarding: () => Promise<unknown>
    getBootState: () => Promise<unknown>
    getRecoveryState?: () => Promise<unknown>
    retryProfileConsolidation?: () => Promise<{ ok: boolean; error?: string }>
    chooseLegacyAgentDataLocation?: (payload?: Record<string, never>) => Promise<unknown>
    retryStartup: () => Promise<DesktopRetryStartupResult>
    quitApp: () => Promise<unknown>
    migrationSummary?: (payload?: { source?: string }) => Promise<unknown>
    migrationBrowseSource?: (payload: { kind: MigrationSourceKind }) => Promise<unknown>
    migrationRun?: (payload: { previewId: string; overwrite?: boolean }) => Promise<unknown>
    migrationTakeLastResult?: () => Promise<unknown>
    migrationPeekLastResult?: () => Promise<unknown>
    migrationDismissLastResult?: () => Promise<unknown>
    revealRecoveryPath?: (payload: {
      target: 'primary' | 'backups'
    }) => Promise<boolean>
    onBootStatus: (callback: (payload: unknown) => void) => () => void
    onBootError: (callback: (payload: unknown) => void) => () => void
    onMigrationProgress?: (callback: (payload: unknown) => void) => () => void
    /**
     * 桌面桌宠悬浮窗（Tauri 独立窗口 pet-overlay）。
     * 只有真壳才提供；Web 端缺席时 UI 必须如实降级（按钮 disabled + 说明），
     * 不能假装已显示。
     */
    petOverlayShow?: () => Promise<{ created: boolean; visible?: boolean; label: string }>
    petOverlayHide?: () => Promise<void>
    petOverlayToggle?: () => Promise<{ created: boolean; visible?: boolean; label: string }>
    /** 上下文丢失回退后，请求壳把 WebView2 控制器背景重设为全透明。 */
    petOverlayResetBackground?: () => Promise<void>
    /**
     * 多智能体桌面可视化层（Tauri 两个独立窗口：agent-layer / agent-dock）。
     * 只透传 `__TAURI__.window` 的真实窗口 API；窗口未声明或壳不提供时返回
     * `{ok:false, error}`，UI 必须如实显示失败原因，不得假装已显示。
     */
    agentLayerShow?: () => Promise<AgentLayerOp>
    agentLayerHide?: () => Promise<AgentLayerOp>
    agentLayerToggle?: () => Promise<AgentLayerOp>
    agentLayerSupported?: () => boolean
    /**
     * 启动视频下载器（壳里真实存在 `launch_downloader`）。
     * 找不到可执行文件时返回 `{ok:false, code:'NOT_FOUND', searched:[...]}`，
     * 前端必须如实展示，不得当作已启动。
     */
    launchDownloader?: (options?: { url?: string }) => Promise<DownloaderLaunchResult>
  }

  interface AgentLayerOp {
    ok: boolean
    visible?: boolean
    /** 失败原因（`desktop-shell-required` / `window-not-declared` / 具体异常）。 */
    error?: string
  }

  interface DownloaderLaunchResult {    ok: boolean
    launched: boolean
    code?: string
    message?: string
    path?: string
    searched?: string[]
  }

  interface Window {
    MargueriteDesktop?: MargueriteDesktopApi
  }

  /** Injected by vite.config.ts from package.json (`version`). */
  const __APP_VERSION__: string
}

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<{}, {}, any>
  export default component
}

export {}
