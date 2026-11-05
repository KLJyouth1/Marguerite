/**
 * 四向侧栏 M0 · shellLayout 回归矩阵（对应规格 §9.4 的 R1–R10 可纯函数化部分）。
 * 每个断言的数字都能从输入推导出来，不依赖「写死的 924」。
 */
import { describe, expect, it } from 'vitest'
import { CHAT_MIN_COLUMN_WIDTH } from '@/composables/chat/chatColumnLayout'
import {
  SHELL_DOCK_COMPACT_HEIGHT,
  SHELL_DOCK_EXPANDED_HEIGHT,
  SHELL_DOCK_MIN_EXPANDED_HEIGHT,
  SHELL_LEFT_ICON_RAIL_WIDTH,
  SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH,
  SHELL_RIGHT_INSPECTOR_MAX_WIDTH,
  SHELL_RIGHT_SLOT_MIN_DOCK_WIDTH,
  SHELL_TOPBAR_COMPACT_HEIGHT,
  SHELL_TOPBAR_FULL_HEIGHT,
  SHELL_TOPBAR_ULTRA_HEIGHT,
  shellDockCycle,
  shellDockPlan,
  shellInspectorWidth,
  shellLayoutPlan,
  shellSplitThreshold,
  shellTopbarTier,
  shellWorkbenchWidth,
  type ShellLayoutInput,
  type ShellLayoutPlan,
} from './shellLayout'

function plan(overrides: Partial<ShellLayoutInput> = {}): ShellLayoutPlan {
  return shellLayoutPlan({
    containerWidth: 1440,
    containerHeight: 900,
    leftMode: 'expanded',
    leftWidth: 260,
    rightOpen: false,
    rightWidth: SHELL_RIGHT_INSPECTOR_DEFAULT_WIDTH,
    dockMode: 'compact',
    ...overrides,
  })
}

describe('阈值推导（不是常数 924）', () => {
  it('绝对下限由 主列最小宽 + 检查器最宽 + 留边 推导', () => {
    expect(SHELL_RIGHT_SLOT_MIN_DOCK_WIDTH).toBe(
      CHAT_MIN_COLUMN_WIDTH + SHELL_RIGHT_INSPECTOR_MAX_WIDTH + 4,
    )
    expect(SHELL_RIGHT_SLOT_MIN_DOCK_WIDTH).toBe(984)
  })

  it('门槛随当前面板宽增长，且永远预留主列 560 + 4px 留边', () => {
    expect(shellSplitThreshold(360)).toBe(984)
    expect(shellSplitThreshold(340)).toBe(984) // 低于下限时仍用下限
    expect(shellSplitThreshold(420)).toBe(984)
    expect(shellSplitThreshold(520)).toBe(1084)
    expect(shellSplitThreshold(700)).toBe(1264)
  })

  it('工作台宽度有下限 360，且不会为了塞进并排而压穿主列', () => {
    expect(shellWorkbenchWidth(520, 1180)).toBe(520)
    expect(shellWorkbenchWidth(520, 764)).toBe(360)
    expect(shellWorkbenchWidth(900, 1180)).toBe(616)
    expect(shellSplitThreshold(shellWorkbenchWidth(900, 1180))).toBe(1180)
  })

  it('检查器宽度收敛到 300–420，非法值回落 340', () => {
    expect(shellInspectorWidth(300)).toBe(300)
    expect(shellInspectorWidth(340)).toBe(340)
    expect(shellInspectorWidth(420)).toBe(420)
    expect(shellInspectorWidth(200)).toBe(300)
    expect(shellInspectorWidth(999)).toBe(420)
    expect(shellInspectorWidth(Number.NaN)).toBe(340)
  })
})

