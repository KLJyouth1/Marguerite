/**
 * 四栏外壳状态（Pinia setup store · M1 起规范位置为 `src/stores/`）。
 *
 * 设计纪律：
 *   · **每栏独立**：左 / 右 / 底各写各的 localStorage 键，任何一栏的数据损坏
 *     只回落该栏默认值，不牵连另外两栏。
 *   · **只读旧键迁移**：首读新键缺失时回退旧键（图标轨、左栏宽、右栏宽、
 *     右栏标签、右栏开关），迁移后不删除旧键；新键写坏时版本校验失败 → 回默认。
 *   · **偏好与生效分离**：这里只存偏好；窗口变小时的 clamp / 模态判定发生在
 *     `shellLayoutPlan()`（consumers 每次实时计算），store 不覆写偏好。
 *   · **跨会话持久化**：localStorage 为主，BroadcastChannel 只在浏览器侧启用，
 *     用于未来多主窗一致；收到远端消息只应用可见字段，不再回写（防回声）。
 *
 * M0 的路径 `composables/shell/shellLayoutStore.ts` 保留为 re-export 兼容层。
 */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import {
  SIDEBAR_DEFAULT_WIDTH,
  SIDEBAR_MAX_WIDTH,
  SIDEBAR_MIN_WIDTH,
  SIDEBAR_WIDTH_STORAGE_KEY,
  parseSidebarWidthPreference,
} from '@/utils/sidebarLayout'
import { WORKBENCH_DEFAULT_WIDTH, WORKBENCH_MIN_WIDTH } from '@/workbench/layout'
import {
  SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH,
  SHELL_RIGHT_INSPECTOR_MAX_WIDTH,
  SHELL_RIGHT_INSPECTOR_MIN_WIDTH,
  shellDockCycle,
  shellInspectorWidth,
} from '@/composables/shell/shellLayout'

/* ─── 存储键（规格 §7.2 的单一事实源） ─── */

export const SHELL_LAYOUT_STORAGE_VERSION = 1
export const SHELL_LEFT_STORAGE_KEY = 'marguerite.shell.left.v1'
export const SHELL_RIGHT_STORAGE_KEY = 'marguerite.shell.right.v1'
export const SHELL_DOCK_STORAGE_KEY = 'marguerite.shell.dock.v1'
export const SHELL_LAYOUT_CHANNEL = 'marguerite.shell.layout'

/** 旧键（只读，不删除）。 */
export const LEGACY_LEFT_ICON_RAIL_KEY = 'marguerite.sidebar.iconRail.v1'
export const LEGACY_RIGHT_PANEL_WIDTH_KEY = 'marguerite.layout.rightPanelWidth'
export const LEGACY_RIGHT_TABS_KEY = 'marguerite-right-sidebar-tabs'
export const LEGACY_RIGHT_OPEN_KEY = 'marguerite.chat.rightSidebarOpen'

/* ─── 类型 ─── */

export type ShellLeftPreferenceMode = 'expanded' | 'icons' | 'hidden'
export type ShellLeftLastMode = 'expanded' | 'icons'
export type ShellInspectorTab = 'context' | 'files' | 'changes' | 'evidence'
export type ShellDockTab = 'terminal' | 'logs' | 'queue'
export type ShellRightPanel = 'inspector' | 'workbench'

export interface ShellLeftState {
  version: 1
  mode: ShellLeftPreferenceMode
  lastMode: ShellLeftLastMode
  width: number
}

export interface ShellRightState {
  version: 1
  open: boolean
  width: number
  tab: ShellInspectorTab
  panel: ShellRightPanel
  workbenchWidth: number
}

export interface ShellDockState {
  version: 1
  mode: 'hidden' | 'compact' | 'expanded'
  tab: ShellDockTab
}

type ShellBroadcast = {
  origin: string
  left: ShellLeftState
  right: ShellRightState
  dock: ShellDockState
}

/* ─── 存储读写（全部 best-effort，失败不阻塞交互） ─── */

function storage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    return null
  }
}

function readRaw(key: string): string | null {
  try {
    return storage()?.getItem(key) ?? null
  } catch {
    return null
  }
}

