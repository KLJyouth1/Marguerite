// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { createApp, h, nextTick } from 'vue'
import i18n from '@/i18n'
import OrchestrationRunCard from './OrchestrationRunCard.vue'
// 窄屏自洽断言需要读样式源码：happy-dom 不解析媒体查询，用 ?raw 读同一份组件文本。
import cardSource from './OrchestrationRunCard.vue?raw'
import type {
  OrchestrationMember,
  OrchestrationRun,
  OrchestrationToolRow,
} from '@/composables/chat/useOrchestrationRuns'

function member(id: string, status: OrchestrationMember['status']): OrchestrationMember {
  return {
    id,
    role: id,
    roleLabel: id,
    task: '生成 HTML 网页',
    status,
    startedAtMs: 1_000,
    elapsedMs: status === 'running' ? null : 120_000,
    summary: status === 'error' ? 'timeout' : 'ok',
    tools: [],
  }
}

/** 真机工具行样本（2026-10-23 截图）：检索调用 + shell 调用。 */
function tool(overrides: Partial<OrchestrationToolRow> = {}): OrchestrationToolRow {
  return {
    id: `tool-${Math.random()}`,
    tool: 'web_search',
    argsPreview: '{"query":"three.js island","max_results":3}',
    outputPreview: '',
    status: 'ok',
    elapsedMs: 693,
    at: '12:00:00',
    ...overrides,
  }
}

function run(overrides: Partial<OrchestrationRun> = {}): OrchestrationRun {
  return {
    runId: 'orch-1',
    form: 'expert',
    goal: '做一个唯美的空岛+树的WEB 3D演示页面',
    status: 'completed',
    startedAtMs: 0,
    endedAtMs: 130_000,
    memberEstimate: 2,
    members: [member('researcher', 'ok'), member('frontend', 'ok')],
    synthesizing: false,
    reply: '',
    error: '',
    ...overrides,
  }
}

function mount(r: OrchestrationRun) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({ render: () => h(OrchestrationRunCard, { run: r, now: 130_000 }) })
  app.use(i18n)
  app.mount(el)
  return { app, el }
}

describe('OrchestrationRunCard —— 完成度必须如实（成员失败不得打成功绿标）', () => {
  it('全部成员成功 → 已完成，且不带 partial 修饰', () => {
    const { app, el } = mount(run())
    const section = el.querySelector('[data-testid="orchestration-run"]')!
    expect(section.textContent).toContain(i18n.global.t('chat.orchestration.runCompleted'))
    expect(section.textContent).not.toContain('失败')
    expect(section.classList.contains('orch-run--partial')).toBe(false)
    app.unmount()
  })

  it('回执 completed 但有成员超时 → 必须显式说明「N 名成员失败」并走 warn 态', () => {
    // 复现实测：前端工程师 120s timeout、零产物，后端仍发 run_completed
    const { app, el } = mount(run({
      members: [member('researcher', 'ok'), member('frontend', 'error')],
    }))
    const section = el.querySelector('[data-testid="orchestration-run"]')!
    expect(section.textContent).toContain(
      i18n.global.t('chat.orchestration.runCompletedPartial', { n: 1 }),
    )
    expect(section.classList.contains('orch-run--partial')).toBe(true)
    // 只有失败成员时报错数要跟着变，不能写死 1
    app.unmount()
    const two = mount(run({
      members: [member('a', 'error'), member('b', 'error')],
    }))
    expect(two.el.textContent).toContain(
      i18n.global.t('chat.orchestration.runCompletedPartial', { n: 2 }),
    )
    two.app.unmount()
  })

  it('整轮失败仍优先显示「执行失败」，不被 partial 覆盖', () => {
    const { app, el } = mount(run({
      status: 'failed',
      members: [member('a', 'error')],
      error: 'boom',
    }))
    const section = el.querySelector('[data-testid="orchestration-run"]')!
    expect(section.textContent).toContain(i18n.global.t('chat.orchestration.runFailed'))
    expect(section.classList.contains('orch-run--failed')).toBe(true)
    expect(section.classList.contains('orch-run--partial')).toBe(false)
    app.unmount()
  })
})

