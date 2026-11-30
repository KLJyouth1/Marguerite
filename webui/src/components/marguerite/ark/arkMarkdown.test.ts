import { describe, expect, it } from 'vitest'
import {
  buildProjectSnapshot,
  buildResumeSummary,
  buildWeeklyReport,
  daysBetween,
  groupArkFiles,
  mallowStateFor,
  parseTasks,
  parseWorklog,
  stalenessTier,
  todayItems,
  type ArkProjectSnapshot,
  type StalenessTier,
} from './arkMarkdown'

/**
 * 协作方舟本地 Markdown 解析 + 烂尾预警规则测试。
 * 规则真源：`docs/design/ark-skills/staleness-rules.md`（阈值 7/14/30 天）。
 * 用例里的日期固定写死，不依赖今天是哪天。
 */
describe('stalenessTier', () => {
  it('keeps the design thresholds 7 / 14 / 30 (do not change silently)', () => {
    expect(stalenessTier(0, false)).toBe('ok')
    expect(stalenessTier(6, false)).toBe('ok')
    expect(stalenessTier(7, false)).toBe('remind')
    expect(stalenessTier(13, false)).toBe('remind')
    expect(stalenessTier(14, false)).toBe('warn')
    expect(stalenessTier(29, false)).toBe('warn')
    expect(stalenessTier(30, false)).toBe('risk')
    expect(stalenessTier(90, false)).toBe('risk')
  })

  it('warns on a single task running over 7 days even when the project is fresh', () => {
    expect(stalenessTier(0, true)).toBe('warn')
    expect(stalenessTier(3, true)).toBe('warn')
  })

  it('never invents a tier without a last-active date', () => {
    expect(stalenessTier(null, false)).toBe('ok')
    expect(stalenessTier(null, true)).toBe('ok')
  })

  it('accepts configured thresholds instead of hardcoding them', () => {
    expect(stalenessTier(5, false, { remindDays: 3, warnDays: 5, riskDays: 9 })).toBe('warn')
  })
})

describe('daysBetween', () => {
  it('counts calendar days and clamps future dates to zero', () => {
    expect(daysBetween('2026-11-20', '2026-11-30')).toBe(10)
    expect(daysBetween('2026-11-30', '2026-11-30')).toBe(0)
    expect(daysBetween('2026-12-01', '2026-11-30')).toBe(0)
    expect(daysBetween('not-a-date', '2026-11-30')).toBeNull()
  })
})

describe('parseTasks', () => {
  it('parses the 03-tasks.md table from the shipped template shape', () => {
    const text = [
      '# 任务拆解 — 示例项目',
      '',
      '| 编号 | 任务 | 优先级 | 状态 | 预计用时 | 对应需求 | 负责人 |',
      '|------|------|--------|------|----------|----------|--------|',
      '| T-01 | 搭项目骨架 | P0 | 已完成 | 0.5 天 | N-01 | AI |',
      '| T-02 | 手机号登录 | P0 | 进行中 | 1 天 | N-01 | AI |',
      '| T-03 | 今日待办卡片 | P1 | 待办 | 0.5 天 | N-02 | AI |',
      '| T-04 | 导出 PDF | P2 | 已阻塞 | 1 天 | N-03 | 人 |',
    ].join('\n')
    const tasks = parseTasks(text)
    expect(tasks).toHaveLength(4)
    expect(tasks[1]).toMatchObject({ id: 'T-02', title: '手机号登录', priority: 'P0', status: '进行中' })
    expect(tasks[3]).toMatchObject({ id: 'T-04', status: '已阻塞', owner: '人' })
  })

  it('ignores tables without the task header', () => {
    expect(parseTasks('| 名称 | 数量 |\n|---|---|\n| a | 1 |')).toEqual([])
  })
})

describe('parseWorklog', () => {
  it('parses daily sections, task entries, files, next steps and decisions', () => {
    const text = [
      '# 工作日志 — 示例项目',
      '',
      '- 项目：示例项目',
      '- 状态：进行中',
      '- 当前阶段：开发',
      '- 当前任务：T-02 手机号登录',
      '- 开始日期：2026-11-20',
      '- 最后更新：2026-11-28 21:00',
      '',
      '## 2026-11-28',
      '',
      '### 任务 T-02 手机号登录（进行中 → 待验证）',
      '- 做了什么：接通验证码登录',
      '- 改了哪些文件：`src/login.ts`、`src/api.ts`',
      '- 验证结果：自测通过 3/3',
      '- 遗留问题：暂无（2026-11-28）',
      '- 用时：约 2 小时',
      '- 下一步：写登录失败重试',
      '',
      '### 决策 D-01',
      '- 决定：砍掉 P2 需求 N-07',
      '- 理由：时间不够',
      '- 决定人：Noah，2026-11-28',
    ].join('\n')
    const entries = parseWorklog(text)
    expect(entries).toHaveLength(1)
    expect(entries[0]).toMatchObject({
      date: '2026-11-28',
      taskId: 'T-02',
      taskTitle: '手机号登录',
      nextStep: '写登录失败重试',
    })
    expect(entries[0].files).toEqual(['src/login.ts', 'src/api.ts'])
    expect(entries[0].decisions).toEqual(['砍掉 P2 需求 N-07（Noah，2026-11-28）'])
  })
})

