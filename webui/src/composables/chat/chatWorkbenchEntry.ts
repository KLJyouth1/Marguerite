/**
 * 右侧工作台（文件树 / 任务 / 产物）的跨组件打开入口。
 *
 * 桌面宽屏时它由右边缘的 `rs-toggle` 打开；≤820px 那条浮条会被隐藏，
 * 入口改到顶栏溢出菜单与 composer 的「更多」菜单。两处都不直接持有
 * ChatView 的局部状态，所以走一个窗口事件，由 ChatView 统一落到
 * `focusSidebarTab`（同一套打开 + 切标签逻辑，不新增第二条路径）。
 */
export const CHAT_WORKBENCH_OPEN_EVENT = 'marguerite:open-chat-workbench'

export type ChatWorkbenchEntryTab =
  | 'context'
  | 'files'
  | 'changes'
  | 'evidence'
  | 'subagents'
  | 'artifacts'

export interface ChatWorkbenchOpenDetail {
  tab?: ChatWorkbenchEntryTab
}

/** 请求打开右侧工作台；默认落到文件标签。 */
export function requestChatWorkbenchOpen(tab: ChatWorkbenchEntryTab = 'files'): void {
  if (typeof window === 'undefined') return
  window.dispatchEvent(new CustomEvent<ChatWorkbenchOpenDetail>(
    CHAT_WORKBENCH_OPEN_EVENT,
    { detail: { tab } },
  ))
}
