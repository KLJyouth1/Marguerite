/**
 * useToolchainDisplayPrefs.ts — CodingWorkspace 工具链卡片的显示偏好。
 *
 * 背景：iOS Simulator 只在 macOS 上可用，Windows 上探测结果固定是
 * `unsupported`（“Not supported”）。Noah 的原话是“要不要隐藏用户定”——
 * 按“交给最终用户决定”理解：默认显示 iOS 卡片（状态如实展示），用户
 * 自己可以在 CodingWorkspace 里把它隐藏；绝不硬编码隐藏。
 *
 * 存储选择（见 docs/design/ios-card-toggle-2026-11-30.md 与 DECISION.md）：
 * 沿用仓库已有的偏好存储惯例——浏览器 localStorage，键带
 * `marguerite.` 前缀 + 版本号——而不接入 Pinia `useAppStore`：
 * - `webui/src/stores/app.ts`（桥头 e6b8157d）确实是全应用偏好 store，
 *   主题 / 语言 / 开屏动画 / 侧栏宽度与图标栏都经它走 localStorage
 *   （如 `marguerite-boot-animation`、`marguerite.sidebar.iconRail.v1`）；
 * - 但 CodingWorkspace 目前是不依赖 Pinia 的纯组件：既有 12 个
 *   toolchain 测试直接 `mount(CodingWorkspace)`，不装 Pinia。把开关接
 *   进 app store 会迫使组件与全部既有测试都引入 Pinia、并改动 21KB
 *   的 app.ts，爆炸半径远大于一个显示开关；
 * - 因此本模块是独立的轻量 composable，只读写自己的一个键，与
 *   app.ts 的键名惯例（`marguerite.<域>.<版本>`）保持一致，未来设置
 *   页落地时再把该键收进统一设置 store（见遗留风险）。
 *
 * 诚实规则：
 * - 默认显示（`showIosCard: true`）。偏好只决定“渲不渲染 iOS 卡片”，
 *   绝不改变探测：隐藏时 `toolchain_probe` 照常跑，iOS 的探测结果
 *   仍进 `targets`，重新勾选即恢复，无需重探；
 * - 存储缺失 / 非法 JSON / 结构不对 / `showIosCard` 不是 boolean /
 *   存储不可用时，一律回退默认显示，绝不因偏好损坏而丢卡片；
 * - 写存储失败时静默忽略（与 app.ts 的 `try { … } catch {}` 惯例一致），
 *   本次会话内的开关状态仍然生效。
 */
import { ref } from 'vue'
import type { Ref } from 'vue'

/** 偏好存储键：带 `marguerite.` 前缀与版本号，便于日后迁移。 */
export const TOOLCHAIN_DISPLAY_PREFS_KEY = 'marguerite.toolchain.display.v1'

export interface ToolchainDisplayPrefs {
  /** 是否渲染 iOS 目标卡片。默认 true。 */
  showIosCard: boolean
}

export const DEFAULT_TOOLCHAIN_DISPLAY_PREFS: ToolchainDisplayPrefs = {
  showIosCard: true,
}

/** 可注入的最小存储面：只用 get/set，便于单测用假存储。 */
export type ToolchainDisplayPrefsStorage = Pick<Storage, 'getItem' | 'setItem'>

function defaultStorage(): ToolchainDisplayPrefsStorage | null {
  try {
    const storage = (globalThis as { localStorage?: ToolchainDisplayPrefsStorage }).localStorage
    return storage ?? null
  } catch {
    return null
  }
}

/**
 * 把原始存储值解析为偏好。`null`（无记录）、非法 JSON、非对象、
 * `showIosCard` 不是 boolean 时一律回退默认显示。
 */
export function parseToolchainDisplayPrefs(raw: string | null): ToolchainDisplayPrefs {
  if (raw === null) return { ...DEFAULT_TOOLCHAIN_DISPLAY_PREFS }
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return { ...DEFAULT_TOOLCHAIN_DISPLAY_PREFS }
    }
    const showIosCard = (parsed as { showIosCard?: unknown }).showIosCard
    if (typeof showIosCard !== 'boolean') return { ...DEFAULT_TOOLCHAIN_DISPLAY_PREFS }
    return { showIosCard }
  } catch {
    return { ...DEFAULT_TOOLCHAIN_DISPLAY_PREFS }
  }
}

/** 读偏好：存储缺失或不可用时回退默认显示。 */
export function readToolchainDisplayPrefs(
  storage: ToolchainDisplayPrefsStorage | null = defaultStorage(),
): ToolchainDisplayPrefs {
  if (!storage) return { ...DEFAULT_TOOLCHAIN_DISPLAY_PREFS }
  try {
    return parseToolchainDisplayPrefs(storage.getItem(TOOLCHAIN_DISPLAY_PREFS_KEY))
  } catch {
    return { ...DEFAULT_TOOLCHAIN_DISPLAY_PREFS }
  }
}

/** 写偏好：存储不可用时静默忽略，不抛错。 */
export function writeToolchainDisplayPrefs(
  prefs: ToolchainDisplayPrefs,
  storage: ToolchainDisplayPrefsStorage | null = defaultStorage(),
): void {
  if (!storage) return
  try {
    storage.setItem(TOOLCHAIN_DISPLAY_PREFS_KEY, JSON.stringify(prefs))
  } catch {
    // Persistence is best-effort; the in-session state still applies.
  }
}

/**
 * 显示偏好 composable：`showIosCard` 为响应式开关，初始值来自存储；
 * `setShowIosCard` / `toggleIosCard` 同步更新状态与存储。
 */
export function useToolchainDisplayPrefs(
  storage: ToolchainDisplayPrefsStorage | null = defaultStorage(),
): {
  showIosCard: Ref<boolean>
  setShowIosCard: (value: boolean) => void
  toggleIosCard: () => void
} {
  const showIosCard = ref(readToolchainDisplayPrefs(storage).showIosCard)

  function setShowIosCard(value: boolean): void {
    showIosCard.value = value
    writeToolchainDisplayPrefs({ showIosCard: value }, storage)
  }

  function toggleIosCard(): void {
    setShowIosCard(!showIosCard.value)
  }

  return { showIosCard, setShowIosCard, toggleIosCard }
}
