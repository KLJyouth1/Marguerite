// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import ArkPanel from './ArkPanel.vue'
import { buildProjectSnapshot } from './ark/arkMarkdown'
import enLocale from '../../locales/en.json'
import zhHansLocale from '../../locales/zh-Hans.json'
import jaLocale from '../../locales/ja.json'
import frLocale from '../../locales/fr.json'
import deLocale from '../../locales/de.json'
import esLocale from '../../locales/es.json'

/**
 * 协作方舟桌面端面板测试：只测真实链路（宿主 prop 快照 / 自选文件解析），
 * 不测任何后端接口（面板不调后端），不使用演示数据冒充真实项目。
 *
 * 面板走 vue-i18n（useI18n），挂载须带一个测试 i18n 实例（McpCatalog.test.ts
 * 的既成模式）；真实 locale JSON 的键齐全性由下面的 "locale files" 块断言。
 */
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
  '### 任务 T-01 搭项目骨架（待办 → 已完成）',
  '- 做了什么：搭好骨架并跑通首页',
  '- 改了哪些文件：`src/main.ts`',
  '- 验证结果：自测通过 2/2',
  '- 遗留问题：暂无（2026-11-20）',
  '- 用时：约 1 小时',
  '- 下一步：开始写登录',
].join('\n')

const TASKS = [
  '| 编号 | 任务 | 优先级 | 状态 | 预计用时 | 对应需求 | 负责人 |',
  '|------|------|--------|------|----------|----------|--------|',
  '| T-01 | 搭项目骨架 | P0 | 已完成 | 0.5 天 | N-01 | AI |',
  '| T-02 | 手机号登录 | P0 | 进行中 | 1 天 | N-01 | AI |',
  '| T-03 | 今日待办卡片 | P1 | 待办 | 0.5 天 | N-02 | AI |',
].join('\n')

/** 挂载测试用的最小 messages——只含本面板渲染的键。 */
const messages = {
  'zh-Hans': {
    arkPanel: {
      title: '协作方舟',
      subtitle: '方向 → 需求 → 开发 → 测试 → 验收 · 本地 Markdown 是唯一事实来源',
      loadLabel: '读取本地 ark/ 文件',
      ignored: '已忽略 {count} 个非方舟文件（{files}）',
      sourceHost: '数据来源：宿主传入的本地 ark/ 快照。',
      sourcePicked: '数据来源：你刚选中的 {count} 个项目的本地 Markdown 文件（本机解析，未上传）。',
      emptyTitle: '还没有读到任何方舟项目。',
      emptyBody1: '把模板复制到本地 ark/ 目录，按模板填好阶段文档与工作日志，再用上面入口选中这些 .md 文件即可看到面板。',
      emptyBody2: '自动发现你机器上的 ark/ 目录尚未接线；选中文件前这里一直是空的。',
      viewsLabel: '面板视图',
      views: { overview: '总览', project: '单项目', log: '日志' },
      stage: '阶段',
      status: '状态',
      progress: '进度',
      noTasks: '未知（无任务）',
      lastActive: '最后活跃',
      idleDays: '停滞 {days} 天',
      unknown: '未知',
      mallow: 'Mallow',
      noSignal: '未接信号',
      tier: { ok: '正常', remind: '提醒', warn: '警告', risk: '烂尾风险' },
      mallowState: { working: '工作中', done: '完成', celebrate: '庆祝', error: '出错', thinking: '思考', idle: '未接信号' },
      openProject: '打开项目',
      halfDone: '半成品区',
      noStalled: '没有停滞项目：全部项目 7 天内都有更新。',
      nextStep: '下一步',
      notRecorded: '（日志中未记录）',
      today: '今日事项',
      noToday: '今日无进行中任务。',
      weekly: '半成品周报',
      weeklyMoved: '本周动了：{items}',
      weeklyMovedNone: '本周动了：无',
      weeklyStalled: '又停了一周：{items}',
      weeklyStalledNone: '又停了一周：无上周档位记录，暂不显示',
      weeklyRescue: '本周建议先救哪一个（只救一个）：{name}',
      weeklyRescueNone: '本周建议先救哪一个（只救一个）：本周无停滞项目，不用救',
      projectLabel: '项目',
      pipelineLabel: '阶段流水线',
      stageName: { direction: '方向', requirements: '需求', develop: '开发', test: '测试', accept: '验收' },
      boardLabel: '任务看板',
      column: { todo: '待办', inProgress: '进行中', toVerify: '待验证', done: '已完成' },
      columnEmpty: '无',
      estimate: '预计 {estimate}',
      notFilled: '未填',
      risks: '风险与阻塞',
      noRisks: '无阻塞，档位正常。',
      blockedItem: '阻塞：{task}',
      idleTier: '停滞 {days} 天，档位：{tier}',
      resume: '断点续做摘要',
      resumeWhere: '上次做到哪',
      resumeNext: '下一步是什么',
      resumeBlockers: '阻塞是什么',
      resumeFiles: '关键文件',
      resumeDecisions: '关键决策',
      noBlockedRecord: '暂无记录的阻塞',
      logNote: '下面是 worklog.md 的只读渲染。写回日志未接线：要追加日志请在编辑器里改 ark/projects/{slug}/worklog.md，改完重新选文件读取。',
      noLog: '该项目还没有日志条目。',
      loadErrorNoArk: '选中的文件里没有可识别的方舟文件。',
      loadErrorRead: '读取文件失败：{error}',
    },
  },
}

