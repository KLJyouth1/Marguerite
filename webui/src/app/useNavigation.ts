import { computed, ref } from 'vue'
import { getNavigationItems, getWorkNavigationSection, getPrimaryNavigationGroups } from '@/router/nav'

// 外壳 IA 收口：侧栏只渲染 Work / Observe / Operate / Settings 四组主导航
// （≤12 项）。更深的入口不再占用主位，改为命令面板索引（见 getPaletteNavigation）。
// 折叠状态按组记忆（localStorage），刷新后保持用户选择。
const SIDEBAR_COLLAPSE_KEY = 'marguerite.sidebar.collapsedGroups.v1'
// 观测/设置默认折叠，主屏先给工作流；Extras 仍保留在默认集里，供命令面板分组
// 语义复用（侧栏已不渲染 Extras）。
// 导出该常量供 App.sidebar-contract.test.ts 固化「实验室默认折叠」契约。
export const DEFAULT_COLLAPSED: readonly string[] = ['Observe', 'Settings', 'Extras']

function loadCollapsedGroups(): Set<string> {
  try {
    const raw = localStorage.getItem(SIDEBAR_COLLAPSE_KEY)
    if (raw) {
      const parsed = JSON.parse(raw) as unknown
      if (Array.isArray(parsed)) return new Set(parsed as string[])
    }
  } catch {
    // 首次运行 / 存储不可用 → 用默认值
  }
  return new Set(DEFAULT_COLLAPSED)
}

function persistCollapsedGroups(groups: Set<string>) {
  try {
    localStorage.setItem(SIDEBAR_COLLAPSE_KEY, JSON.stringify([...groups]))
  } catch {
    // 忽略持久化失败：会话内仍生效
  }
}

export function useNavigation() {
  const bottomRoutes = computed(() => getNavigationItems('bottom'))
  // Flat primary rows, single-sourced from route metadata so the desktop rail,
  // mobile drawer, and command palette stay in the same order.
  const workNav = computed(() => getWorkNavigationSection())
  // 四个语义分组（Work / Observe / Operate / Settings）是侧栏唯一的主导航来源；
  // 被收起的深链入口仍带 meta.group，但只在命令面板里出现。
  const primaryNavGroups = computed(() => getPrimaryNavigationGroups())
  const collapsedGroups = ref<Set<string>>(loadCollapsedGroups())

  function toggleGroup(id: string) {
    const next = new Set(collapsedGroups.value)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    collapsedGroups.value = next
    persistCollapsedGroups(next)
  }

  return {
    bottomRoutes,
    workNav,
    primaryNavGroups,
    collapsedGroups,
    toggleGroup,
  }
}