const WORKLOG_T01 = [
  '# 工作日志 — 示例项目',
  '',
  '- 项目：示例项目',
  '- 状态：进行中',
  '- 当前阶段：开发',
  '- 当前任务：T-02 手机号登录',
  '- 开始日期：2026-11-20',
  '- 最后更新：2026-11-20 21:00',
  '',
  '## 2026-11-20',
  '',
  '### 任务 T-01 搭项目骨架（待办 → 已完成）',
  '- 做了什么：搭好骨架并跑通首页',
  '- 改了哪些文件：`src/main.ts`',
  '- 验证结果：自测通过 2/2',
  '- 遗留问题：暂无（2026-11-20）',
  '- 用时：约 1 小时',
  '- 下一步：开始写登录',
].join('\n')

const WORKLOG = [
  '# 工作日志 — 示例项目',
  '',
  '- 项目：示例项目',
  '- 状态：进行中',
  '- 当前阶段：开发',
  '- 当前任务：T-02 手机号登录',
  '- 开始日期：2026-11-20',
  '- 最后更新：2026-11-20 21:00',
  '',
  '## 2026-11-20',
  '',
  '### 任务 T-02 手机号登录（待办 → 进行中）',
  '- 做了什么：开始写登录',
  '- 改了哪些文件：`src/login.ts`',
  '- 验证结果：未验证',
  '- 遗留问题：验证码接口还没拿到 key',
  '- 用时：约 1 小时',
  '- 下一步：等 key 回来继续写',
].join('\n')

const TASKS = [
  '| 编号 | 任务 | 优先级 | 状态 | 预计用时 | 对应需求 | 负责人 |',
  '|------|------|--------|------|----------|----------|--------|',
  '| T-01 | 搭项目骨架 | P0 | 已完成 | 0.5 天 | N-01 | AI |',
  '| T-02 | 手机号登录 | P0 | 进行中 | 1 天 | N-01 | AI |',
  '| T-03 | 今日待办卡片 | P1 | 待办 | 0.5 天 | N-02 | AI |',
].join('\n')

describe('buildProjectSnapshot', () => {
  it('builds a snapshot from real template-shaped files (10 idle days = remind)', () => {
    // T-02 进行中但未出现在日志里：无法推导它跑了多久，不触发“单任务超 7 天”，
    // 只按项目整体停滞 10 天判提醒档。
    const snapshot = buildProjectSnapshot(
      'demo',
      { 'worklog.md': WORKLOG_T01, '03-tasks.md': TASKS },
      new Date(2026, 10, 30),
    )
    expect(snapshot.name).toBe('示例项目')
    expect(snapshot.status).toBe('进行中')
    expect(snapshot.stage).toBe('开发')
    expect(snapshot.lastActive).toBe('2026-11-20')
    expect(snapshot.idleDays).toBe(10)
    expect(snapshot.tier).toBe('remind')
    expect(snapshot.doneTasks).toBe(1)
    expect(snapshot.totalTasks).toBe(3)
    expect(snapshot.progress).toBeCloseTo(1 / 3)
    expect(snapshot.blocked).toEqual([])
    expect(snapshot.keyFiles).toEqual(['src/main.ts'])
  })

  it('warns when one task has been running for over 7 days', () => {
    const snapshot = buildProjectSnapshot(
      'demo',
      { 'worklog.md': WORKLOG, '03-tasks.md': TASKS },
      new Date(2026, 10, 28),
    )
    // 项目只停滞 8 天本应是 remind，但 T-02 自 11-20 起进行中已超 7 天 → warn。
    expect(snapshot.idleDays).toBe(8)
    expect(snapshot.tier).toBe('warn')
  })

  it('never invents a last-active date when the log is empty', () => {
    const snapshot = buildProjectSnapshot('empty', {}, new Date(2026, 10, 30))
    expect(snapshot.lastActive).toBe('')
    expect(snapshot.idleDays).toBeNull()
    expect(snapshot.tier).toBe('ok')
    expect(snapshot.progress).toBeNull()
    expect(snapshot.mallowSignal).toBe(false)
    expect(snapshot.mallow).toBe('idle')
  })

  it('maps acceptance through to celebrate and conditional pass to done', () => {
    const done: ArkProjectSnapshot = buildProjectSnapshot(
      'ship',
      {
        'worklog.md': WORKLOG.replace('进行中', '已完成').replace('2026-11-20 21:00', '2026-11-29 21:00'),
        '03-tasks.md': TASKS,
        '05-acceptance.md': '- 结论：通过\n',
      },
      new Date(2026, 10, 30),
    )
    expect(done.mallow).toBe('celebrate')
    const conditional = buildProjectSnapshot(
      'ship',
      {
        'worklog.md': WORKLOG.replace('进行中', '已完成').replace('2026-11-20 21:00', '2026-11-29 21:00'),
        '03-tasks.md': TASKS,
        '05-acceptance.md': '- 结论：有条件通过\n',
      },
      new Date(2026, 10, 30),
    )
    expect(conditional.mallow).toBe('done')
  })
})

