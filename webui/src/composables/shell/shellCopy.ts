/**
 * M0 外壳组件的本地文案回退。
 *
 * 为什么不在本轮直接写进 `src/locales/*.json`：本轮边界只允许新增
 * `composables/shell/` 与 `components/shell/` 下的文件，改 6 份 locale 不在范围内。
 * 为了不让新组件把裸 key 渲染到界面上，这里提供 zh-Hans / en 两份最小词表；
 * 其他语种按 en 回退（M3 补 `shell.statusBand.*` / `shell.dock.*` 键后再切换）。
 */
import { computed, type ComputedRef } from 'vue'
import i18n from '@/i18n'

export type ShellConnectionState = 'ready' | 'connecting' | 'preview_only' | 'not_ready' | 'disconnected'

export interface ShellStatusBandCopy {
  connection: Record<ShellConnectionState, string>
  connectionLabel: string
  modelUnset: string
  modelLabel: string
  running: string
  runningLabel: string
  approvals: string
  approvalsLabel: string
  statusSummary: string
  statusLabel: string
}

export interface ShellDockFeedCopy {
  queueEmpty: string
  terminalEmpty: string
  logsEmpty: string
  status: Record<'running' | 'done' | 'error' | 'pending', string>
}

export interface ShellDockCopy {
  regionLabel: string
  expand: string
  collapse: string
  close: string
  tabsLabel: string
  panelLabel: string
  terminal: string
  logs: string
  queue: string
  shortcutHint: string
  /** 空态：没有运行中任务时，底栏头部显示「未开始」而不是一片空白。 */
  idle: string
  idleHint: string
  refused: string
  compressed: string
  contentSlot: string
  feed: ShellDockFeedCopy
}

/**
 * 上下两向浮层（M2）：底部上拉大面板 + 顶部下拉通知/状态。
 *
 * 互斥语义见 `stores/shellLayout.ts`：同一时刻最多一个 shell 浮层；底部面板
 * 以 compact 底栏为锚点，顶部面板是非模态下拉。
 */
export interface ShellSheetCopy {
  bottomTitle: string
  bottomSubtitle: string
  bottomOpen: string
  bottomClose: string
  bottomShortcut: string
  topTrigger: string
  topTitle: string
  topClose: string
  topStatus: string
  topApprovals: string
  topNoApprovals: string
  topNotifications: string
  topNoNotifications: string
  topOpenApproval: string
  topOpenSessions: string
  topProject: string
  topBranch: string
  topModel: string
  topRunning: string
  topConnection: string
  topOfflineApprovals: string
  topConnectionNotReady: string
  topPreviewBackend: string
  topRunningNotice: string
}

export interface ShellModeLabels {
  /** Ensemble 的中文术语：与聊天面统一为「融合调度」，不自创第二套。 */
  ensemble: string
}

export interface ShellCopy {
  status: ShellStatusBandCopy
  dock: ShellDockCopy
  sheet: ShellSheetCopy
  modeLabels: ShellModeLabels
}

const ZH_HANS: ShellCopy = {
  modeLabels: {
    ensemble: '融合调度',
  },
  status: {
    connection: {
      ready: '已连接',
      connecting: '连接中',
      preview_only: '预览后端',
      not_ready: '未就绪',
      disconnected: '已断开',
    },
    connectionLabel: '连接状态：{state}',
    modelUnset: '未选择模型',
    modelLabel: '当前模型：{model}',
    running: '{count} 运行中',
    runningLabel: '运行中任务：{count}',
    approvals: '{count} 待审批',
    approvalsLabel: '待审批：{count}',
    statusSummary: '状态 {count}',
    statusLabel: '外壳状态：{count} 项',
  },
  dock: {
    regionLabel: '停靠区',
    expand: '展开底栏',
    collapse: '收起底栏',
    close: '隐藏底栏',
    tabsLabel: '底栏面板',
    panelLabel: '停靠区面板',
    terminal: '终端',
    logs: '日志',
    queue: '队列',
    shortcutHint: 'Ctrl+J 展开/收起',
    idle: '未开始',
    idleHint: '本轮还没有后台任务；Ctrl+J 展开底栏查看队列。',
    refused: '窗口高度不足，无法展开',
    compressed: '高度受限',
    contentSlot: '内容槽：终端 / 日志 / 运行队列将在后续接入。',
    feed: {
      queueEmpty: '本轮暂无后台活动。',
      terminalEmpty: '本轮暂无命令记录。',
      logsEmpty: '本轮暂无日志行。',
      status: {
        running: '运行中',
        done: '已完成',
        error: '失败',
        pending: '排队中',
      },
    },
  },
  sheet: {
    bottomTitle: '任务流面板',
    bottomSubtitle: '从底栏上拉 · 任务 / 终端 / 日志',
    bottomOpen: '打开上拉面板',
    bottomClose: '关闭上拉面板',
    bottomShortcut: 'Ctrl+Shift+J 打开/关闭',
    topTrigger: '通知与状态',
    topTitle: '通知与状态',
    topClose: '关闭通知与状态',
    topStatus: '系统状态',
    topApprovals: '待审批',
    topNoApprovals: '没有待审批',
    topNotifications: '通知',
    topNoNotifications: '暂无新通知',
    topOpenApproval: '去裁决',
    topOpenSessions: '打开任务记录',
    topProject: '项目',
    topBranch: '分支',
    topModel: '模型',
    topRunning: '运行中任务',
    topConnection: '连接',
    topOfflineApprovals: '侧车离线审批 {count} 条',
    topConnectionNotReady: '连接未就绪：{state}',
    topPreviewBackend: '仅预览后端在运行（{state}）：文档生成可用，实时对话需要桌面核心',
    topRunningNotice: '{count} 个任务正在运行',
  },
}