/**
 * 用户要求：每个蜂群一张卡，点进去能看见代理的分工、动作、调用、输出。
 * 此前成员只是扁平列表，工具行只有「名字 + 参数」，输出完全不渲染。
 */
describe('OrchestrationRunCard —— 真实产出文件', () => {
  it('只列成功写入调用，并支持 path: 非 JSON 参数', () => {
    const writer = member('writer', 'ok')
    writer.tools = [
      tool({ tool: 'write_file', argsPreview: '{"path":"src/ok.ts"}', status: 'ok' }),
      tool({ tool: 'write_file', argsPreview: '{"path":"src/running.ts"}', status: 'running' }),
      tool({ tool: 'write_file', argsPreview: '{"path":"src/failed.ts"}', status: 'error' }),
      tool({ tool: 'edit_file', argsPreview: 'path: src/fallback.ts', status: 'ok' }),
    ]
    const { app, el } = mount(run({ members: [writer] }))

    const paths = Array.from(el.querySelectorAll('.orch-run__file-path')).map(node => node.textContent)
    expect(paths).toEqual(['src/ok.ts', 'src/fallback.ts'])
    expect(el.textContent).not.toContain('src/running.ts')
    expect(el.textContent).not.toContain('src/failed.ts')
    app.unmount()
  })

  it('权威来源优先：后端给了 artifacts 就不再用参数正则猜路径', () => {
    // 后端解析的是**完整**工具参数 JSON，正则只能看 500 字符的 argsPreview。
    // 冲突时以后端为准 —— 否则会凭空多出一个并不存在的交付物。
    const writer = member('writer', 'ok')
    writer.artifacts = ['src/real.ts', 'docs/plan.md']
    writer.tools = [
      tool({ tool: 'write_file', argsPreview: '{"path":"src/ghost.ts"}', status: 'ok' }),
    ]
    const { app, el } = mount(run({ members: [writer] }))
    const paths = Array.from(el.querySelectorAll('.orch-run__file-path')).map(node => node.textContent)
    expect(paths).toEqual(['src/real.ts', 'docs/plan.md'])
    expect(el.textContent).not.toContain('src/ghost.ts')
    app.unmount()
  })

  it('旧帧兼容：没有 artifacts 字段时仍按参数回退，升级不能让产物凭空消失', () => {
    const writer = member('writer', 'ok')
    writer.tools = [
      tool({ tool: 'write_file', argsPreview: '{"path":"src/legacy.ts"}', status: 'ok' }),
    ]
    const { app, el } = mount(run({ members: [writer] }))
    expect(el.textContent).toContain('src/legacy.ts')
    app.unmount()
  })

  it('成员卡显示交付条数：分工协同要能一眼看出谁真的交了东西', () => {
    // 一个写了两个文件的成员 + 一个还在跑、什么都没交的成员：只有前者带标记。
    // 「调了 20 次工具但一个文件没写」不该看起来跟真交付一样。
    // 用 running 状态：卡体只在运行中默认展开（已结束的默认收起，见 `open` 的注释）。
    const coder = member('coder', 'ok')
    coder.artifacts = ['a.rs', 'b.rs']
    const talker = member('talker', 'running')
    talker.elapsedMs = null
    const { app, el } = mount(run({ status: 'running', endedAtMs: null, members: [coder, talker] }))
    const marks = el.querySelectorAll('[data-testid="agent-artifacts"]')
    expect(marks).toHaveLength(1)
    expect(marks[0].textContent).toContain(
      i18n.global.t('chat.orchestration.runFileCount', { n: 2 }),
    )
    app.unmount()
  })
})

