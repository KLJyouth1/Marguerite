/**
 * 协作方舟本地 Markdown 解析 + 烂尾预警规则（纯函数，无任何 I/O）。
 *
 * 唯一事实来源是用户本地 `ark/` 目录下的 Markdown 文件（设计稿 §7.1）：
 *   ark/projects/<slug>/{01-direction,02-requirements,03-tasks,04-test-report,
 *     05-acceptance,worklog}.md
 *   ark/half-done.md / ark/inbox.md
 *
 * 本模块只解析**已经读到的文本**：读文件是调用方的事（桌面端面板用用户自选
 * 文件的 FileReader；没有任何后端接口被调用，也没有自动发现用户机器上的
 * `ark/` 目录——那条链路未接线，见 docs/design/ark-skills/README.md §9）。
 * 解析不到的字段一律标“未知”，绝不编造。
 *
 * 规则真源：`docs/design/ark-skills/staleness-rules.md`（阈值 7/14/30 天、
 * 断点续做摘要结构、周报结构、Mallow 状态映射）。改规则先改那份文档。
 */

export type ArkTaskStatus = '待办' | '进行中' | '待验证' | '已完成' | '已阻塞'
export type ArkProjectStatus = '想法' | '已立项' | '进行中' | '已暂停' | '已完成' | '已放弃' | '已暂缓' | '未知'
export type ArkStage = '方向' | '需求' | '开发' | '测试' | '验收' | '未知'
/** 烂尾预警档位：ok 正常 / remind 提醒 / warn 警告 / risk 烂尾风险。 */
export type StalenessTier = 'ok' | 'remind' | 'warn' | 'risk'
/** Mallow 态：只从真实信号推导；无信号时为 'idle'（面板显示“未接信号”）。 */
export type ArkMallowState = 'working' | 'done' | 'celebrate' | 'error' | 'thinking' | 'idle'

export interface ArkTask {
  id: string
  title: string
  priority: 'P0' | 'P1' | 'P2' | '未知'
  status: ArkTaskStatus
  estimate: string
  requirement: string
  owner: string
}

export interface ArkWorklogEntry {
  date: string
  taskId: string
  taskTitle: string
  statusNote: string
  body: string
  files: string[]
  nextStep: string
  decisions: string[]
}

export interface ArkProjectSnapshot {
  slug: string
  name: string
  status: ArkProjectStatus
  stage: ArkStage
  currentTask: string
  startedAt: string
  /** 最后活跃日期（YYYY-MM-DD），解析不到时为 ''（未知）。 */
  lastActive: string
  /** 停滞天数；lastActive 未知时为 null。 */
  idleDays: number | null
  tier: StalenessTier
  tasks: ArkTask[]
  doneTasks: number
  totalTasks: number
  /** 进度 = 已完成任务 / 总任务；无任务时为 null（不是 0%）。 */
  progress: number | null
  worklog: ArkWorklogEntry[]
  /** 最近一条日志的“下一步”；没有则为 ''。 */
  nextStep: string
  /** 已阻塞的任务。 */
  blocked: ArkTask[]
  /** 最近的决策记录（决定 + 决定人 + 日期）。 */
  decisions: string[]
  /** 关键文件：最近一条日志“改了哪些文件”列出的路径。 */
  keyFiles: string[]
  mallow: ArkMallowState
  /** 是否有真实信号推导 Mallow 态；false 时面板显示“未接信号”。 */
  mallowSignal: boolean
}

export interface StalenessThresholds {
  remindDays: number
  warnDays: number
  riskDays: number
}

/** 默认阈值（设计稿 §7.6）：提醒 7 天 / 警告 14 天 / 烂尾风险 30 天。 */
export const DEFAULT_THRESHOLDS: StalenessThresholds = { remindDays: 7, warnDays: 14, riskDays: 30 }

/** 今天（按本地日历日），可注入以便测试。 */
export function todayString(now = new Date()): string {
  const y = now.getFullYear()
  const m = String(now.getMonth() + 1).padStart(2, '0')
  const d = String(now.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

function parseDate(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value.trim())
  if (!match) return null
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]))
  return Number.isNaN(date.getTime()) ? null : date
}

