/**
 * 四栏外壳布局推导（M0 · 纯函数，无 Vue / 无 DOM）。
 *
 * 输入是**容器实测宽高 + 各栏状态**，输出一份栅格方案；调用方（store /
 * DockHost / M2 的 App.vue）只消费结果，不再各自写断点。
 *
 * 三个关键纪律（与 sidebars-spec §2.3 / §3.3 / §4.3 对齐）：
 *   1. 右侧并排门槛是**推导值**，不是常数 924：
 *        splitThreshold = max(工作台最小宽 + 主列最小宽 + 留边,
 *                             主列最小宽 + 当前面板宽 + 留边)
 *      924 只是「检查器最窄 360（工作台最小宽）+ 560 + 4」的一个特例。
 *   2. 顶栏档位按**顶栏自身容器宽**（容器减左栏轨道）判定，不看视口宽。
 *   3. 底栏展开高度由「容器高 − 顶栏高 − 内容最小高」反推；不足时压缩或拒绝，
 *      绝不用 CSS 的最小高度去硬压。
 */
import {
  SIDEBAR_DEFAULT_WIDTH,
  SIDEBAR_DRAWER_MAX_VIEWPORT_WIDTH,
  SIDEBAR_DRAWER_WIDTH,
  SIDEBAR_MAX_WIDTH,
  SIDEBAR_MIN_WIDTH,
  sidebarDynamicMax,
} from '@/utils/sidebarLayout'
import {
  WORKBENCH_DEFAULT_WIDTH,
  WORKBENCH_MIN_WIDTH,
} from '@/workbench/layout'

/* ─── 常量（每个都有出处，不是拍脑袋的断点） ─── */

/** ≤768 视为手机：左栏转抽屉、主列下限降到 360、右栏一律模态。 */
export const SHELL_PHONE_MAX_WIDTH = SIDEBAR_DRAWER_MAX_VIEWPORT_WIDTH

/** 图标轨宽度（现有 `.sidebar--icons` 的实际值）。 */
export const SHELL_LEFT_ICON_RAIL_WIDTH = 64

/** 桌面主列最小宽（聊天列下限的单一事实源；chatColumnLayout 从这里再导出）。 */
export const SHELL_MAIN_MIN_WIDTH = 560

/** 栏与内容之间的留边，参与并排门槛推导。 */
export const SHELL_COLUMN_EDGE = 4

/** 右检查器宽度区间（规格 §2.2：300–420，默认 340）。 */
export const SHELL_RIGHT_INSPECTOR_MIN_WIDTH = 300
export const SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH = 340
export const SHELL_RIGHT_INSPECTOR_MAX_WIDTH = 420

/**
 * 顶栏档位：full > 1080；compact ≤1080；ultra ≤480。高度 52 / 48 / 40。
 *
 * 2026-11-02：full 门槛从 820 抬到 1080。1024×550 实测时左栏自动收成图标轨，
 * 顶栏容器宽 960 —— 若仍判 full，会把 12 个元素（模式徽标 / 音乐 / 语言 / 主题 /
 * 状态带 / 窗口动作…）全部摊开，拥挤且与「更多」菜单重复。抬到 1080 后，
 * 1024 与 1280（左栏展开时容器 1020）都进入 compact，按优先级折叠进「更多」。
 */
export const SHELL_TOPBAR_FULL_MAX_WIDTH = 1080
export const SHELL_TOPBAR_ULTRA_MAX_WIDTH = 480
export const SHELL_TOPBAR_FULL_HEIGHT = 52
export const SHELL_TOPBAR_COMPACT_HEIGHT = 48
export const SHELL_TOPBAR_ULTRA_HEIGHT = 40

/** 底栏三态高度（hidden / compact / expanded），以及压缩下限。 */
export const SHELL_DOCK_HIDDEN_HEIGHT = 0
export const SHELL_DOCK_COMPACT_HEIGHT = 32
export const SHELL_DOCK_EXPANDED_HEIGHT = 200
export const SHELL_DOCK_MIN_EXPANDED_HEIGHT = 120

/** 展开底栏时必须给主内容留出的最小高度（手机 360，桌面 480）。 */
export const SHELL_CONTENT_MIN_HEIGHT_DESKTOP = 480
export const SHELL_CONTENT_MIN_HEIGHT_PHONE = 360

/**
 * 右槽并排的绝对下限 = 主列最小宽 + 检查器最宽 + 留边。
 *
 * 2026-11-02：从 924（工作台最小宽 360 + 560 + 4）抬到 984（560 + 420 + 4）。
 * 1024×550 实测：左栏自动收成 64px 图标轨后，聊天帧宽 960 —— 按 924 会判定
 * 并排，右侧检查器把聊天列压到 620。现场要求窄视口右槽走抽屉，所以并排门槛
 * 统一按「检查器最宽 420」预留聊天列下限：984 以下一律模态抽屉，1280（左栏
 * 展开后可用 1020）与 1440（1180）仍并排。
 */