describe('R1–R3 · 1440×900 右槽并排', () => {
  it('R1 右 340：并排，主列 840 ≥ 560，门槛 984', () => {
    const result = plan({ rightOpen: true, rightWidth: 340 })
    expect(result.availableWidth).toBe(1180)
    expect(result.rightPlacement).toBe('docked')
    expect(result.rightTrackWidth).toBe(340)
    expect(result.splitThreshold).toBe(984)
    expect(result.mainWidth).toBe(840)
    expect(result.mainWidth).toBeGreaterThanOrEqual(CHAT_MIN_COLUMN_WIDTH)
  })

  it('R2 右 420：并排，主列 760 ≥ 560，门槛 984', () => {
    const result = plan({ rightOpen: true, rightWidth: 420 })
    expect(result.rightPlacement).toBe('docked')
    expect(result.splitThreshold).toBe(984)
    expect(result.mainWidth).toBe(760)
    expect(result.mainWidth).toBeGreaterThanOrEqual(CHAT_MIN_COLUMN_WIDTH)
  })

  it('R3 右槽升级工作台 520：并排，主列 660 ≥ 560，门槛 1084', () => {
    const result = plan({ rightOpen: true, rightKind: 'workbench', rightWidth: 520 })
    expect(result.rightPlacement).toBe('docked')
    expect(result.rightPanelWidth).toBe(520)
    expect(result.splitThreshold).toBe(1084)
    expect(result.mainWidth).toBe(660)
    expect(result.mainWidth).toBeGreaterThanOrEqual(CHAT_MIN_COLUMN_WIDTH)
  })
})

describe('R4–R5 · 中等宽度右槽强制模态', () => {
  it('R4 1180×820 右 340：可用 920 < 984 → 模态，主列保持 920', () => {
    const result = plan({ containerWidth: 1180, containerHeight: 820, rightOpen: true })
    expect(result.availableWidth).toBe(920)
    expect(result.rightPlacement).toBe('modal')
    expect(result.rightTrackWidth).toBe(0)
    expect(result.mainWidth).toBe(920)
  })

  it('R5 1024×768 右 340 → 模态；顶栏容器 764 → compact', () => {
    const result = plan({ containerWidth: 1024, containerHeight: 768, rightOpen: true })
    expect(result.availableWidth).toBe(764)
    expect(result.rightPlacement).toBe('modal')
    expect(result.mainWidth).toBe(764)
    expect(result.splitThreshold).toBe(984)
    expect(result.topbarTier).toBe('compact')
    expect(result.topbarHeight).toBe(SHELL_TOPBAR_COMPACT_HEIGHT)
  })

  it('R5 1024×768 右 420 → 模态；门槛 984', () => {
    const result = plan({ containerWidth: 1024, containerHeight: 768, rightOpen: true, rightWidth: 420 })
    expect(result.rightPlacement).toBe('modal')
    expect(result.splitThreshold).toBe(984)
    expect(result.mainWidth).toBe(764)
  })

  it('右栏关闭时不占轨道，主列用满可用宽', () => {
    const result = plan({ containerWidth: 1024, containerHeight: 768, rightOpen: false })
    expect(result.rightPlacement).toBe('closed')
    expect(result.rightTrackWidth).toBe(0)
    expect(result.mainWidth).toBe(764)
  })
})

describe('R8 · 390×780 手机档', () => {
  const result = plan({
    containerWidth: 390,
    containerHeight: 780,
    rightOpen: true,
    rightWidth: 340,
    dockMode: 'expanded',
  })

  it('左栏转 drawer（280，轨道 0），关闭时 inert', () => {
    expect(result.phone).toBe(true)
    expect(result.leftMode).toBe('drawer')
    expect(result.leftPanelWidth).toBe(280)
    expect(result.leftTrackWidth).toBe(0)
    expect(result.leftInert).toBe(true)
    expect(result.mainWidth).toBe(390)
  })

  it('抽屉打开后不再 inert', () => {
    const opened = plan({
      containerWidth: 390,
      containerHeight: 780,
      leftDrawerOpen: true,
    })
    expect(opened.leftDrawerOpen).toBe(true)
    expect(opened.leftInert).toBe(false)
  })

  it('右栏必为模态，宽 min(340, 390−24)=340', () => {
    expect(result.rightPlacement).toBe('modal')
    expect(result.rightPanelWidth).toBe(340)
    expect(result.modalWidth).toBe(340)
  })

  it('顶栏 390 → ultra（40px）', () => {
    expect(result.topbarTier).toBe('ultra')
    expect(result.topbarHeight).toBe(SHELL_TOPBAR_ULTRA_HEIGHT)
  })

  it('底栏 200 时主内容 540 ≥ 360', () => {
    expect(result.dockHeight).toBe(200)
    expect(result.contentMinHeight).toBe(360)
    expect(result.contentHeight).toBe(540)
    expect(result.contentHeight).toBeGreaterThanOrEqual(result.contentMinHeight)
  })
})

