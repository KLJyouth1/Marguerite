/**
 * 系统拓扑的布局（纯函数、零依赖）。
 *
 * 形态刻意固定成「左枢纽 + 右分组」：枢纽是网关，右边每一组是一个真实组件面
 * （侧车 / 模型 / MCP / 插件 / 窗口 / 运行 / harness），分组数量可变但结构不变，
 * 这样读者一眼能学会这张图，而不是每次都要重新辨认。
 *
 * 这里只排版，不判断健康：状态由调用方按真实读数给（ok / warn / danger / unknown）。
 */

export type TopologyStatus = 'ok' | 'warn' | 'danger' | 'unknown'

export interface TopologyGroup {
  id: string
  label: string
  detail: string
  status: TopologyStatus
}

export interface TopologyNode extends TopologyGroup {
  kind: 'hub' | 'group'
  x: number
  y: number
  width: number
  height: number
}

export interface TopologyEdge {
  id: string
  path: string
}

export interface TopologyModel {
  nodes: TopologyNode[]
  edges: TopologyEdge[]
  width: number
  height: number
}

export const TOPOLOGY_HUB_WIDTH = 168
export const TOPOLOGY_HUB_HEIGHT = 64
export const TOPOLOGY_GROUP_WIDTH = 232
export const TOPOLOGY_GROUP_HEIGHT = 52
export const TOPOLOGY_GAP_X = 72
export const TOPOLOGY_GAP_Y = 14
export const TOPOLOGY_PADDING = 12

/** 枢纽居中、分组自上而下排开，枢纽右缘到每个分组左缘画一条三次贝塞尔连线。 */
export function buildTopology(hub: TopologyGroup, groups: TopologyGroup[]): TopologyModel {
  const blockHeight = groups.length * TOPOLOGY_GROUP_HEIGHT
    + Math.max(0, groups.length - 1) * TOPOLOGY_GAP_Y
  const innerHeight = Math.max(blockHeight, TOPOLOGY_HUB_HEIGHT)
  const height = TOPOLOGY_PADDING * 2 + innerHeight
  const hubY = TOPOLOGY_PADDING + (innerHeight - TOPOLOGY_HUB_HEIGHT) / 2
  const groupX = TOPOLOGY_PADDING + TOPOLOGY_HUB_WIDTH + TOPOLOGY_GAP_X

  const nodes: TopologyNode[] = [
    {
      ...hub,
      kind: 'hub',
      x: TOPOLOGY_PADDING,
      y: hubY,
      width: TOPOLOGY_HUB_WIDTH,
      height: TOPOLOGY_HUB_HEIGHT,
    },
  ]
  const edges: TopologyEdge[] = []

  groups.forEach((group, index) => {
    const y = TOPOLOGY_PADDING + index * (TOPOLOGY_GROUP_HEIGHT + TOPOLOGY_GAP_Y)
    nodes.push({
      ...group,
      kind: 'group',
      x: groupX,
      y,
      width: TOPOLOGY_GROUP_WIDTH,
      height: TOPOLOGY_GROUP_HEIGHT,
    })
    const x1 = TOPOLOGY_PADDING + TOPOLOGY_HUB_WIDTH
    const y1 = hubY + TOPOLOGY_HUB_HEIGHT / 2
    const x2 = groupX
    const y2 = y + TOPOLOGY_GROUP_HEIGHT / 2
    const cx = (x1 + x2) / 2
    edges.push({
      id: `${hub.id}->${group.id}`,
      path: `M ${x1} ${y1} C ${cx} ${y1}, ${cx} ${y2}, ${x2} ${y2}`,
    })
  })

  const width = groups.length > 0
    ? groupX + TOPOLOGY_GROUP_WIDTH + TOPOLOGY_PADDING
    : TOPOLOGY_PADDING * 2 + TOPOLOGY_HUB_WIDTH

  return { nodes, edges, width, height }
}