describe('OrchestrationRunCard —— 分工网格与代理详情', () => {
  function runningRun(): OrchestrationRun {
    const researcher = member('researcher', 'ok')
    researcher.roleLabel = '检索专家'
    researcher.task = '搜集 Three.js 低多边形岛屿的实现资料'
    researcher.tools = [
      tool({
        tool: 'web_search',
        argsPreview: '{"query":"three.js floating island","max_results":3}',
        outputPreview: '1. Three.js floating island\n2. Low poly island tutorial',
      }),
      tool({
        id: 'tool-shell',
        tool: 'shell_exec',
        argsPreview: '{"command":"node --version; ls"}',
        outputPreview: 'v20.11.0\nindex.html',
        elapsedMs: 567,
      }),
    ]
    const frontend = member('frontend', 'running')
    frontend.roleLabel = '前端工程师'
    frontend.task = '实现岛屿页面'
    frontend.elapsedMs = null
    return run({
      runId: 'orch-live',
      status: 'running',
      endedAtMs: null,
      members: [researcher, frontend],
    })
  }

  it('头部进度条按成员完成数推进，并带无障碍语义', () => {
    const { app, el } = mount(runningRun())
    const bar = el.querySelector('.orch-run__track')!
    expect(bar.getAttribute('role')).toBe('progressbar')
    expect(bar.getAttribute('aria-valuenow')).toBe('50')
    expect(bar.getAttribute('aria-label')).toBe(
      i18n.global.t('chat.orchestration.runProgressLabel', { done: 1, total: 2 }),
    )
    // 一条已完成 + 一条运行中 → 1/2（头部进度条右侧的唯一比例文案）
    expect(el.querySelector('.orch-run__ratio')?.textContent?.trim()).toBe('1/2')
    app.unmount()
  })

  it('成员尚未上报时给出「组建中」骨架，而不是像报错的空白', () => {
    const { app, el } = mount(run({
      runId: 'orch-boot',
      status: 'running',
      endedAtMs: null,
      members: [],
      memberEstimate: 3,
    }))
    expect(el.textContent).toContain(i18n.global.t('chat.orchestration.runNoMembers'))
    // 骨架数量跟随预估成员数（3 名 → 3 个占位块），不能与头部计数自相矛盾
    expect(el.querySelectorAll('.orch-skeleton')).toHaveLength(3)
    // 骨架不是可点击的代理卡（不能被误点进详情）
    expect(el.querySelectorAll('[data-testid="orchestration-agent"]')).toHaveLength(0)
    app.unmount()
  })

  it('每个代理一张卡：角色、任务、调用数、状态都在网格里', () => {
    const { app, el } = mount(runningRun())
    const cards = el.querySelectorAll('[data-testid="orchestration-agent"]')
    expect(cards).toHaveLength(2)
    const text = el.textContent || ''
    expect(text).toContain('检索专家')
    expect(text).toContain('前端工程师')
    expect(text).toContain(i18n.global.t('chat.orchestration.runRoster'))
    // 调用数：检索专家 2 次
    expect(cards[0].textContent).toContain(
      i18n.global.t('chat.orchestration.runToolCount', { n: 2 }),
    )
    app.unmount()
  })

  it('点代理进入详情：完整任务 + 逐次调用（参数/输出分别美化）+ 结果', async () => {
    const { app, el } = mount(runningRun())
    ;(el.querySelectorAll('[data-testid="orchestration-agent"]')[0] as HTMLButtonElement).click()
    await nextTick()

    const detail = el.querySelector('[data-testid="orchestration-member-detail"]')!
    expect(detail).toBeTruthy()
    // 分工网格让位给详情
    expect(el.querySelector('[data-testid="orchestration-roster"]')).toBeNull()
    const text = detail.textContent || ''
    expect(text).toContain('搜集 Three.js 低多边形岛屿的实现资料')
    // 两次调用各一张工具卡（默认折叠：过程可见但不喧宾夺主）
    const toolCards = detail.querySelectorAll('[data-testid="tool-invocation"]')
    expect(toolCards).toHaveLength(2)
    expect(text).not.toContain(i18n.global.t('chat.orchestration.runToolOutput'))

    // 展开第一次调用：参数与输出分块渲染
    ;(toolCards[0].querySelector('.tool-inv__head') as HTMLButtonElement).click()
    await nextTick()
    const expanded = toolCards[0].textContent || ''
    expect(expanded).toContain(i18n.global.t('chat.orchestration.runToolArgs'))
    expect(expanded).toContain(i18n.global.t('chat.orchestration.runToolOutput'))

    // JSON 参数被 prettify（带缩进换行），而不是挤成一行原始串
    const pres = Array.from(detail.querySelectorAll('pre'))
    expect(pres.some(pre => pre.textContent?.includes('\n  "query"'))).toBe(true)
    // 输出可见（此前 outputPreview 从未渲染）
    expect(pres.some(pre => pre.textContent?.includes('Low poly island tutorial'))).toBe(true)
    // 代理结论
    expect(text).toContain(i18n.global.t('chat.orchestration.runMemberOutcome'))

    // 返回分工
    ;(detail.querySelector('.orch-detail__back') as HTMLButtonElement).click()
    await nextTick()
    expect(el.querySelector('[data-testid="orchestration-roster"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="orchestration-member-detail"]')).toBeNull()
    app.unmount()
  })

  it('没有工具调用的代理：详情里明确写「尚未调用工具」', async () => {
    const { app, el } = mount(runningRun())
    ;(el.querySelectorAll('[data-testid="orchestration-agent"]')[1] as HTMLButtonElement).click()
    await nextTick()
    const detail = el.querySelector('[data-testid="orchestration-member-detail"]')!
    expect(detail.textContent).toContain(
      i18n.global.t('chat.orchestration.runMemberNoTools'),
    )
    app.unmount()
  })

  /**
   * 真机验收缺陷（2026-10-23，18899 网关真实 swarm）：代理结论与最终答复是 markdown，
   * 但此前按纯文本渲染，用户看到的是 `## 结论`、`**加粗**` 和整张表格的竖线。
   *
   * 注：happy-dom 下 DOMPurify 对块级标签的行为与 Chromium 不一致（会吞标签），
   * 所以这里只断言「原始 markdown 标记不再以字面量出现」；标题/表格的真实渲染
   * 由浏览器端验收脚本确认。
   */
  it('代理结论经 markdown 渲染（不再字面吐出 ## / **）', async () => {
    const live = runningRun()
    live.members[0].summary = '## 结论\n\n**官网**：https://threejs.org/'
    const { app, el } = mount(live)
    ;(el.querySelectorAll('[data-testid="orchestration-agent"]')[0] as HTMLButtonElement).click()
    await nextTick()

    const out = el.querySelector('.orch-detail__out')!
    expect(out.textContent).toContain('结论')
    expect(out.textContent).not.toContain('##')
    expect(out.textContent).not.toContain('**')
    app.unmount()
  })

  it('最终答复也按 markdown 渲染（列表不再是 - 前缀纯文本）', async () => {
    const live = runningRun()
    live.status = 'completed'
    live.endedAtMs = 200_000
    live.reply = '- 要点一\n- 要点二'
    const { app, el } = mount(live)
    // 已结束的卡默认收起 → 先展开
    ;(el.querySelector('.orch-run__toggle') as HTMLButtonElement).click()
    await nextTick()
    ;(el.querySelector('.orch-run__reply-toggle') as HTMLButtonElement).click()
    await nextTick()

    const body = el.querySelector('.orch-run__reply-body')!
    expect(body.querySelectorAll('li')).toHaveLength(2)
    expect(body.textContent).not.toContain('- 要点一')
    app.unmount()
  })
})