function mountPanel(props: Record<string, unknown> = {}) {
  const i18n = createI18n({ legacy: false, locale: 'zh-Hans', fallbackLocale: 'en', messages })
  return mount(ArkPanel, { props, global: { plugins: [i18n] } })
}

function demoProject() {
  // 固定“今天”为 2026-11-30：停滞 10 天 → 提醒档；T-02 未入日志，不触发单任务超期。
  return buildProjectSnapshot('demo', { 'worklog.md': WORKLOG, '03-tasks.md': TASKS }, new Date(2026, 10, 30))
}

describe('ArkPanel', () => {
  it('shows an honest empty state with no projects and no fake data', () => {
    const wrapper = mountPanel()
    expect(wrapper.find('[data-testid="ark-empty"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="ark-overview"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('还没有读到任何方舟项目')
    expect(wrapper.text()).toContain('自动发现你机器上的')
  })

  it('renders host-supplied snapshots: cards, tier badge, today items, weekly report', () => {
    const project = demoProject()
    expect(project.tier).toBe('remind')
    const wrapper = mountPanel({ projects: [project] })
    expect(wrapper.find('[data-testid="ark-empty"]').exists()).toBe(false)
    const card = wrapper.find('[data-testid="ark-card-demo"]')
    expect(card.exists()).toBe(true)
    expect(card.text()).toContain('示例项目')
    expect(wrapper.find('[data-testid="ark-tier-demo"]').text()).toBe('提醒')
    expect(wrapper.find('[data-testid="ark-today"]').text()).toContain('T-02 手机号登录')
    expect(wrapper.find('[data-testid="ark-weekly"]').text()).toContain('本周建议先救哪一个')
    expect(wrapper.find('[data-testid="ark-weekly"]').text()).toContain('示例项目')
    expect(wrapper.find('[data-testid="ark-half-done"]').text()).toContain('停滞 10 天')
    expect(wrapper.text()).toContain('Mallow：思考')
  })

  it('opens the single-project view with pipeline, board and resume summary', async () => {
    const wrapper = mountPanel({ projects: [demoProject()] })
    await wrapper.find('[data-testid="ark-open-demo"]').trigger('click')
    expect(wrapper.find('[data-testid="ark-project"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="ark-pipeline"]').text()).toContain('开发')
    expect(wrapper.find('[data-testid="ark-task-T-02"]').exists()).toBe(true)
    const resume = wrapper.find('[data-testid="ark-resume"]')
    expect(resume.text()).toContain('开始写登录')
    expect(resume.text()).toContain('暂无记录的阻塞')
  })

  it('renders the worklog read-only and says write-back is not wired', async () => {
    const wrapper = mountPanel({ projects: [demoProject()] })
    await wrapper.find('[data-testid="ark-view-log"]').trigger('click')
    const log = wrapper.find('[data-testid="ark-log"]')
    expect(log.exists()).toBe(true)
    expect(log.text()).toContain('2026-11-20')
    expect(log.text()).toContain('写回日志未接线')
  })

  it('reads user-picked local files into snapshots (FileReader path)', async () => {
    const wrapper = mountPanel()
    const input = wrapper.find('[data-testid="ark-file-input"]')
    const worklog = new File([WORKLOG], 'worklog.md', { type: 'text/markdown' })
    const tasks = new File([TASKS], '03-tasks.md', { type: 'text/markdown' })
    Object.defineProperty(input.element, 'files', { value: [worklog, tasks] })
    await input.trigger('change')
    // FileReader 回调 + Vue 重渲染要多轮事件循环：轮询等面板出现，最多 2 秒。
    await waitFor(() => !wrapper.find('[data-testid="ark-empty"]').exists(), () => wrapper.vm.$nextTick())
    expect(wrapper.find('[data-testid="ark-empty"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="ark-card-demo"]').exists()).toBe(false)
    // 普通多选无相对路径：整批文件当作一个项目（slug 取 worklog 项目名）。
    expect(wrapper.text()).toContain('示例项目')
    expect(wrapper.find('[data-testid="ark-source"]').text()).toContain('你刚选中的')
  })

  it('reports unrecognized files instead of dropping them silently', async () => {
    const wrapper = mountPanel()
    const input = wrapper.find('[data-testid="ark-file-input"]')
    const junk = new File(['hello'], 'random.txt', { type: 'text/plain' })
    Object.defineProperty(input.element, 'files', { value: [junk] })
    await input.trigger('change')
    await waitFor(() => wrapper.find('[data-testid="ark-load-error"]').exists(), () => wrapper.vm.$nextTick())
    expect(wrapper.find('[data-testid="ark-load-error"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="ark-empty"]').exists()).toBe(true)
  })
})

/** 轮询等一个条件成立（FileReader 回调 + Vue 重渲染要多轮事件循环）。 */
async function waitFor(condition: () => boolean, nextTick: () => Promise<void>, ms = 2000): Promise<void> {
  const start = Date.now()
  while (!condition()) {
    if (Date.now() - start > ms) return
    await new Promise(resolve => setTimeout(resolve, 10))
    await nextTick()
  }
}

describe('locale files', () => {
  function flatten(obj: unknown, prefix = '', out: Record<string, unknown> = {}): Record<string, unknown> {
    if (obj && typeof obj === 'object' && !Array.isArray(obj)) {
      for (const [key, value] of Object.entries(obj as Record<string, unknown>)) {
        flatten(value, prefix ? `${prefix}.${key}` : key, out)
      }
    } else {
      out[prefix] = obj
    }
    return out
  }

  it('defines every arkPanel.* key the panel renders in all six locales', () => {
    const enFlat = flatten((enLocale as Record<string, unknown>).arkPanel)
    const needed = Object.keys(enFlat)
    expect(needed.length).toBeGreaterThan(30)
    for (const [name, locale] of [
      ['zh-Hans', zhHansLocale],
      ['ja', jaLocale],
      ['fr', frLocale],
      ['de', deLocale],
      ['es', esLocale],
    ] as const) {
      const flat = flatten((locale as Record<string, unknown>).arkPanel)
      for (const key of needed) {
        expect(key in flat, `${name} 缺 arkPanel.${key}`).toBe(true)
        expect(typeof flat[key], `${name} arkPanel.${key}`).toBe('string')
      }
    }
  })

  it('defines every packs.ark* key in all six locales (pack name/desc/action/blocker)', () => {
    const packKeys = ['ark', 'arkDirection', 'arkRequirements', 'arkDevelop', 'arkTest', 'arkAccept']
    for (const key of packKeys) {
      for (const [name, locale] of [
        ['en', enLocale],
        ['zh-Hans', zhHansLocale],
        ['ja', jaLocale],
        ['fr', frLocale],
        ['de', deLocale],
        ['es', esLocale],
      ] as const) {
        expect((locale as Record<string, unknown>).packs, `${name} 缺 packs`).toBeDefined()
        const packs = (locale as Record<string, unknown>).packs as Record<string, unknown>
        expect(key in packs, `${name} 缺 packs.${key}`).toBe(true)
      }
    }
  })
})