/** 日历日差（不满 1 天记 0 天；未来日期记 0 天）。 */
export function daysBetween(from: string, to: string): number | null {
  const a = parseDate(from)
  const b = parseDate(to)
  if (!a || !b) return null
  const diff = Math.floor((b.getTime() - a.getTime()) / 86400000)
  return diff < 0 ? 0 : diff
}

/** 档位判定：取最严重者（risk > warn > remind）；阈值可配置，不写死。 */
export function stalenessTier(
  idleDays: number | null,
  hasLongRunningTask: boolean,
  thresholds: StalenessThresholds = DEFAULT_THRESHOLDS,
): StalenessTier {
  if (idleDays === null) return 'ok'
  if (idleDays >= thresholds.riskDays) return 'risk'
  if (idleDays >= thresholds.warnDays || hasLongRunningTask) return 'warn'
  if (idleDays >= thresholds.remindDays) return 'remind'
  return 'ok'
}

/** 取 `- 字段：值` 形式的 frontmatter 行（模板格式，见 ark-skills/templates/）。 */
export function fieldMap(text: string): Record<string, string> {
  const map: Record<string, string> = {}
  for (const line of text.split(/\r?\n/)) {
    const match = /^-\s*([^：:\n]+)[：:]\s*(.*)$/.exec(line.trim())
    if (match) map[match[1].trim()] = match[2].trim()
  }
  return map
}

function splitTableRows(text: string): string[][] {
  const rows: string[][] = []
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim()
    if (!trimmed.startsWith('|')) continue
    const cells = trimmed.replace(/^\||\|$/g, '').split('|').map(cell => cell.trim())
    if (cells.every(cell => /^:?-{3,}:?$/.test(cell))) continue
    rows.push(cells)
  }
  return rows
}

const TASK_STATUSES: ArkTaskStatus[] = ['待办', '进行中', '待验证', '已完成', '已阻塞']

/** 解析 03-tasks.md 的任务表（表头：编号 | 任务 | 优先级 | 状态 | 预计用时 | 对应需求 | 负责人）。 */
export function parseTasks(text: string): ArkTask[] {
  const rows = splitTableRows(text)
  if (rows.length < 2) return []
  const header = rows[0]
  const idx = (name: string): number => header.indexOf(name)
  const iId = idx('编号')
  const iTitle = idx('任务')
  const iPriority = idx('优先级')
  const iStatus = idx('状态')
  const iEstimate = idx('预计用时')
  const iReq = idx('对应需求')
  const iOwner = idx('负责人')
  if (iId < 0 || iTitle < 0 || iStatus < 0) return []
  const tasks: ArkTask[] = []
  for (const row of rows.slice(1)) {
    const id = (row[iId] || '').trim()
    if (!/^T-\d+/.test(id)) continue
    const statusRaw = (row[iStatus] || '').trim()
    const priorityRaw = (row[iPriority] || '').trim()
    tasks.push({
      id,
      title: (row[iTitle] || '').trim(),
      priority: priorityRaw === 'P0' || priorityRaw === 'P1' || priorityRaw === 'P2' ? priorityRaw : '未知',
      status: (TASK_STATUSES as string[]).includes(statusRaw) ? (statusRaw as ArkTaskStatus) : '待办',
      estimate: iEstimate >= 0 ? (row[iEstimate] || '').trim() : '',
      requirement: iReq >= 0 ? (row[iReq] || '').trim() : '',
      owner: iOwner >= 0 ? (row[iOwner] || '').trim() : '',
    })
  }
  return tasks
}

interface WorklogHead {
  project: string
  status: string
  stage: string
  currentTask: string
  startedAt: string
  lastUpdated: string
}

function parseWorklogHead(text: string): WorklogHead {
  const fields = fieldMap(text)
  return {
    project: fields['项目'] || '',
    status: fields['状态'] || '',
    stage: fields['当前阶段'] || '',
    currentTask: fields['当前任务'] || '',
    startedAt: fields['开始日期'] || '',
    lastUpdated: fields['最后更新'] || '',
  }
}