export const SHELL_RIGHT_SLOT_MIN_DOCK_WIDTH = SHELL_MAIN_MIN_WIDTH
  + SHELL_RIGHT_INSPECTOR_MAX_WIDTH
  + SHELL_COLUMN_EDGE

/* ─── 类型 ─── */

export type ShellLeftMode = 'expanded' | 'icons' | 'hidden' | 'drawer'
export type ShellRightPlacement = 'closed' | 'docked' | 'modal'
export type ShellRightPanelKind = 'inspector' | 'workbench'
export type ShellTopbarTier = 'full' | 'compact' | 'ultra'
export type ShellDockMode = 'hidden' | 'compact' | 'expanded'

export interface ShellLayoutInput {
  /** 外壳容器（不是视口）的实测宽度。 */
  containerWidth: number
  /** 外壳容器（不是视口）的实测高度。 */
  containerHeight: number
  /** 左栏已保存的模式；手机由本函数强制改为 drawer。 */
  leftMode?: Exclude<ShellLeftMode, 'drawer'>
  /** 左栏宽度偏好（会被动态上限收敛，不改写偏好）。 */
  leftWidth?: number
  /** 抽屉是否展开（仅手机有意义，属 per-window UI 状态）。 */
  leftDrawerOpen?: boolean
  /** 右槽是否打开。 */
  rightOpen?: boolean
  /** 右槽面板类型：检查器（300–420）或宽工作台（≥360）。 */
  rightKind?: ShellRightPanelKind
  /** 右槽宽度偏好。 */
  rightWidth?: number
  /** 底栏状态。 */
  dockMode?: ShellDockMode
  /** 底栏展开目标高度（默认 200，规格是固定值，仅供测试/调参）。 */
  dockExpandedHeight?: number
  /** 触控优先（粗指针）设备：左栏转抽屉。 */
  coarseOnly?: boolean
}

export interface ShellDockPlan {
  /** 调用方请求的状态。 */
  requestedMode: ShellDockMode
  /** 实际生效的状态（展开被拒时回落 compact）。 */
  effectiveMode: ShellDockMode
  /** 生效高度：0 / 32 / 200 / 压缩值。 */
  height: number
  /** 主内容最小高度（手机 360，桌面 480）。 */
  contentMinHeight: number
  /** 容器能给出的最大底栏高度。 */
  maxHeight: number
  /** 是否因高度不足而压缩（120 ≤ maxHeight < 200）。 */
  compressed: boolean
  /** 是否因高度不足而拒绝展开（maxHeight < 120）。 */
  refused: boolean
  /** 底栏之外的主内容高度。 */
  contentHeight: number
}

export interface ShellLayoutPlan {
  containerWidth: number
  containerHeight: number
  phone: boolean
  leftMode: ShellLeftMode
  /** 左栏实际占用的面板宽（抽屉态是抽屉宽，但轨道仍为 0）。 */
  leftPanelWidth: number
  /** 左栏在栅格里占的轨道宽（抽屉/隐藏=0，图标轨=64）。 */
  leftTrackWidth: number
  leftInert: boolean
  leftDrawerOpen: boolean
  /** 顶栏可用的宽度 = 容器宽 − 左栏轨道。 */
  availableWidth: number
  rightOpen: boolean
  rightKind: ShellRightPanelKind
  /** 右槽面板宽（已按类型收敛，不改写偏好）。 */
  rightPanelWidth: number
  rightPlacement: ShellRightPlacement
  /** 右槽在栅格里占的轨道宽（仅并排时 >0）。 */
  rightTrackWidth: number
  /** 当前面板宽对应的并排门槛。 */
  splitThreshold: number
  /** 主列宽度（栅格剩余给内容的宽）。 */
  mainWidth: number
  /** 模态宽 = min(面板偏好, 容器宽 − 24)。 */
  modalWidth: number
  topbarWidth: number
  topbarTier: ShellTopbarTier
  topbarHeight: number
  dockMode: ShellDockMode
  dockHeight: number
  dockExpanded: boolean
  dockCompressed: boolean
  dockRefused: boolean
  contentMinHeight: number
  maxDockHeight: number
  contentHeight: number
}

/* ─── 基础工具 ─── */

function finite(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.max(0, value) : 0
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.min(maximum, Math.max(minimum, value))
}

/* ─── 推导函数 ─── */

/**
 * 右侧并排门槛：面板越宽，门槛越高。
 * 924 不是硬编码断点，而是 panel = 360（工作台最小宽）时的结果。
 */