describe('mallowStateFor', () => {
  it('maps real signals only, never fakes a state', () => {
    expect(mallowStateFor({ status: '进行中', tier: 'ok', blockedCount: 0, idleDays: 2 })).toEqual({
      state: 'working', signal: true,
    })
    expect(mallowStateFor({ status: '进行中', tier: 'warn', blockedCount: 0, idleDays: 15 })).toEqual({
      state: 'thinking', signal: true,
    })
    expect(mallowStateFor({ status: '进行中', tier: 'ok', blockedCount: 1, idleDays: 1 })).toEqual({
      state: 'error', signal: true,
    })
    expect(mallowStateFor({ status: '已放弃', tier: 'risk', blockedCount: 0, idleDays: 40 })).toEqual({
      state: 'idle', signal: false,
    })
    expect(mallowStateFor({ status: '未知', tier: 'ok', blockedCount: 0, idleDays: null })).toEqual({
      state: 'idle', signal: false,
    })
  })
})

describe('buildResumeSummary', () => {
  it('answers where / next / blockers from the log and marks gaps honestly', () => {
    const snapshot = buildProjectSnapshot(
      'demo',
      { 'worklog.md': WORKLOG, '03-tasks.md': TASKS },
      new Date(2026, 10, 30),
    )
    const summary = buildResumeSummary(snapshot)
    expect(summary.where).toContain('2026-11-20')
    expect(summary.where).toContain('T-02 手机号登录')
    expect(summary.next).toBe('等 key 回来继续写')
    expect(summary.blockers).toBe('')
    expect(summary.keyFiles).toBe('src/login.ts')
    expect(summary.keyDecisions).toBe('')
  })
})

describe('buildWeeklyReport', () => {
  it('rescues exactly one project: highest progress, then fewest idle days', () => {
    const mk = (slug: string, name: string, idle: number, progress: number | null, tier: StalenessTier): ArkProjectSnapshot => ({
      slug, name, status: '进行中', stage: '开发', currentTask: '', startedAt: '',
      lastActive: '2026-11-01', idleDays: idle, tier, tasks: [], doneTasks: 0, totalTasks: 0,
      progress, worklog: [], nextStep: '', blocked: [], decisions: [], keyFiles: [],
      mallow: 'thinking', mallowSignal: true,
    })
    const report = buildWeeklyReport([
      mk('a', '项目 A', 10, 0.8, 'remind'),
      mk('b', '项目 B', 40, 0.2, 'risk'),
      mk('c', '项目 C', 3, 0.5, 'ok'),
    ])
    expect(report.moved).toEqual(['项目 C'])
    expect(report.rescueOne).toBe('项目 A')
    expect(buildWeeklyReport([mk('c', '项目 C', 3, 0.5, 'ok')]).rescueOne).toBe('')
  })
})

describe('groupArkFiles', () => {
  it('groups by project slug and reports unrecognized files instead of dropping them silently', () => {
    const { projects, ignored } = groupArkFiles([
      { path: 'ark/projects/demo/worklog.md', content: WORKLOG },
      { path: 'ark/projects/demo/03-tasks.md', content: TASKS },
      { path: 'ark/half-done.md', content: '# 半成品清单' },
      { path: 'random.txt', content: 'hi' },
    ])
    expect(Object.keys(projects)).toEqual(['demo'])
    expect(projects.demo['worklog.md']).toBe(WORKLOG)
    expect(ignored).toEqual(['ark/half-done.md', 'random.txt'])
  })
})

describe('todayItems', () => {
  it('picks at most 3 in-progress tasks, P0 first', () => {
    const snapshot = buildProjectSnapshot(
      'demo',
      { 'worklog.md': WORKLOG, '03-tasks.md': TASKS },
      new Date(2026, 10, 30),
    )
    expect(todayItems([snapshot])).toEqual(['示例项目 · T-02 手机号登录'])
    expect(todayItems([])).toEqual([])
  })
})