/** 解析 worklog.md：每天一段（`## YYYY-MM-DD`），段内任务与决策。 */
export function parseWorklog(text: string): ArkWorklogEntry[] {
  const entries: ArkWorklogEntry[] = []
  const sections = text.split(/^##\s+/m).slice(1)
  for (const section of sections) {
    const lines = section.split(/\r?\n/)
    const date = (lines[0] || '').trim().slice(0, 10)
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) continue
    const body = lines.slice(1).join('\n')
    const taskMatch = /^###\s+任务\s+(T-\d+)\s+(.+?)\s*（[^）]*）?\s*$/m.exec(body)
    const files: string[] = []
    const filesMatch = /改了哪些文件[：:]\s*(.+)/.exec(body)
    if (filesMatch) {
      for (const part of filesMatch[1].split(/[,、，]/)) {
        const cleaned = part.replace(/`/g, '').trim()
        if (cleaned && cleaned !== '暂无' && !cleaned.startsWith('暂无')) files.push(cleaned)
      }
    }
    const nextMatch = /下一步[：:]\s*(.+)/.exec(body)
    const decisions: string[] = []
    const decisionBlocks = body.split(/^###\s+决策/m).slice(1)
    for (const block of decisionBlocks) {
      const decisionMatch = /决定[：:]\s*(.+)/.exec(block)
      const byMatch = /决定人[：:]\s*(.+)/.exec(block)
      if (decisionMatch) {
        decisions.push(byMatch ? `${decisionMatch[1].trim()}（${byMatch[1].trim()}）` : decisionMatch[1].trim())
      }
    }
    entries.push({
      date,
      taskId: taskMatch ? taskMatch[1] : '',
      taskTitle: taskMatch ? taskMatch[2].trim() : '',
      statusNote: '',
      body: body.trim(),
      files,
      nextStep: nextMatch ? nextMatch[1].trim() : '',
      decisions,
    })
  }
  return entries.sort((a, b) => (a.date < b.date ? -1 : a.date > b.date ? 1 : 0))
}

const PROJECT_STATUSES: ArkProjectStatus[] = ['想法', '已立项', '进行中', '已暂停', '已完成', '已放弃', '已暂缓']
const STAGES: ArkStage[] = ['方向', '需求', '开发', '测试', '验收']

/** 从一个项目的已读文件组装快照（files 以相对路径为 key，如 `03-tasks.md`）。 */
export function buildProjectSnapshot(
  slug: string,
  files: Record<string, string>,
  now = new Date(),
  thresholds: StalenessThresholds = DEFAULT_THRESHOLDS,
): ArkProjectSnapshot {
  const worklogText = files['worklog.md'] || ''
  const head = parseWorklogHead(worklogText)
  const worklog = parseWorklog(worklogText)
  const tasks = parseTasks(files['03-tasks.md'] || '')
  const lastDateFromLog = worklog.length ? worklog[worklog.length - 1].date : ''
  const lastUpdatedDate = (head.lastUpdated || '').slice(0, 10)
  const lastActive = lastUpdatedDate || lastDateFromLog
  const today = todayString(now)
  const idleDays = lastActive ? daysBetween(lastActive, today) : null
  // 单个任务进行中超过 7 天：取该任务在日志里首次出现的日期到今天；
  // 日志里没出现过该任务时不触发（不编造），只看项目整体停滞。
  const firstSeen = new Map<string, string>()
  for (const entry of worklog) {
    if (entry.taskId && !firstSeen.has(entry.taskId)) firstSeen.set(entry.taskId, entry.date)
  }
  const hasLongRunningTask = tasks.some(task => {
    if (task.status !== '进行中') return false
    const since = firstSeen.get(task.id)
    if (!since) return false
    const days = daysBetween(since, today)
    return days !== null && days > thresholds.remindDays
  })
  const tier = stalenessTier(idleDays, hasLongRunningTask, thresholds)
  const doneTasks = tasks.filter(task => task.status === '已完成').length
  const blocked = tasks.filter(task => task.status === '已阻塞')
  const lastEntry = worklog.length ? worklog[worklog.length - 1] : null
  const decisions = worklog.flatMap(entry => entry.decisions)
  const status = (PROJECT_STATUSES as string[]).includes(head.status)
    ? (head.status as ArkProjectStatus)
    : '未知'
  const stage = (STAGES as string[]).includes(head.stage) ? (head.stage as ArkStage) : '未知'
  // 验收结论决定完成态的细分：通过 → 庆祝，有条件通过 → 完成，不通过 → 出错。
  const acceptanceFields = fieldMap(files['05-acceptance.md'] || '')
  const acceptanceResult = acceptanceFields['结论'] || ''
  const mallow = mallowStateFor({ status, tier, blockedCount: blocked.length, idleDays, acceptanceResult })
  return {
    slug,
    name: head.project || slug,
    status,
    stage,
    currentTask: head.currentTask,
    startedAt: head.startedAt,
    lastActive,
    idleDays,
    tier,
    tasks,
    doneTasks,
    totalTasks: tasks.length,
    progress: tasks.length ? doneTasks / tasks.length : null,
    worklog,
    nextStep: lastEntry?.nextStep || '',
    blocked,
    decisions,
    keyFiles: lastEntry?.files || [],
    mallow: mallow.state,
    mallowSignal: mallow.signal,
  }
}

/**
 * Mallow 状态映射（staleness-rules.md §5）：只从真实信号推导。
 * 进行中且 7 天内活跃 → 工作中；已验收完成 → 完成/庆祝；
 * 有阻塞或最近验证失败 → 出错；停滞提醒档位 → 思考；以上皆无 → idle（未接信号）。
 */
export function mallowStateFor(input: {
  status: ArkProjectStatus
  tier: StalenessTier
  blockedCount: number
  idleDays: number | null
  acceptanceResult?: string
}): { state: ArkMallowState; signal: boolean } {
  if (input.blockedCount > 0) return { state: 'error', signal: true }
  if (input.status === '已完成') {
    if (input.acceptanceResult?.includes('有条件')) return { state: 'done', signal: true }
    if (input.acceptanceResult?.includes('不通过')) return { state: 'error', signal: true }
    return { state: 'celebrate', signal: true }
  }
  // 已放弃 / 已暂缓是终态与暂停，不映射 Mallow 情绪态（面板只显示项目状态徽标）。
  if (input.status === '已放弃' || input.status === '已暂缓') return { state: 'idle', signal: false }
  if (input.status === '进行中' && input.idleDays !== null && input.idleDays < 7) {
    return { state: 'working', signal: true }
  }
  if (input.tier !== 'ok') return { state: 'thinking', signal: true }
  if (input.status === '进行中' || input.status === '已立项' || input.status === '已暂停') {
    return { state: 'thinking', signal: true }
  }
  return { state: 'idle', signal: false }
}

export interface ResumeSummary {
  /** 上次做到哪。 */
  where: string
  /** 下一步是什么。 */
  next: string
  /** 阻塞是什么。 */
  blockers: string
  /** 关键文件。 */
  keyFiles: string
  /** 关键决策。 */
  keyDecisions: string
}

/** 断点续做摘要（staleness-rules.md §3）：缺失的项返回 ''，由面板渲染为本地化文案，不在这里写死中文。 */
export function buildResumeSummary(snapshot: ArkProjectSnapshot): ResumeSummary {
  const lastEntry = snapshot.worklog.length ? snapshot.worklog[snapshot.worklog.length - 1] : null
  const where = lastEntry
    ? `${lastEntry.date}：${lastEntry.taskId ? `${lastEntry.taskId} ${lastEntry.taskTitle}` : snapshot.currentTask || ''}`
    : ''
  const nextTask = snapshot.tasks.find(task => task.status === '待办')
  const next = snapshot.nextStep
    || (nextTask ? `${nextTask.id} ${nextTask.title}` : '')
  const blockers = snapshot.blocked.length
    ? snapshot.blocked.map(task => `${task.id} ${task.title}`).join('；')
    : ''
  return {
    where,
    next,
    blockers,
    keyFiles: snapshot.keyFiles.length ? snapshot.keyFiles.join('、') : '',
    keyDecisions: snapshot.decisions.length
      ? snapshot.decisions.slice(-3).join('；')
      : '',
  }
}

export interface WeeklyReport {
  /** 本周哪些动了。 */
  moved: string[]
  /** 哪些又停了一周（本周内档位升级）。 */
  stalledThisWeek: string[]
  /** 本周建议先救哪一个（只救一个）：停滞项目中进度最高，相同取停滞最少；无停滞时为 ''。 */
  rescueOne: string
}

/**
 * 半成品周报（staleness-rules.md §4）。
 * `previousTiers` 是上周同项目的档位（没有上周记录时传空对象，本周升级只按
 * “上周正常、本周非正常”判定；无法判定时不列入“又停了一周”，不编造）。
 */
export function buildWeeklyReport(
  projects: ArkProjectSnapshot[],
  previousTiers: Record<string, StalenessTier> = {},
): WeeklyReport {
  const moved = projects
    .filter(project => project.idleDays !== null && project.idleDays < 7)
    .map(project => project.name)
  const stalledThisWeek = projects
    .filter(project => {
      const prev = previousTiers[project.slug]
      return prev === 'ok' && project.tier !== 'ok'
    })
    .map(project => project.name)
  const stalled = projects
    .filter(project => project.tier !== 'ok')
    .sort((a, b) => {
      const pa = a.progress ?? -1
      const pb = b.progress ?? -1
      if (pb !== pa) return pb - pa
      return (a.idleDays ?? 9999) - (b.idleDays ?? 9999)
    })
  return { moved, stalledThisWeek, rescueOne: stalled.length ? stalled[0].name : '' }
}

export interface ArkFileInput {
  /** 相对路径，如 `ark/projects/my-app/worklog.md` 或 `worklog.md`。 */
  path: string
  content: string
}

/**
 * 把用户自选的一批文件按项目分组。
 * 接受两种路径形态：`ark/projects/<slug>/03-tasks.md` 与直接以项目文件夹
 * 名打头的 `<slug>/03-tasks.md`；`half-done.md` / `inbox.md` 不归属项目。
 * 认不出的文件会被忽略并计入 `ignored`（调用方如实展示，不静默丢弃）。
 */
export function groupArkFiles(inputs: ArkFileInput[]): {
  projects: Record<string, Record<string, string>>
  ignored: string[]
} {
  const projects: Record<string, Record<string, string>> = {}
  const ignored: string[] = []
  for (const input of inputs) {
    const parts = input.path.split('/').filter(Boolean)
    let slug = ''
    let file = ''
    const projectsIdx = parts.indexOf('projects')
    if (projectsIdx >= 0 && parts.length > projectsIdx + 2) {
      slug = parts[projectsIdx + 1]
      file = parts[parts.length - 1]
    } else if (parts.length >= 2) {
      slug = parts[parts.length - 2]
      file = parts[parts.length - 1]
    }
    const known = ['01-direction.md', '02-requirements.md', '03-tasks.md', '04-test-report.md', '05-acceptance.md', 'worklog.md']
    if (!slug || !known.includes(file)) {
      ignored.push(input.path)
      continue
    }
    if (!projects[slug]) projects[slug] = {}
    projects[slug][file] = input.content
  }
  return { projects, ignored }
}

/** 今日事项：跨项目取优先级最高的 1–3 个进行中任务（P0 优先，同级按任务编号）。 */
export function todayItems(projects: ArkProjectSnapshot[], limit = 3): string[] {
  const rank = (priority: ArkTask['priority']): number => (
    priority === 'P0' ? 0 : priority === 'P1' ? 1 : priority === 'P2' ? 2 : 3
  )
  const items: Array<{ text: string; rank: number; id: string }> = []
  for (const project of projects) {
    for (const task of project.tasks) {
      if (task.status !== '进行中') continue
      items.push({ text: `${project.name} · ${task.id} ${task.title}`, rank: rank(task.priority), id: task.id })
    }
  }
  items.sort((a, b) => (a.rank - b.rank) || (a.id < b.id ? -1 : 1))
  return items.slice(0, limit).map(item => item.text)
}