/**
 * D9–D12 前端规格（2026-11-10 调研报告 §5 量化 + §6 决策清单）。
 *
 * happy-dom 没有布局引擎，量不到「渲染出来多少像素」；所以这里断言的是
 * **组件交给样式的那个数值**（自定义属性 / data 属性 / DOM 结构），
 * 而不是截图或 getBoundingClientRect —— 前者可机器判定，后者在这个环境里恒为 0。
 */
describe('OrchestrationRunCard —— D9/D10/D11/D12 前端规格', () => {
  /** 后端 D4 字段尚未落地的成员：只有前端已知字段。 */
  function plainMember(id: string, status: OrchestrationMember['status'] = 'ok'): OrchestrationMember {
    return member(id, status)
  }

  /** 分工区只在运行中默认展开，所以这些结构断言都以运行中的轮次为夹具。 */
  function liveRun(overrides: Partial<OrchestrationRun> = {}): OrchestrationRun {
    return run({ status: 'running', endedAtMs: null, ...overrides })
  }

  it('D9 密度契约：行高基准 48/阻塞 72、行距 8、指标间距 12、5 行封顶', () => {
    const { app, el } = mount(run())
    const root = el.querySelector('[data-testid="orchestration-run"]') as HTMLElement
    expect(root.style.getPropertyValue('--orch-row-h-base')).toBe('48px')
    expect(root.style.getPropertyValue('--orch-row-h-blocked')).toBe('72px')
    expect(root.style.getPropertyValue('--orch-row-gap')).toBe('8px')
    expect(root.style.getPropertyValue('--orch-metric-gap')).toBe('12px')
    expect(root.style.getPropertyValue('--orch-rows')).toBe('5')
    app.unmount()
  })

  it('D9 窄屏自洽：5 行上限与行高同源（宽 272 / 窄 312），不许按一种行高算、按另一种渲染', () => {
    const { app, el } = mount(run())
    const root = el.querySelector('[data-testid="orchestration-run"]') as HTMLElement
    const rows = Number(root.style.getPropertyValue('--orch-rows'))
    const baseRowH = Number.parseFloat(root.style.getPropertyValue('--orch-row-h-base'))
    const gap = Number.parseFloat(root.style.getPropertyValue('--orch-row-gap'))

    // ① 上限不是写死的像素，而是「行数 × 行高 + 行距」从同一批变量推导
    const listRule = cardSource.match(/\n\.orch-roster__list\s*\{([\s\S]*?)\n\}/)?.[1] ?? ''
    const maxH = (listRule.match(/max-height:\s*([\s\S]*?);/)?.[1] ?? '').replace(/\s+/g, ' ')
    expect(maxH).toMatch(/var\(--orch-rows[^)]*\)\s*\*\s*var\(--orch-row-h/)
    expect(maxH).toMatch(/\(\s*var\(--orch-rows[^)]*\)\s*-\s*1\s*\)\s*\*\s*var\(--orch-row-gap/)
    expect(maxH).not.toMatch(/\b(?:272|312)px\b/)

    // ② 实际行高由样式表从基准值指派，窄屏只改这一个变量（不另写 min-height）
    const runRule = cardSource.match(/\n\.orch-run\s*\{([\s\S]*?)\n\}/)?.[1] ?? ''
    expect(runRule).toContain('--orch-row-h: var(--orch-row-h-base')
    const narrow = cardSource.match(/@media \(max-width: 767\.98px\)\s*\{([\s\S]*?)\n\}/)?.[1] ?? ''
    const narrowRowH = Number.parseFloat(narrow.match(/--orch-row-h:\s*(\d+)px/)?.[1] ?? '')
    expect(narrowRowH).toBe(56)
    expect(narrow).not.toMatch(/\.orch-agent\s*\{[^}]*min-height/)

    // ③ 同一个公式套两种行高：宽 5×48+4×8=272，窄 5×56+4×8=312
    const cap = (rowH: number) => rows * rowH + (rows - 1) * gap
    expect(cap(baseRowH)).toBe(272)
    expect(cap(narrowRowH)).toBe(312)

    // ④ 骨架占位同样跟随行高，不自己留一个数字
    expect(cardSource).toMatch(/\.orch-skeleton\s*\{[^}]*height:\s*var\(--orch-row-h/)
    app.unmount()
  })

  it('D9 阻塞行：blockedOn 结构体存在 → 72px 行并查表给出原因；字段缺失 → 不编造行', () => {
    const blocked = member('reviewer', 'running')
    Object.assign(blocked, { blockedOn: { code: 'await_approval', params: { action: 'write_file' } } })
    const free = member('coder', 'running')
    const { app, el } = mount(run({ status: 'running', members: [blocked, free] }))

    const rows = Array.from(el.querySelectorAll('[data-testid="orchestration-agent"]'))
    expect(rows[0].getAttribute('data-row-h')).toBe('72')
    expect(rows[1].getAttribute('data-row-h')).toBe('48')
    // 文案由前端查表 + 插值（后端只发稳定码），不是后端原句
    expect(rows[0].querySelector('[data-testid="agent-blocked"]')?.textContent)
      .toContain(i18n.global.t('chat.orchestration.blocked.awaitApproval', { action: 'write_file' }))
    // 没有该字段的成员不得凭空长出一条阻塞行
    expect(rows[1].querySelector('[data-testid="agent-blocked"]')).toBeNull()
    app.unmount()
  })

  it('D3 未知识别码 → unknown 档并保留原码，绝不空白', () => {
    const blocked = member('reviewer', 'running')
    Object.assign(blocked, { blockedOn: { code: 'future_code', params: { x: 1 } } })
    const { app, el } = mount(run({ status: 'running', members: [blocked] }))
    const text = el.querySelector('[data-testid="agent-blocked"]')?.textContent ?? ''
    expect(text).toContain(i18n.global.t('chat.orchestration.blocked.unknown'))
    expect(text).toContain('future_code')
    app.unmount()
  })

  it('D3 阻塞了但没给原因（{}）→ 显示「—」，不编造原因', () => {
    const blocked = member('reviewer', 'running')
    Object.assign(blocked, { blockedOn: {} })
    const { app, el } = mount(run({ status: 'running', members: [blocked] }))
    expect(el.querySelector('[data-testid="agent-blocked"]')?.textContent).toContain('—')
    app.unmount()
  })

  it('D9 指标条固定三列：工具数 / token / 耗时，缺失字段降级为「—」', () => {
    const m = plainMember('researcher')
    m.tools = [tool({ tool: 'web_search' })]
    const { app, el } = mount(liveRun({ members: [m], memberEstimate: 1 }))
    const cells = Array.from(el.querySelectorAll('.orch-agent__metric'))
    expect(cells.map(c => c.getAttribute('data-metric'))).toEqual(['calls', 'tokens', 'elapsed'])
    expect(cells[0].textContent).toContain(i18n.global.t('chat.orchestration.runToolCount', { n: 1 }))
    // 后端还没有 token 计数 → 「—」，不是 0，也不是估算
    expect(cells[1].textContent).toContain('—')
    expect(cells[2].textContent).toContain('120.0s')
    app.unmount()
  })

  it('C4 已终态但没上报耗时 → 「—」+ data-empty，不再显示一个还在涨的秒表', () => {
    const m = plainMember('researcher')
    m.status = 'ok'
    m.elapsedMs = null
    const { app, el } = mount(liveRun({ members: [m], memberEstimate: 1 }))
    const cell = el.querySelector('[data-metric="elapsed"]')!
    // 旧实现会在这里吐 `now - startedAtMs`，一个「已完成」的成员却显示继续增长的秒数。
    expect(cell.textContent!.trim()).toBe('—')
    expect(cell.getAttribute('data-empty')).toBe('true')
    app.unmount()
  })

  it('C4 运行中的成员仍显示本地秒表（本地观测，不是后端回执）', () => {
    const m = plainMember('researcher')
    m.status = 'running'
    m.elapsedMs = null
    const { app, el } = mount(liveRun({ status: 'running', members: [m], memberEstimate: 1 }))
    const cell = el.querySelector('[data-metric="elapsed"]')!
    expect(cell.textContent!.trim()).toMatch(/^\d+s$/)
    expect(cell.getAttribute('data-empty')).toBe('false')
    app.unmount()
  })

  it('C7-k cost_gate：estimate 恒为 null → 只显示成员数，不含金额', () => {
    const r = liveRun({
      notice: {
        code: 'cost_gate',
        params: { reason: 'cost_above_cap', roles: 2, members: 6, estimate: null },
      },
    })
    const { app, el } = mount(r)
    const line = el.querySelector('[data-testid="run-notice"]')
    expect(line).not.toBeNull()
    expect(line!.getAttribute('role')).toBe('status')
    expect(line!.textContent).toContain('6')
    // 后端没有「按成员数估钱」的模型；文案里既不许出现金额，也不许出现
    // 「约 $0.00」或让人以为出错的「成本未知」。
    expect(line!.textContent).not.toMatch(/[$€£¥]/)
    app.unmount()
  })

  it('C7-k 未知 reason → 通用降级（成员数 + 细节见运行记录），不把原码给用户看', () => {
    const r = liveRun({
      notice: {
        code: 'cost_gate',
        params: { reason: 'future_reason', roles: 2, members: 6, estimate: null },
      },
    })
    const { app, el } = mount(r)
    const text = el.querySelector('[data-testid="run-notice"]')!.textContent ?? ''
    expect(text).toContain('6')
    expect(text).toContain(i18n.global.t('chat.orchestration.notice.cost_gate', { members: 6, roles: 2 }))
    expect(text).not.toContain('future_reason')
    app.unmount()
  })

  it('C7-k 未知 code 落后端 message；无 notice 时整行不出现', () => {
    const withNotice = liveRun({
      notice: { code: 'future_notice', message: 'Fresh notice from the gateway.' },
    })
    const one = mount(withNotice)
    expect(one.el.querySelector('[data-testid="run-notice"]')?.textContent).toContain(
      'Fresh notice from the gateway.',
    )
    one.app.unmount()

    const two = mount(liveRun())
    expect(two.el.querySelector('[data-testid="run-notice"]')).toBeNull()
    two.app.unmount()
  })

  it('D10 状态图例：五态各自带图标与文字，不只靠颜色', () => {
    const { app, el } = mount(liveRun())
    const legend = el.querySelector('[data-testid="agent-status-legend"]')!
    expect(legend).not.toBeNull()
    const items = Array.from(legend.querySelectorAll('li'))
    expect(items.map(i => i.getAttribute('data-state'))).toEqual([
      'running', 'ok', 'partial', 'error', 'blocked',
    ])
    for (const item of items) {
      // 图标 + 文字：色盲用户/灰度打印下仍可分辨
      expect(item.querySelector('svg')).not.toBeNull()
      expect((item.textContent || '').trim().length).toBeGreaterThan(0)
    }
    app.unmount()
  })

  it('D11 分母不真实时不打百分比：indeterminate，无 aria-valuenow、无填充、无「n/m」', () => {
    // 后端声明 3 名成员，此刻只上报 1 名 —— 此时 done/total 的分母只是
    // 「已经报到的那些人」，随时会往后退，拿它当百分比就是谎报进度。
    const { app, el } = mount(run({
      status: 'running',
      endedAtMs: null,
      memberEstimate: 3,
      members: [plainMember('a', 'ok')],
    }))
    const meter = el.querySelector('.orch-run__meter')!
    expect(meter.getAttribute('data-progress')).toBe('indeterminate')
    const track = el.querySelector('.orch-run__track')!
    expect(track.getAttribute('role')).toBe('progressbar')
    expect(track.getAttribute('aria-valuenow')).toBeNull()
    expect(track.getAttribute('aria-label')).toBe(
      i18n.global.t('chat.orchestration.runProgressIndeterminate'),
    )
    expect(el.querySelector('.orch-run__fill')).toBeNull()
    expect(el.querySelector('.orch-run__ratio')).toBeNull()
    expect(el.querySelector('[data-testid="orchestration-run"]')!.textContent).not.toMatch(/\d+\s*%/)
    app.unmount()
  })

  it('D11 分母真实时才给确定进度：成员已全部上报 → 百分比 + n/m', () => {
    const { app, el } = mount(run({
      status: 'running',
      endedAtMs: null,
      memberEstimate: 2,
      members: [plainMember('a', 'ok'), plainMember('b', 'running')],
    }))
    expect(el.querySelector('.orch-run__meter')!.getAttribute('data-progress')).toBe('determinate')
    expect(el.querySelector('.orch-run__track')!.getAttribute('aria-valuenow')).toBe('50')
    expect(el.querySelector('.orch-run__ratio')!.textContent?.trim()).toBe('1/2')
    app.unmount()
  })

  it('D12 窄屏折叠的前提：指标条三格中「工具数」可被整体收起', () => {
    const { app, el } = mount(liveRun())
    const strip = el.querySelector('.orch-agent__metrics')!
    expect(strip.getAttribute('data-cols')).toBe('3')
    // ≤720px 折两列时，工具数整格隐藏（而非把三格压成三个字）
    expect(strip.querySelector('[data-metric="calls"]')?.getAttribute('data-collapse')).toBe('drop')
    app.unmount()
  })
})