function readJson(key: string): unknown {
  const raw = readRaw(key)
  if (!raw) return null
  try {
    return JSON.parse(raw) as unknown
  } catch {
    return null
  }
}

function writeJson(key: string, value: unknown): boolean {
  try {
    const target = storage()
    if (!target) return false
    target.setItem(key, JSON.stringify(value))
    return true
  } catch {
    return false
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value)
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value)
}

function clampLeftWidth(value: number): number {
  return Math.min(
    SIDEBAR_MAX_WIDTH,
    Math.max(SIDEBAR_MIN_WIDTH, Math.round(value)),
  )
}

/* ─── 校验 + 默认值 ─── */

function defaultLeft(): ShellLeftState {
  return {
    version: SHELL_LAYOUT_STORAGE_VERSION,
    mode: 'expanded',
    lastMode: 'expanded',
    width: SIDEBAR_DEFAULT_WIDTH,
  }
}

function defaultRight(): ShellRightState {
  return {
    version: SHELL_LAYOUT_STORAGE_VERSION,
    open: false,
    width: SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH,
    tab: 'context',
    panel: 'inspector',
    workbenchWidth: WORKBENCH_DEFAULT_WIDTH,
  }
}

function defaultDock(): ShellDockState {
  return {
    version: SHELL_LAYOUT_STORAGE_VERSION,
    mode: 'compact',
    tab: 'terminal',
  }
}

function isLeftMode(value: unknown): value is ShellLeftPreferenceMode {
  return value === 'expanded' || value === 'icons' || value === 'hidden'
}

function isLeftLastMode(value: unknown): value is ShellLeftLastMode {
  return value === 'expanded' || value === 'icons'
}

const INSPECTOR_TABS: readonly ShellInspectorTab[] = ['context', 'files', 'changes', 'evidence']

function isInspectorTab(value: unknown): value is ShellInspectorTab {
  return typeof value === 'string' && (INSPECTOR_TABS as readonly string[]).includes(value)
}

function isRightPanel(value: unknown): value is ShellRightPanel {
  return value === 'inspector' || value === 'workbench'
}

const DOCK_TABS: readonly ShellDockTab[] = ['terminal', 'logs', 'queue']

function isDockTab(value: unknown): value is ShellDockTab {
  return typeof value === 'string' && (DOCK_TABS as readonly string[]).includes(value)
}

function isDockMode(value: unknown): value is ShellDockState['mode'] {
  return value === 'hidden' || value === 'compact' || value === 'expanded'
}

/* ─── 迁移映射 ─── */

/** 旧右栏标签（tasks / tree / changes / …）→ 检查器四主标签。 */
export function migrateInspectorTab(active: unknown): ShellInspectorTab {
  if (active === 'tree') return 'files'
  if (active === 'changes') return 'changes'
  // 旧「任务」轴就是新的「证据」主标签（同一份工具/思考执行流）。
  if (active === 'tasks' || active === 'artifacts' || active === 'subagents') return 'evidence'
  return 'context'
}

function legacyRightWidth(): number {
  const raw = readRaw(LEGACY_RIGHT_PANEL_WIDTH_KEY)
  if (raw === null || raw.trim() === '') return SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH
  const parsed = Number(raw)
  if (!Number.isFinite(parsed)) return SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH
  // 旧默认 300 是迁移值：保留用户的 300，不擅自抬到 340。
  return Math.min(
    SHELL_RIGHT_INSPECTOR_MAX_WIDTH,
    Math.max(SHELL_RIGHT_INSPECTOR_MIN_WIDTH, Math.round(parsed)),
  )
}

function legacyInspectorTab(): ShellInspectorTab {
  const parsed = readJson(LEGACY_RIGHT_TABS_KEY)
  if (!isRecord(parsed)) return 'context'
  return migrateInspectorTab(parsed.active)
}

/* ─── Hydrate ─── */