export function shellSplitThreshold(panelWidth: number): number {
  const panel = finite(panelWidth)
  return Math.max(
    SHELL_RIGHT_SLOT_MIN_DOCK_WIDTH,
    SHELL_MAIN_MIN_WIDTH + panel + SHELL_COLUMN_EDGE,
  )
}

/** 检查器宽度收敛到 300–420；NaN / 非法值回落 340。 */
export function shellInspectorWidth(preferred: number): number {
  const value = Number.isFinite(preferred)
    ? Math.round(preferred)
    : SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH
  return clamp(
    value,
    SHELL_RIGHT_INSPECTOR_MIN_WIDTH,
    SHELL_RIGHT_INSPECTOR_MAX_WIDTH,
  )
}

/**
 * 工作台宽度：≥360，且不超过「可用宽 − 主列 560 − 留边」与 70% 可用宽的较小者。
 * 若可用宽连 360 都放不下，就保留 360 —— 此时门槛必然高于可用宽，右槽走模态，
 * 模态再按容器宽收窄；不能为了塞进并排而把工作台压到不可用。
 */
export function shellWorkbenchWidth(preferred: number, availableWidth: number): number {
  const available = finite(availableWidth)
  const value = Number.isFinite(preferred) ? Math.round(preferred) : WORKBENCH_DEFAULT_WIDTH
  const keepOutMax = available - SHELL_MAIN_MIN_WIDTH - SHELL_COLUMN_EDGE
  const ratioMax = Math.round(available * 0.7)
  const maximum = Math.max(WORKBENCH_MIN_WIDTH, Math.min(ratioMax, keepOutMax))
  return clamp(value, WORKBENCH_MIN_WIDTH, maximum)
}

/** 顶栏档位按**顶栏容器宽**判定（左栏 260 时 1024 视口的顶栏只有 764）。 */
export function shellTopbarTier(containerWidth: number): ShellTopbarTier {
  const width = finite(containerWidth)
  if (width > SHELL_TOPBAR_FULL_MAX_WIDTH) return 'full'
  if (width > SHELL_TOPBAR_ULTRA_MAX_WIDTH) return 'compact'
  return 'ultra'
}

export function shellTopbarHeight(tier: ShellTopbarTier): number {
  if (tier === 'full') return SHELL_TOPBAR_FULL_HEIGHT
  if (tier === 'compact') return SHELL_TOPBAR_COMPACT_HEIGHT
  return SHELL_TOPBAR_ULTRA_HEIGHT
}

/** Ctrl+J 三态循环：hidden → compact → expanded → hidden。 */
export function shellDockCycle(mode: ShellDockMode): ShellDockMode {
  if (mode === 'hidden') return 'compact'
  if (mode === 'compact') return 'expanded'
  return 'hidden'
}

/**
 * 底栏高度保护：
 *   maxHeight ≥ 目标(200)      → 目标高
 *   120 ≤ maxHeight < 目标     → 压缩到 maxHeight（标注「受限」）
 *   maxHeight < 120            → 拒绝展开，保持 32
 */
export function shellDockPlan(input: {
  containerWidth: number
  containerHeight: number
  topbarHeight: number
  mode?: ShellDockMode
  expandedHeight?: number
}): ShellDockPlan {
  const containerWidth = finite(input.containerWidth)
  const containerHeight = finite(input.containerHeight)
  const topbarHeight = finite(input.topbarHeight)
  const requestedMode = input.mode ?? 'compact'
  const expandedHeight = Math.max(
    SHELL_DOCK_MIN_EXPANDED_HEIGHT,
    Number.isFinite(input.expandedHeight)
      ? Math.round(input.expandedHeight as number)
      : SHELL_DOCK_EXPANDED_HEIGHT,
  )
  const phone = containerWidth <= SHELL_PHONE_MAX_WIDTH
  const contentMinHeight = phone
    ? SHELL_CONTENT_MIN_HEIGHT_PHONE
    : SHELL_CONTENT_MIN_HEIGHT_DESKTOP
  const maxHeight = Math.max(0, containerHeight - topbarHeight - contentMinHeight)

  let effectiveMode: ShellDockMode = requestedMode
  let height = SHELL_DOCK_HIDDEN_HEIGHT
  let compressed = false
  let refused = false

  if (requestedMode === 'compact') {
    height = SHELL_DOCK_COMPACT_HEIGHT
  } else if (requestedMode === 'expanded') {
    if (maxHeight >= expandedHeight) {
      height = expandedHeight
    } else if (maxHeight >= SHELL_DOCK_MIN_EXPANDED_HEIGHT) {
      height = maxHeight
      compressed = true
    } else {
      height = SHELL_DOCK_COMPACT_HEIGHT
      refused = true
      effectiveMode = 'compact'
    }
  }

  return {
    requestedMode,
    effectiveMode,
    height,
    contentMinHeight,
    maxHeight,
    compressed,
    refused,
    contentHeight: Math.max(0, containerHeight - topbarHeight - height),
  }
}