const EN: ShellCopy = {
  modeLabels: {
    ensemble: 'Fusion dispatch',
  },
  status: {
    connection: {
      ready: 'Connected',
      connecting: 'Connecting',
      preview_only: 'Preview backend',
      not_ready: 'Not ready',
      disconnected: 'Disconnected',
    },
    connectionLabel: 'Connection: {state}',
    modelUnset: 'No model selected',
    modelLabel: 'Current model: {model}',
    running: '{count} running',
    runningLabel: 'Tasks running: {count}',
    approvals: '{count} pending',
    approvalsLabel: 'Pending approvals: {count}',
    statusSummary: 'Status {count}',
    statusLabel: 'Shell status: {count} signals',
  },
  dock: {
    regionLabel: 'Dock',
    expand: 'Expand dock',
    collapse: 'Collapse dock',
    close: 'Hide dock',
    tabsLabel: 'Dock panels',
    panelLabel: 'Dock panel',
    terminal: 'Terminal',
    logs: 'Logs',
    queue: 'Queue',
    shortcutHint: 'Ctrl+J to expand/collapse',
    idle: 'Not started',
    idleHint: 'No background task in this turn; press Ctrl+J to open the queue.',
    refused: 'Window height is too small to expand',
    compressed: 'Height limited',
    contentSlot: 'Content slot: terminal / logs / run queue will be wired in a later milestone.',
    feed: {
      queueEmpty: 'No background activity in this turn.',
      terminalEmpty: 'No commands recorded in this turn.',
      logsEmpty: 'No log lines in this turn.',
      status: {
        running: 'Running',
        done: 'Done',
        error: 'Failed',
        pending: 'Queued',
      },
    },
  },
  sheet: {
    bottomTitle: 'Task flow panel',
    bottomSubtitle: 'Pulled up from the dock · tasks / terminal / logs',
    bottomOpen: 'Open pull-up panel',
    bottomClose: 'Close pull-up panel',
    bottomShortcut: 'Ctrl+Shift+J to open/close',
    topTrigger: 'Notifications and status',
    topTitle: 'Notifications and status',
    topClose: 'Close notifications and status',
    topStatus: 'System status',
    topApprovals: 'Pending approvals',
    topNoApprovals: 'No pending approvals',
    topNotifications: 'Notifications',
    topNoNotifications: 'No new notifications',
    topOpenApproval: 'Review',
    topOpenSessions: 'Open task history',
    topProject: 'Project',
    topBranch: 'Branch',
    topModel: 'Model',
    topRunning: 'Running tasks',
    topConnection: 'Connection',
    topOfflineApprovals: '{count} sidecar approval(s) offline',
    topConnectionNotReady: 'Connection not ready: {state}',
    topPreviewBackend: 'Preview backend only ({state}): document generation works; live chat needs the desktop core',
    topRunningNotice: '{count} task(s) running',
  },
}

/** 词表解析；未知语种回退英文。 */
export function shellCopyFor(locale: string): ShellCopy {
  return locale.toLowerCase().startsWith('zh') ? ZH_HANS : EN
}

/** 组件内使用：跟随当前 i18n locale 实时切换（不触发新的 key 扫描）。 */
export function useShellCopy(): ComputedRef<ShellCopy> {
  return computed(() => shellCopyFor(String(i18n.global.locale.value)))
}

/** 极小的插值器：只替换 `{name}`，不做 vue-i18n linked message 解析。 */
export function fillCopy(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) => {
    const value = values[key]
    return value === undefined ? match : String(value)
  })
}