function hydrateLeft(): ShellLeftState {
  const parsed = readJson(SHELL_LEFT_STORAGE_KEY)
  if (
    isRecord(parsed)
    && parsed.version === SHELL_LAYOUT_STORAGE_VERSION
    && isLeftMode(parsed.mode)
    && isLeftLastMode(parsed.lastMode)
    && isFiniteNumber(parsed.width)
  ) {
    return {
      version: SHELL_LAYOUT_STORAGE_VERSION,
      mode: parsed.mode,
      lastMode: parsed.lastMode,
      width: clampLeftWidth(parsed.width),
    }
  }
  // 新键缺失/损坏 → 只读旧键迁移。旧 sidebarOpen 是内存态，无法迁移，默认展开。
  const iconRail = readRaw(LEGACY_LEFT_ICON_RAIL_KEY) === '1'
  const width = clampLeftWidth(
    parseSidebarWidthPreference(readRaw(SIDEBAR_WIDTH_STORAGE_KEY)).width,
  )
  return {
    version: SHELL_LAYOUT_STORAGE_VERSION,
    mode: iconRail ? 'icons' : 'expanded',
    lastMode: iconRail ? 'icons' : 'expanded',
    width,
  }
}

function hydrateRight(): ShellRightState {
  const parsed = readJson(SHELL_RIGHT_STORAGE_KEY)
  if (
    isRecord(parsed)
    && parsed.version === SHELL_LAYOUT_STORAGE_VERSION
    && typeof parsed.open === 'boolean'
    && isFiniteNumber(parsed.width)
    && isInspectorTab(parsed.tab)
    && isRightPanel(parsed.panel)
  ) {
    return {
      version: SHELL_LAYOUT_STORAGE_VERSION,
      open: parsed.open,
      width: shellInspectorWidth(parsed.width),
      tab: parsed.tab,
      panel: parsed.panel,
      workbenchWidth: isFiniteNumber(parsed.workbenchWidth)
        ? Math.max(WORKBENCH_MIN_WIDTH, Math.round(parsed.workbenchWidth))
        : WORKBENCH_DEFAULT_WIDTH,
    }
  }
  return {
    ...defaultRight(),
    // 旧 ChatView 的右栏开关（浏览器本地键）只读回退；新键存在后不再看它。
    open: readRaw(LEGACY_RIGHT_OPEN_KEY) === '1',
    width: legacyRightWidth(),
    tab: legacyInspectorTab(),
  }
}

function hydrateDock(): ShellDockState {
  const parsed = readJson(SHELL_DOCK_STORAGE_KEY)
  if (
    isRecord(parsed)
    && parsed.version === SHELL_LAYOUT_STORAGE_VERSION
    && isDockMode(parsed.mode)
    && isDockTab(parsed.tab)
  ) {
    return {
      version: SHELL_LAYOUT_STORAGE_VERSION,
      mode: parsed.mode,
      tab: parsed.tab,
    }
  }
  return defaultDock()
}

/* ─── Store ─── */

