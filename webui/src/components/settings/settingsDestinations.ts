import type { IconName } from '@/utils/icons'

/**
 * 设置页内的「目的地分区」目录（信息架构收敛，2026-11-03）。
 *
 * 左栏只保留 5 个常驻入口；从左栏撤下的每一个目的地都必须在这里有且只有一条
 * 可点击的入口，否则就是「删链接而不是搬功能」。守卫
 * `webui/src/router/primaryRail.test.ts` 会对照路由表逐条核对，缺一条即红。
 *
 * 这里只登记**既有路由**：分区本身不新增页面/路由，卡片点击后进入原来的工作区。
 */
export type DestinationSectionId = 'workspace' | 'insights' | 'library'

export interface DestinationItem {
  path: string
  icon: IconName
  /** 需要「重量级工作台」提示的入口（编辑器/终端/浏览器驾驶舱）。 */
  workspace?: boolean
}

export interface DestinationGroup {
  id: string
  titleKey: string
  items: DestinationItem[]
}

export interface DestinationSection {
  id: DestinationSectionId
  groups: DestinationGroup[]
}

export const DESTINATION_SECTIONS: DestinationSection[] = [
  {
    id: 'workspace',
    groups: [
      {
        id: 'execution',
        titleKey: 'settings.hub.groups.execution',
        items: [
          { path: '/editor', icon: 'fileCode', workspace: true },
          { path: '/terminal', icon: 'command', workspace: true },
          { path: '/browser-cockpit', icon: 'appWindow', workspace: true },
          { path: '/computer-use', icon: 'cursor' },
          { path: '/app-control', icon: 'cursor' },
          { path: '/ssh-collab', icon: 'collab' },
        ],
      },
      {
        id: 'models',
        titleKey: 'settings.hub.groups.models',
        items: [
          { path: '/fleet', icon: 'agents' },
          { path: '/local-models', icon: 'mode' },
          { path: '/tools', icon: 'boxes' },
          { path: '/mcp', icon: 'plugin' },
        ],
      },
    ],
  },
  {
    id: 'insights',
    groups: [
      {
        id: 'evidence',
        titleKey: 'settings.hub.groups.evidence',
        items: [
          { path: '/logs', icon: 'logs' },
          { path: '/engine', icon: 'gauge' },
          { path: '/ops', icon: 'terminal' },
          { path: '/harness', icon: 'logs' },
          { path: '/tactics', icon: 'swarm' },
          { path: '/team-board', icon: 'agents' },
        ],
      },
      {
        id: 'system',
        titleKey: 'settings.hub.groups.system',
        items: [
          { path: '/brain', icon: 'sparkles' },
          { path: '/evolve', icon: 'sparkles' },
          { path: '/changelog', icon: 'logs' },
          { path: '/usage', icon: 'usage' },
          { path: '/control-center', icon: 'mode' },
          { path: '/capabilities-hub', icon: 'capabilities' },
          { path: '/overview', icon: 'home' },
        ],
      },
    ],
  },
  {
    id: 'library',
    groups: [
      {
        id: 'skills',
        titleKey: 'settings.hub.groups.skills',
        items: [
          { path: '/skills', icon: 'skills' },
          { path: '/channels', icon: 'channels' },
          { path: '/cron', icon: 'cron' },
        ],
      },
      {
        id: 'delivery',
        titleKey: 'settings.hub.groups.delivery',
        items: [
          { path: '/review', icon: 'listChecks' },
          { path: '/miniapp', icon: 'blocks' },
          { path: '/formation', icon: 'swarm' },
        ],
      },
      {
        id: 'knowledge',
        titleKey: 'settings.hub.groups.knowledge',
        items: [
          { path: '/rules', icon: 'listChecks' },
          { path: '/memory', icon: 'user' },
          { path: '/knowledge', icon: 'knowledge' },
          { path: '/expert-center', icon: 'listChecks' },
          { path: '/agents', icon: 'agents' },
          { path: '/graph', icon: 'gitBranch' },
          { path: '/plugins', icon: 'plugin' },
        ],
      },
      {
        id: 'lab',
        titleKey: 'settings.hub.groups.lab',
        items: [
          { path: '/pet', icon: 'pet' },
          { path: '/wallpaper', icon: 'image' },
          { path: '/poker', icon: 'coins' },
          { path: '/games', icon: 'play' },
          { path: '/island', icon: 'blocks' },
          { path: '/island-game', icon: 'play' },
          { path: '/device-twin', icon: 'blocks' },
        ],
      },
    ],
  },
]

/** 所有在设置分区里登记过的路径（守卫用）。 */
export function destinationPaths(): string[] {
  return DESTINATION_SECTIONS.flatMap(section =>
    section.groups.flatMap(group => group.items.map(item => item.path)),
  )
}

/** 某个设置分区里的全部路径。 */
export function pathsForSection(id: DestinationSectionId): string[] {
  const section = DESTINATION_SECTIONS.find(item => item.id === id)
  return section
    ? section.groups.flatMap(group => group.items.map(item => item.path))
    : []
}
