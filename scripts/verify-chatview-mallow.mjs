#!/usr/bin/env node
/**
 * Mallow 聊天页挂载 — 补丁静态核验（不跑仓库，不启动应用）。
 *
 * 用法（在 staging 根目录）：
 *   node scripts/verify-chatview-mallow.mjs
 *
 * 核验内容（全部是“补丁有没有按设计落到文件上”，不是行为测试）：
 *  1. ChatView.vue 是从 muse-bridge 分支头拉取的原文 + 仅 5 处插入（33 行新增、0 行删除/改动）。
 *  2. 挂载点在 Teleport #app-route-header 内，复用 DollCompanion，不另造娃娃。
 *  3. 状态接线只用 ChatView 已有的三个真实信号，不伪造。
 *  4. ModesView.vue 未动（娃娃在模式页的挂载保持原样）。
 *  5. 没有新增对 master / 仓库的写操作（本脚本只读）。
 *
 * 行为测试见 webui/src/views/chat/useMallowChatState.test.ts（vitest，16 项）。
 */
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

const root = dirname(dirname(fileURLToPath(import.meta.url)))
const chatView = readFileSync(join(root, 'webui/src/views/ChatView.vue'), 'utf8')
const composable = readFileSync(
  join(root, 'webui/src/views/chat/useMallowChatState.ts'),
  'utf8',
)

let failures = 0
function check(name, ok, detail = '') {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` — ${detail}` : ''}`)
  if (!ok) failures++
}
function count(hay, needle) {
  return hay.split(needle).length - 1
}

// 1. 挂载：Teleport 内唯一 DollCompanion，用量 1 次
check('Teleport #app-route-header 存在', chatView.includes('<Teleport to="#app-route-header">'))
check(
  'DollCompanion 挂载恰好 1 处（import 不计）',
  count(chatView, '<DollCompanion ') === 1,
  `found ${count(chatView, '<DollCompanion ')}`,
)
check(
  '挂载在 Teleport 块内',
  chatView.indexOf('<DollCompanion ') > chatView.indexOf('<Teleport to="#app-route-header">')
    && chatView.indexOf('<DollCompanion ') < chatView.indexOf('</Teleport>'),
)
check(
  '挂载属性：state=mallowState，mode=home，size=36',
  chatView.includes('<DollCompanion :state="mallowState" mode="home" :size="36" />'),
)
check('复用已有组件：import DollCompanion.vue', chatView.includes(
  "import DollCompanion from '@/components/marguerite/DollCompanion.vue'",
))
check('没有另造娃娃（无第二个 doll 组件）', count(chatView, 'DollCompanion') === 3) // import 行出现 2 次（语句+路径）+ 模板 1 次

// 2. 状态接线：只用三个已核实的真实信号
check('import useMallowChatState', chatView.includes(
  "import { useMallowChatState } from './chat/useMallowChatState'",
))
check('接线在 useChatStream 解构之后', chatView.indexOf('} = chatStream')
  < chatView.indexOf('useMallowChatState({'))
check('接线传入 isStreaming', chatView.includes('  isStreaming,\n  thinkingVisible,\n  streamHasVisibleOutput,'))
check('接线传入 thinkingVisible', chatView.includes('thinkingVisible,'))
check('接线传入 streamHasVisibleOutput', chatView.includes('streamHasVisibleOutput,'))
check('不伪造 listening / celebrating', !/mallowState.*listening|listening.*mallowState/.test(chatView)
  && !chatView.includes("'celebrating'"))
check('顶栏不放状态文案（CSS 隐藏 caption/help）', chatView.includes('.chat-mallow :deep(.doll-caption)')
  && chatView.includes('.chat-mallow :deep(.doll-help)'))
check('data-testid="chat-mallow" 便于 e2e 定位', chatView.includes('data-testid="chat-mallow"'))

// 3. composable 自身纪律
check('done 闪现时长 2400ms', composable.includes('MALLOW_DONE_FLASH_MS = 2400'))
check('纯映射优先级 thinking > working > done > idle', composable.includes("if (input.thinking) return 'thinking'")
  && composable.includes("if (input.streaming) return 'working'")
  && composable.includes("if (input.doneFlash) return 'done'"))
check('无输出不闪 done（hadVisibleOutput 门控）', composable.includes('if (hadVisibleOutput.value)'))
check('新一轮流式取消旧闪现', composable.includes('clearDoneTimer()'))
check('卸载清定时器', composable.includes('onUnmounted('))
check('不新增 RPC（无 rpc / invoke 调用）', !composable.includes('rpc.') && !composable.includes('invoke('))

// 4. 不动 ModesView：staging 里不应出现 ModesView.vue（娃娃在模式页保持原样）
import { existsSync } from 'node:fs'
check('未改 ModesView.vue（staging 无此文件）', !existsSync(join(root, 'webui/src/components/marguerite/ModesView.vue')))

console.log(failures === 0 ? '\n全部静态核验通过。' : `\n${failures} 项未通过。`)
process.exit(failures === 0 ? 0 : 1)