describe('R6–R7 · 底栏高度保护', () => {
  it('R6 1024×768 展开 200：主内容 520 ≥ 480', () => {
    const result = plan({
      containerWidth: 1024,
      containerHeight: 768,
      dockMode: 'expanded',
    })
    expect(result.dockMode).toBe('expanded')
    expect(result.dockHeight).toBe(SHELL_DOCK_EXPANDED_HEIGHT)
    expect(result.contentMinHeight).toBe(480)
    expect(result.maxDockHeight).toBe(240)
    expect(result.contentHeight).toBe(520)
    expect(result.contentHeight).toBeGreaterThanOrEqual(result.contentMinHeight)
  })

  it('R7 1024×600 展开被拒：maxDock 72 < 120，保持 32 并给出提示', () => {
    const result = plan({
      containerWidth: 1024,
      containerHeight: 600,
      dockMode: 'expanded',
    })
    expect(result.dockMode).toBe('compact')
    expect(result.dockHeight).toBe(SHELL_DOCK_COMPACT_HEIGHT)
    expect(result.dockRefused).toBe(true)
    expect(result.maxDockHeight).toBe(72)
  })
})

describe('底栏三态与压缩边界', () => {
  it('hidden / compact / expanded 高度精确 0 / 32 / 200', () => {
    const base = { containerWidth: 1440, containerHeight: 900, topbarHeight: SHELL_TOPBAR_FULL_HEIGHT }
    expect(shellDockPlan({ ...base, mode: 'hidden' }).height).toBe(0)
    expect(shellDockPlan({ ...base, mode: 'compact' }).height).toBe(32)
    expect(shellDockPlan({ ...base, mode: 'expanded' }).height).toBe(200)
  })

  it('maxDock 152（1024×680）→ 压缩到 152 并标注受限', () => {
    const result = shellDockPlan({
      containerWidth: 1024,
      containerHeight: 680,
      topbarHeight: SHELL_TOPBAR_COMPACT_HEIGHT,
      mode: 'expanded',
    })
    expect(result.maxHeight).toBe(152)
    expect(result.height).toBe(152)
    expect(result.compressed).toBe(true)
    expect(result.refused).toBe(false)
    expect(result.effectiveMode).toBe('expanded')
    expect(result.contentHeight).toBe(480)
  })

  it('120 是压缩下界：maxDock 120 → 压缩，119 → 拒绝', () => {
    const compressed = shellDockPlan({
      containerWidth: 1024,
      containerHeight: 648,
      topbarHeight: SHELL_TOPBAR_COMPACT_HEIGHT,
      mode: 'expanded',
    })
    expect(compressed.maxHeight).toBe(SHELL_DOCK_MIN_EXPANDED_HEIGHT)
    expect(compressed.height).toBe(SHELL_DOCK_MIN_EXPANDED_HEIGHT)
    expect(compressed.compressed).toBe(true)

    const refused = shellDockPlan({
      containerWidth: 1024,
      containerHeight: 647,
      topbarHeight: SHELL_TOPBAR_COMPACT_HEIGHT,
      mode: 'expanded',
    })
    expect(refused.maxHeight).toBe(119)
    expect(refused.refused).toBe(true)
    expect(refused.height).toBe(32)
    expect(refused.effectiveMode).toBe('compact')

    const boundary = shellDockPlan({
      containerWidth: 1024,
      containerHeight: 648,
      topbarHeight: SHELL_TOPBAR_COMPACT_HEIGHT,
      mode: 'expanded',
    })
    expect(boundary.maxHeight).toBe(120)
    expect(boundary.maxHeight).toBeGreaterThanOrEqual(SHELL_DOCK_MIN_EXPANDED_HEIGHT)
    expect(boundary.maxHeight).toBeLessThan(200)
  })

  it('Ctrl+J 循环 hidden → compact → expanded → hidden', () => {
    expect(shellDockCycle('hidden')).toBe('compact')
    expect(shellDockCycle('compact')).toBe('expanded')
    expect(shellDockCycle('expanded')).toBe('hidden')
  })
})

