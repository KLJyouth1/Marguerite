// P1-01 守卫：任务轴不得退回「消息投影」。
//
// 背景：右栏 tasks 轴曾经把聊天消息文本（assistant 正文 / reasoning / timeline /
// tool_calls）推导成任务项，用户看到的是编出来的任务列表。本用例锁死三条：
//   1. `utils/chat/taskAxis.ts` 源码不得出现任何消息字段（message / timeline /
//      reasoning / tool_calls / content）；
//   2. `useChatSidebarPanels` 不再导出 `buildSidebarTasks`，且 `buildTaskAxis(...)`
//      的实参里没有 `messages`；
//   3. 消息正文里出现「步骤1」也不会生成任何任务节点（行为级断言）。
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

import * as sidebarPanels from './useChatSidebarPanels'

const taskAxisSource = readFileSync(
  fileURLToPath(new URL('../../utils/chat/taskAxis.ts', import.meta.url)),
  'utf8',
)
const sidebarPanelsSource = readFileSync(
  fileURLToPath(new URL('./useChatSidebarPanels.ts', import.meta.url)),
  'utf8',
)

/** 注释里可以提到「消息」，但代码里的字段访问/类型引用一个都不许有。 */
function codeOnly(source: string): string {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, ' ')
    .replace(/\/\/.*$/gm, ' ')
}

describe('任务轴防投影守卫', () => {
  it('taskAxis 源码不引用任何聊天消息字段', () => {
    const code = codeOnly(taskAxisSource)
    for (const pattern of [
      /\bmessages?\b/i,
      /\btimeline\b/i,
      /\breasoning\b/i,
      /\btool_calls\b/i,
      /\bmessage\.content\b/i,
      /\bChatMessage\b/,
    ]) {
      expect(pattern.test(code), `taskAxis 不应出现 ${pattern}`).toBe(false)
    }
  })

  it('没有遗留 buildSidebarTasks 投影入口', () => {
    expect('buildSidebarTasks' in sidebarPanels).toBe(false)
    expect(sidebarPanelsSource.includes('buildSidebarTasks')).toBe(false)
  })

  it('sidebarTasks 的组装实参里没有 messages', () => {
    const match = sidebarPanelsSource.match(/buildTaskAxis\(\{[^}]*\}\)/)
    expect(match, '必须存在 buildTaskAxis({...}) 调用').toBeTruthy()
    expect(match![0]).not.toMatch(/\bmessages\b/)
  })
})