export const useShellLayoutStore = defineStore('shell-layout', () => {
  const initialLeft = hydrateLeft()
  const initialRight = hydrateRight()
  const initialDock = hydrateDock()

  const leftMode = ref<ShellLeftPreferenceMode>(initialLeft.mode)
  const leftLastMode = ref<ShellLeftLastMode>(initialLeft.lastMode)
  const leftWidth = ref(initialLeft.width)
  // 抽屉开合是 per-window UI 状态：不持久化，也绝不自动打开。
  const leftDrawerOpen = ref(false)

  const rightOpen = ref(initialRight.open)
  const rightWidth = ref(initialRight.width)
  const rightTab = ref<ShellInspectorTab>(initialRight.tab)
  const rightPanel = ref<ShellRightPanel>(initialRight.panel)
  const workbenchWidth = ref(initialRight.workbenchWidth)

  const dockMode = ref<ShellDockState['mode']>(initialDock.mode)
  const dockTab = ref<ShellDockTab>(initialDock.tab)

  /* ── 上下两向浮层（per-window UI 状态，不持久化） ──────────────────────
   *
   * 互斥规则（M2 落地，必须与右槽/底栏三态一起读）：
   *   1. `bottomSheetOpen` 是**底部上拉大面板**：只以 compact(32) 底栏为锚点。
   *      打开时先把 hidden/expanded 收成 compact；右槽检查器（docked 或 modal）
   *      同时关闭。底栏 hidden/expanded 一旦发生，bottom 自动关闭。
   *   2. `topSheetOpen` 是**顶部下拉通知/状态**：非模态、只占对话列左侧，
   *      不覆盖右槽与底栏；但它与 bottom 互斥，且打开时右槽关闭，保证
   *      「同一时刻最多一个 shell 浮层」。
   *   3. 右槽重新打开（setRightOpen/openInspector/upgradeToWorkbench）会关闭
   *      两个浮层；这是比“允许并存”更可预测的单一规则，避免两套遮罩。
   *   4. 浮层只影响可见性，不写 localStorage；刷新/切会话不会自动弹出。
   */
  const bottomSheetOpen = ref(false)
  const topSheetOpen = ref(false)

  function closeShellSheets() {
    bottomSheetOpen.value = false
    topSheetOpen.value = false
  }

  /* 广播：只有浏览器侧启用；Node 单测与 SSR 直接跳过。 */
  const origin = `shell-${Math.random().toString(36).slice(2)}`
  let channel: BroadcastChannel | null = null
  const broadcastEnabled = computed(() =>
    typeof window !== 'undefined' && typeof BroadcastChannel !== 'undefined')

  function snapshotLeft(): ShellLeftState {
    return {
      version: SHELL_LAYOUT_STORAGE_VERSION,
      mode: leftMode.value,
      lastMode: leftLastMode.value,
      width: leftWidth.value,
    }
  }

  function snapshotRight(): ShellRightState {
    return {
      version: SHELL_LAYOUT_STORAGE_VERSION,
      open: rightOpen.value,
      width: rightWidth.value,
      tab: rightTab.value,
      panel: rightPanel.value,
      workbenchWidth: workbenchWidth.value,
    }
  }

  function snapshotDock(): ShellDockState {
    return {
      version: SHELL_LAYOUT_STORAGE_VERSION,
      mode: dockMode.value,
      tab: dockTab.value,
    }
  }

  function broadcast() {
    if (!broadcastEnabled.value) return
    try {
      if (!channel) channel = new BroadcastChannel(SHELL_LAYOUT_CHANNEL)
    } catch {
      channel = null
      return
    }
    const message: ShellBroadcast = {
      origin,
      left: snapshotLeft(),
      right: snapshotRight(),
      dock: snapshotDock(),
    }
    try {
      channel.postMessage(message)
    } catch {
      /* 广播失败只影响多窗同步，本窗状态已生效 */
    }
  }

  function persistLeft() {
    writeJson(SHELL_LEFT_STORAGE_KEY, snapshotLeft())
  }

  function persistRight() {
    writeJson(SHELL_RIGHT_STORAGE_KEY, snapshotRight())
  }

  function persistDock() {
    writeJson(SHELL_DOCK_STORAGE_KEY, snapshotDock())
  }

  function commitLeft() {
    persistLeft()
    broadcast()
  }

  function commitRight() {
    persistRight()
    broadcast()
  }

  function commitDock() {
    persistDock()
    broadcast()
  }

  /* ── 左栏 ── */

  function setLeftMode(mode: ShellLeftPreferenceMode) {
    if (mode === leftMode.value) return
    if (mode === 'hidden' && leftMode.value !== 'hidden') {
      leftLastMode.value = leftMode.value === 'icons' ? 'icons' : 'expanded'
    }
    if (mode !== 'hidden') leftLastMode.value = mode
    leftMode.value = mode
    commitLeft()
  }

  /** Ctrl+B：hidden ↔ 上次状态（桌面语义；手机由调用方改开抽屉）。 */
  function toggleLeft() {
    setLeftMode(leftMode.value === 'hidden' ? leftLastMode.value : 'hidden')
  }

  /** 图标轨开关：expanded ↔ icons；从 hidden 进入时直接落 icons。 */
  function setLeftIconRail(on: boolean) {
    setLeftMode(on ? 'icons' : 'expanded')
  }

  function toggleLeftIconRail() {
    setLeftIconRail(leftMode.value !== 'icons')
  }

  function setLeftWidth(width: number) {
    const next = clampLeftWidth(width)
    if (next === leftWidth.value) return
    leftWidth.value = next
    commitLeft()
  }

  function setLeftDrawerOpen(open: boolean) {
    leftDrawerOpen.value = Boolean(open)
  }

  function toggleLeftDrawer() {
    leftDrawerOpen.value = !leftDrawerOpen.value
  }

  /* ── 右栏 ── */

  function setRightOpen(open: boolean) {
    const next = Boolean(open)
    if (next === rightOpen.value) return
    // 右槽与上下浮层同一时刻只允许一个：打开右槽先撤掉两个浮层。
    if (next) closeShellSheets()
    rightOpen.value = next
    // 关闭工作台 = 回落检查器，但保留检查器的宽度与标签偏好。
    if (!next && rightPanel.value === 'workbench') rightPanel.value = 'inspector'
    commitRight()
  }

  function toggleRight() {
    setRightOpen(!rightOpen.value)
  }

  /**
   * 打开检查器（若当前是宽工作台则先切回检查器，供 ChatView 收起工作台后使用）。
   * 不触碰宽度 / 标签偏好。
   */
  function openInspector() {
    const changed = rightPanel.value !== 'inspector' || !rightOpen.value
    if (changed) closeShellSheets()
    rightPanel.value = 'inspector'
    rightOpen.value = true
    if (changed) commitRight()
  }

  function setRightWidth(width: number) {
    const next = shellInspectorWidth(width)
    if (next === rightWidth.value) return
    rightWidth.value = next
    commitRight()
  }

  function setRightTab(tab: ShellInspectorTab) {
    if (tab === rightTab.value) return
    rightTab.value = tab
    commitRight()
  }

  /** 检查器 → 宽工作台：同一右槽升级，保留标签与检查器宽度。 */
  function upgradeToWorkbench() {
    if (rightPanel.value === 'workbench' && rightOpen.value) return
    closeShellSheets()
    rightPanel.value = 'workbench'
    rightOpen.value = true
    commitRight()
  }

  /** 宽工作台 → 检查器：回落并恢复上次的标签与宽度（refs 未被覆写）。 */
  function collapseWorkbench() {
    if (rightPanel.value === 'inspector') return
    rightPanel.value = 'inspector'
    commitRight()
  }

  function setWorkbenchWidth(width: number) {
    const next = Number.isFinite(width)
      ? Math.max(WORKBENCH_MIN_WIDTH, Math.round(width))
      : WORKBENCH_DEFAULT_WIDTH
    if (next === workbenchWidth.value) return
    workbenchWidth.value = next
    commitRight()
  }

  /* ── 底栏 ── */

  function setDockMode(mode: ShellDockState['mode']) {
    if (mode === dockMode.value) return
    // 底栏离开 compact 就撤掉上拉面板：上拉面板只在 32px 底栏上做锚点，
    // 避免 200px 底栏 + 大面板同时占据内容区。
    if (mode !== 'compact' && bottomSheetOpen.value) bottomSheetOpen.value = false
    dockMode.value = mode
    commitDock()
  }

  function cycleDock() {
    setDockMode(shellDockCycle(dockMode.value))
  }

  function setDockTab(tab: ShellDockTab) {
    if (tab === dockTab.value) return
    dockTab.value = tab
    commitDock()
  }

  /* ── 上下两向浮层 ── */

  function dismissRightForSheet() {
    if (!rightOpen.value) return
    rightOpen.value = false
    if (rightPanel.value === 'workbench') rightPanel.value = 'inspector'
    commitRight()
  }

  /**
   * 打开底部上拉面板。
   *
   * 顺序很重要：先撤顶部下拉 → 再让右槽退场 → 最后把底栏收敛到 compact。
   * 这样三个「同一时刻只能有一个」的约束在任何中间帧都成立，不会出现
   * 右槽 + 大面板或 200px 底栏 + 大面板的瞬态。
   */
  function openBottomSheet() {
    topSheetOpen.value = false
    dismissRightForSheet()
    if (dockMode.value !== 'compact') {
      dockMode.value = 'compact'
      commitDock()
    }
    bottomSheetOpen.value = true
  }

  function closeBottomSheet() {
    bottomSheetOpen.value = false
  }

  function toggleBottomSheet() {
    if (bottomSheetOpen.value) closeBottomSheet()
    else openBottomSheet()
  }

  /** 打开顶部下拉；非模态，但同样让右槽与底部大面板退场。 */
  function openTopSheet() {
    bottomSheetOpen.value = false
    dismissRightForSheet()
    topSheetOpen.value = true
  }

  function closeTopSheet() {
    topSheetOpen.value = false
  }

  function toggleTopSheet() {
    if (topSheetOpen.value) closeTopSheet()
    else openTopSheet()
  }

  /* ── 重置 ── */

  /**
   * 重置四栏布局：左 260 / 展开，右关闭 / 340 / 检查器 / context，
   * 底栏 compact / terminal。写入默认 envelopes（而不是删除新键）——这样
   * 「旧键迁移」不会在下次冷启动时把已重置的布局又拉回去。
   * 快捷键属于键盘偏好，不在此重置（规格 §7.3）。
   */
  function resetLayout() {
    const left = defaultLeft()
    const right = defaultRight()
    const dock = defaultDock()

    closeShellSheets()

    leftMode.value = left.mode
    leftLastMode.value = left.lastMode
    leftWidth.value = left.width
    leftDrawerOpen.value = false

    rightOpen.value = right.open
    rightWidth.value = right.width
    rightTab.value = right.tab
    rightPanel.value = right.panel
    workbenchWidth.value = right.workbenchWidth

    dockMode.value = dock.mode
    dockTab.value = dock.tab

    persistLeft()
    persistRight()
    persistDock()
    broadcast()
  }

  /** 关闭 BroadcastChannel（应用退出 / 测试清理时调用）。 */
  function stopSync() {
    if (!channel) return
    try {
      channel.close()
    } catch {
      /* ignore */
    }
    channel = null
  }

  /* 远端状态只应用可见字段；不写盘、不再广播（防回声）。 */
  if (broadcastEnabled.value) {
    try {
      channel = new BroadcastChannel(SHELL_LAYOUT_CHANNEL)
      channel.onmessage = (event: MessageEvent<ShellBroadcast>) => {
        const message = event.data
        if (!message || message.origin === origin) return
        const left = message.left
        if (
          left
          && left.version === SHELL_LAYOUT_STORAGE_VERSION
          && isLeftMode(left.mode)
          && isLeftLastMode(left.lastMode)
          && isFiniteNumber(left.width)
        ) {
          leftMode.value = left.mode
          leftLastMode.value = left.lastMode
          leftWidth.value = clampLeftWidth(left.width)
        }
        const right = message.right
        if (right && right.version === SHELL_LAYOUT_STORAGE_VERSION) {
          rightOpen.value = Boolean(right.open)
          rightWidth.value = shellInspectorWidth(right.width)
          rightTab.value = isInspectorTab(right.tab) ? right.tab : 'context'
          rightPanel.value = isRightPanel(right.panel) ? right.panel : 'inspector'
          if (isFiniteNumber(right.workbenchWidth)) {
            workbenchWidth.value = Math.max(WORKBENCH_MIN_WIDTH, Math.round(right.workbenchWidth))
          }
        }
        const dock = message.dock
        if (dock && dock.version === SHELL_LAYOUT_STORAGE_VERSION) {
          dockMode.value = isDockMode(dock.mode) ? dock.mode : 'compact'
          dockTab.value = isDockTab(dock.tab) ? dock.tab : 'terminal'
        }
      }
    } catch {
      channel = null
    }
  }

  return {
    leftMode,
    leftLastMode,
    leftWidth,
    leftDrawerOpen,
    rightOpen,
    rightWidth,
    rightTab,
    rightPanel,
    workbenchWidth,
    dockMode,
    dockTab,
    bottomSheetOpen,
    topSheetOpen,
    setLeftMode,
    toggleLeft,
    setLeftIconRail,
    toggleLeftIconRail,
    setLeftWidth,
    setLeftDrawerOpen,
    toggleLeftDrawer,
    setRightOpen,
    toggleRight,
    openInspector,
    setRightWidth,
    setRightTab,
    upgradeToWorkbench,
    collapseWorkbench,
    setWorkbenchWidth,
    setDockMode,
    cycleDock,
    setDockTab,
    openBottomSheet,
    closeBottomSheet,
    toggleBottomSheet,
    openTopSheet,
    closeTopSheet,
    toggleTopSheet,
    resetLayout,
    stopSync,
  }
})