describe('R9–R10 · 顶栏档位按容器宽判定', () => {
  it('1440 左 260 → 顶栏容器 1180 → full（52px）', () => {
    const result = plan()
    expect(result.topbarWidth).toBe(1180)
    expect(result.topbarTier).toBe('full')
    expect(result.topbarHeight).toBe(SHELL_TOPBAR_FULL_HEIGHT)
  })

  it('1024 左 260 → 764 → compact；1024 图标轨 → 960 仍 compact（12 元素折进更多）', () => {
    const docked = plan({ containerWidth: 1024, containerHeight: 768 })
    expect(docked.topbarWidth).toBe(764)
    expect(docked.topbarTier).toBe('compact')

    const icons = plan({
      containerWidth: 1024,
      containerHeight: 768,
      leftMode: 'icons',
    })
    expect(icons.leftTrackWidth).toBe(SHELL_LEFT_ICON_RAIL_WIDTH)
    expect(icons.topbarWidth).toBe(960)
    expect(icons.topbarTier).toBe('compact')
  })

  it('1080 是 compact 上界（1081 → full），480 是 ultra 上界（481 → compact）', () => {
    expect(shellTopbarTier(1081)).toBe('full')
    expect(shellTopbarTier(1080)).toBe('compact')
    expect(shellTopbarTier(481)).toBe('compact')
    expect(shellTopbarTier(480)).toBe('ultra')
    expect(shellTopbarTier(390)).toBe('ultra')
    expect(shellTopbarTier(0)).toBe('ultra')
  })

  it('左栏隐藏后顶栏获得那部分宽度并重算档位（1024 仍 compact）', () => {
    const hidden = plan({ containerWidth: 1024, containerHeight: 768, leftMode: 'hidden' })
    expect(hidden.leftTrackWidth).toBe(0)
    expect(hidden.topbarWidth).toBe(1024)
    expect(hidden.topbarTier).toBe('compact')
  })
})

describe('左栏宽度收敛（不改写偏好）', () => {
  it('图标轨 64 / 隐藏 0', () => {
    const icons = plan({ leftMode: 'icons' })
    expect(icons.leftPanelWidth).toBe(64)
    expect(icons.leftTrackWidth).toBe(64)
    expect(icons.mainWidth).toBe(1376)

    const hidden = plan({ leftMode: 'hidden' })
    expect(hidden.leftPanelWidth).toBe(0)
    expect(hidden.leftTrackWidth).toBe(0)
  })

  it('1024 下偏好 480 被动态上限收敛到 324（偏好仍由 store 保存）', () => {
    const result = plan({ containerWidth: 1024, containerHeight: 768, leftWidth: 480 })
    expect(result.leftPanelWidth).toBe(324)
  })

  it('1440 下 480 可用，小于 240 收敛到 240', () => {
    expect(plan({ leftWidth: 480 }).leftPanelWidth).toBe(480)
    expect(plan({ leftWidth: 100 }).leftPanelWidth).toBe(240)
  })
})