/** 四栏方案。所有阈值都从当前输入推导，不看 `window.innerWidth`。 */
export function shellLayoutPlan(input: ShellLayoutInput): ShellLayoutPlan {
  const containerWidth = finite(input.containerWidth)
  const containerHeight = finite(input.containerHeight)
  const phone = containerWidth <= SHELL_PHONE_MAX_WIDTH || Boolean(input.coarseOnly)

  /* 左栏：手机强制抽屉；桌面按模式取轨道宽。 */
  const requestedLeftMode = input.leftMode ?? 'expanded'
  const leftMode: ShellLeftMode = phone ? 'drawer' : requestedLeftMode
  const leftDrawerOpen = phone ? Boolean(input.leftDrawerOpen) : false

  const leftPanelWidth = (() => {
    if (leftMode === 'drawer') {
      return Math.max(0, Math.min(SIDEBAR_DRAWER_WIDTH, containerWidth - 24))
    }
    if (leftMode === 'icons') return SHELL_LEFT_ICON_RAIL_WIDTH
    if (leftMode === 'hidden') return 0
    const preferred = Number.isFinite(input.leftWidth)
      ? Math.round(input.leftWidth as number)
      : SIDEBAR_DEFAULT_WIDTH
    const dynamicMax = Math.max(SIDEBAR_MIN_WIDTH, sidebarDynamicMax(containerWidth))
    return clamp(preferred, SIDEBAR_MIN_WIDTH, Math.min(SIDEBAR_MAX_WIDTH, dynamicMax))
  })()

  const leftTrackWidth = leftMode === 'expanded' || leftMode === 'icons'
    ? leftPanelWidth
    : 0
  const leftInert = leftMode === 'hidden' || (leftMode === 'drawer' && !leftDrawerOpen)

  /* 右槽：同一时刻只有一个面板；宽度按类型收敛后再推门槛。 */
  const availableWidth = Math.max(0, containerWidth - leftTrackWidth)
  const rightOpen = Boolean(input.rightOpen)
  const rightKind: ShellRightPanelKind = input.rightKind ?? 'inspector'
  const requestedPanelWidth = Number.isFinite(input.rightWidth)
    ? (input.rightWidth as number)
    : rightKind === 'workbench'
      ? WORKBENCH_DEFAULT_WIDTH
      : SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH
  const rightPanelWidth = rightKind === 'workbench'
    ? shellWorkbenchWidth(requestedPanelWidth, availableWidth)
    : shellInspectorWidth(requestedPanelWidth)
  const splitThreshold = shellSplitThreshold(rightPanelWidth)
  const rightPlacement: ShellRightPlacement = !rightOpen
    ? 'closed'
    : availableWidth >= splitThreshold
      ? 'docked'
      : 'modal'
  const rightTrackWidth = rightPlacement === 'docked' ? rightPanelWidth : 0
  const modalWidth = Math.max(
    0,
    Math.min(rightPanelWidth, containerWidth - 24),
  )

  /* 顶栏：容器宽 = 去掉左栏轨道后的宽。 */
  const topbarWidth = availableWidth
  const topbarTier = shellTopbarTier(topbarWidth)
  const topbarHeight = shellTopbarHeight(topbarTier)

  /* 底栏：由容器高反推，不用 CSS 硬压。 */
  const dock = shellDockPlan({
    containerWidth,
    containerHeight,
    topbarHeight,
    mode: input.dockMode ?? 'compact',
    expandedHeight: input.dockExpandedHeight,
  })

  return {
    containerWidth,
    containerHeight,
    phone,
    leftMode,
    leftPanelWidth,
    leftTrackWidth,
    leftInert,
    leftDrawerOpen,
    availableWidth,
    rightOpen,
    rightKind,
    rightPanelWidth,
    rightPlacement,
    rightTrackWidth,
    splitThreshold,
    mainWidth: Math.max(0, containerWidth - leftTrackWidth - rightTrackWidth),
    modalWidth,
    topbarWidth,
    topbarTier,
    topbarHeight,
    dockMode: dock.effectiveMode,
    dockHeight: dock.height,
    dockExpanded: dock.effectiveMode === 'expanded',
    dockCompressed: dock.compressed,
    dockRefused: dock.refused,
    contentMinHeight: dock.contentMinHeight,
    maxDockHeight: dock.maxHeight,
    contentHeight: dock.contentHeight,
  }
}
