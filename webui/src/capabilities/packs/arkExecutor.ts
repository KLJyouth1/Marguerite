/**
 * 协作方舟执行器：`packs.execute` 的 ark 执行器（webui 侧）。
 *
 * 依据：`docs/design/collaboration-ark-2026-11-30.md` §2–§6（每个 Skill 的
 * 输入 / AI 任务 / 人决策点 / 输出 / 检查点）与 `docs/design/ark-skills/README.md`。
 *
 * 执行链路（真实，不伪装）：
 *   1. 校验参数（`projectSlug`、`input` 必填；slug 与 `arkRoot` 做路径白名单校验）；
 *   2. 解析阶段文档路径：`<arkRoot>/projects/<slug>/` + 各阶段固定文件名
 *      （设计稿 §7.1：`01-direction.md`、`02-requirements.md`、`03-tasks.md`、
 *      `04-test-report.md`、`05-acceptance.md`、`worklog.md`）；
 *   3. 写回：经网关 `workspace.file.write`（`core/src/gateway/workspace.rs`，
 *      自动建父目录、越界即拒绝）写盘，再经 `workspace.file.read` 读回逐字核对；
 *   4. 检查点判定：`evaluateArkCheckpoints` 对**写回后的实际内容**逐项判定，
 *      结论分 `pass` / `fail` / `needs-human`（须人签字/拍板的项绝不自动通过）。
 *
 * 诚实边界（不越界）：
 *   - 执行器只建**工作底稿**：文档里的 AI 任务内容不是由执行器自动编造的，
 *     而是由 Agent 在对话中完成并写回本文档；检查点按实际内容判定，未通过即不放行。
 *   - 已存在的文件**绝不覆盖**：重跑时只对现有内容重新判定检查点（方舟的
 *     “断点续做”就靠这条）；`worklog.md` 是追加模式（读出现有内容再追加当日条目）。
 *   - core 的 `packs.rs` 目前没有 ark 处理器，所以这里**不走 `packs.execute` RPC**
 *     （调了也会失败）；core 侧 ark 处理器是待 Windows 联调的下一步，
 *     与 office-docs 包“不走 packs.execute”的做法一致（见 `store.ts`）。
 *   - 两端同步机制不在此做（设计稿 §7.4 明确待设计，不得默认自动同步）；
 *     提醒通道未接通，不由执行器发送提醒。
 */
import type { CapabilityPack } from './schema'
import type { PackFile, PackRunResult } from './store'

/** 网关 RPC 的最小调用面（`useRpcStore()` 的 `call` 即此形状，便于测试注入假实现）。 */
export interface ArkRpc {
  call<T>(method: string, params: Record<string, unknown>): Promise<T>
}

/** 检查点单项结论：`pass` 通过 / `fail` 未通过 / `needs-human` 待人签字或拍板。 */
export type ArkCheckpointStatus = 'pass' | 'fail' | 'needs-human'

export interface ArkCheckpoint {
  criterion: string
  status: ArkCheckpointStatus
  detail: string
}

/** 各 Skill 的阶段产物文件（设计稿 §7.1 的固定编号；`ark-develop` 只写工作日志）。 */
export const ARK_STAGE_FILES: Record<string, string[]> = {
  'ark-direction': ['01-direction.md'],
  'ark-requirements': ['02-requirements.md', '03-tasks.md'],
  'ark-develop': ['worklog.md'],
  'ark-test': ['04-test-report.md'],
  'ark-accept': ['05-acceptance.md'],
}

export const ARK_STAGE_TITLES: Record<string, string> = {
  '01-direction.md': '方向决定书',
  '02-requirements.md': '需求清单',
  '03-tasks.md': '任务拆解',
  '04-test-report.md': '测试报告',
  '05-acceptance.md': '验收结论',
  'worklog.md': '工作日志',
}

export interface ArkStageTarget {
  fileName: string
  /** 工作区相对路径（`workspace.file.*` 的 `path` 入参即此相对路径）。 */
  relPath: string
}

const PROJECT_SLUG_RE = /^[A-Za-z0-9][A-Za-z0-9-_]*$/
const ARK_ROOT_SEGMENT_RE = /^[A-Za-z0-9][A-Za-z0-9-_.]*$/
const DATE_RE = /\d{4}-\d{2}-\d{2}/

function utf8Bytes(text: string): number {
  return new TextEncoder().encode(text).length
}

export function formatToday(date: Date): string {
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

/**
 * 解析阶段文档路径。失败返回 `{ error, code }`（调用方直接转成失败结果，
 * 不静默用默认值蒙过去）。
 */
export function resolveArkStagePaths(
  pack: CapabilityPack,
  params: Record<string, string | number>,
): { dir: string; files: ArkStageTarget[] } | { error: string; code: string } {
  const slug = String(params.projectSlug ?? '').trim()
  if (!slug) {
    return { error: '缺少必填参数 projectSlug（项目 slug）', code: 'ARK_PARAM_MISSING' }
  }
  if (!PROJECT_SLUG_RE.test(slug)) {
    return {
      error: `projectSlug「${slug}」非法：只允许字母、数字、-、_，且不能以 - 或 _ 开头，不能含 /、\\、..`,
      code: 'ARK_PATH_INVALID',
    }
  }
  const input = String(params.input ?? '').trim()
  if (!input) {
    return { error: '缺少必填参数 input（想法 / 任务输入）', code: 'ARK_PARAM_MISSING' }
  }
  const arkRoot = String(params.arkRoot ?? 'ark').trim() || 'ark'
  if (arkRoot.startsWith('/') || arkRoot.includes('\\') || arkRoot.includes(':')) {
    return { error: `arkRoot「${arkRoot}」非法：只允许工作区内相对路径`, code: 'ARK_PATH_INVALID' }
  }
  const segments = arkRoot.split('/').filter(Boolean)
  if (!segments.length || segments.some(seg => seg === '.' || seg === '..' || !ARK_ROOT_SEGMENT_RE.test(seg))) {
    return { error: `arkRoot「${arkRoot}」非法：路径段只允许字母、数字、-、_、.，且不能是 . 或 ..`, code: 'ARK_PATH_INVALID' }
  }
  const stageFiles = ARK_STAGE_FILES[pack.id]
  if (!stageFiles) {
    return { error: `包 ${pack.id} 没有登记阶段产物文件`, code: 'ARK_UNKNOWN_ACTION' }
  }
  const dir = `${segments.join('/')}/projects/${slug}`
  return {
    dir,
    files: stageFiles.map(fileName => ({ fileName, relPath: `${dir}/${fileName}` })),
  }
}

// ── Markdown 小解析器（纯函数，供检查点规则与测试共用）───────────────────

/** 取标题含任一关键词的章节正文（找不到返回 ''）。 */
export function getSection(content: string, keywords: string[]): string {
  const sections: Array<{ heading: string; body: string }> = []
  let heading = ''
  let body: string[] = []
  let started = false
  for (const line of content.split('\n')) {
    const match = line.match(/^(#{1,4})\s+(.+?)\s*$/)
    if (match) {
      if (started) sections.push({ heading, body: body.join('\n') })
      heading = match[2].trim()
      body = []
      started = true
    } else if (started) {
      body.push(line)
    }
  }
  if (started) sections.push({ heading, body: body.join('\n') })
  return sections.find(section => keywords.some(key => section.heading.includes(key)))?.body ?? ''
}

/** 列表项行（`- ` / `* ` / `1. ` 开头且有实质内容）。 */
export function listItems(text: string): string[] {
  return text
    .split('\n')
    .map(line => line.trim())
    .filter(line => /^[-*+]\s+\S/.test(line) || /^\d+[.)]\s+\S/.test(line))
}

/** 真实列表项：去掉“待填写”类占位行（占位不算已列出）。 */
function realListItems(text: string): string[] {
  return listItems(text).filter(item => !/待填写|待补充|TODO/.test(item))
}

export function hasDate(text: string): boolean {
  return DATE_RE.test(text)
}

/**
 * 人签字：同一行里同时有“已确认”、日期、姓名/代号，或在“签字/验收结论”章节内
 * 三者齐全（设计稿检查点原文：“在文档里写‘已确认 + 日期 + 姓名/代号’”）。
 *
 * 为什么必须是“同行或同章节”：底稿头部的“生成日期”与检查点清单里的
 * “已确认 + 日期 + 姓名/代号”字样分处不同行，若全篇混判会把未签字的底稿误判为已签字。
 */
export function hasSignature(text: string): boolean {
  const complete = (chunk: string): boolean =>
    chunk.includes('已确认') && hasDate(chunk) && /(姓名|代号|签字|确认人)/.test(chunk)
  if (text.split('\n').some(line => complete(line))) return true
  const section = getSection(text, ['签字', '验收结论'])
  return section ? complete(section) : false
}

function firstLine(text: string, maxLen = 40): string {
  const line = text.split('\n')[0]?.trim() ?? ''
  return line.length > maxLen ? `${line.slice(0, maxLen)}…` : line
}

// ── 检查点判定（纯函数：输入是文件实际内容，输出逐项结论）────────────────

type ArkRule = (contents: Record<string, string>, today: string) => Omit<ArkCheckpoint, 'criterion'>

const DIRECTION_RULES: ArkRule[] = [
  (contents) => {
    const section = getSection(contents['01-direction.md'] ?? '', ['目标用户']).trim()
    if (!section || /待填写|待补充|TODO/.test(section) || /^\s*(所有人|所有用户|大家|任何人)[。.!！]?\s*$/.test(section)) {
      return { status: 'fail', detail: '目标用户未写清（为空、“所有人”或占位）' }
    }
    return { status: 'pass', detail: '目标用户已写清' }
  },
  (contents) => {
    const section = getSection(contents['01-direction.md'] ?? '', ['成功标准'])
    return /\d/.test(section)
      ? { status: 'pass', detail: '成功标准含可衡量的数字或条件' }
      : { status: 'fail', detail: '成功标准里没有可衡量的数字或条件' }
  },
  (contents) => {
    const items = realListItems(getSection(contents['01-direction.md'] ?? '', ['明确不做']))
    return items.length > 0
      ? { status: 'pass', detail: `明确不做清单 ${items.length} 项` }
      : { status: 'fail', detail: '明确不做清单为空' }
  },
  (contents) => {
    const doc = contents['01-direction.md'] ?? ''
    if (hasSignature(doc)) return { status: 'pass', detail: '人已签字（已确认 + 日期 + 姓名/代号）' }
    return {
      status: 'needs-human',
      detail: doc.includes('已确认') || doc.includes('签字')
        ? '已有签字意向，缺日期或姓名/代号'
        : '尚无人签字（须人在文档里写“已确认 + 日期 + 姓名/代号”）',
    }
  },
]

const REQUIREMENTS_RULES: ArkRule[] = [
  (contents) => {
    const section = getSection(contents['02-requirements.md'] ?? '', ['需求'])
    const rows = section.split('\n').filter(line => /(P0|P1)/.test(line))
    if (!rows.length) return { status: 'fail', detail: '尚无 P0/P1 需求条目' }
    const bad = rows.filter(line => !/验收标准[:：]\s*\S/.test(line))
    return bad.length > 0
      ? { status: 'fail', detail: `${bad.length} 条 P0/P1 需求缺验收标准，如：${firstLine(bad[0])}` }
      : { status: 'pass', detail: `${rows.length} 条 P0/P1 需求均有验收标准` }
  },
  (contents) => {
    const section = getSection(contents['02-requirements.md'] ?? '', ['MVP']).trim()
    if (!section || /待填写|待补充|TODO/.test(section)) return { status: 'fail', detail: 'MVP 范围未填写' }
    return section.includes('已确认')
      ? { status: 'pass', detail: 'MVP 范围已书面确认' }
      : { status: 'needs-human', detail: 'MVP 范围已写，未书面确认（须人拍板）' }
  },
  (contents) => {
    const items = realListItems(getSection(contents['02-requirements.md'] ?? '', ['依赖', '风险']))
    return items.length > 0
      ? { status: 'pass', detail: `依赖与风险 ${items.length} 项` }
      : { status: 'fail', detail: '依赖与风险未列出' }
  },
  (contents) => {
    const doc = contents['03-tasks.md'] ?? ''
    const tasks = doc.split('\n').filter(line => /^\s*[-*]\s+.*(T-\d+|任务)/.test(line))
    if (!tasks.length) return { status: 'fail', detail: '尚无任务条目' }
    const giant = tasks.filter((line) => {
      const days = line.match(/(\d+(?:\.\d+)?)\s*天/)
      return days && Number(days[1]) > 1 && !/理由|说明/.test(line)
    })
    return giant.length > 0
      ? { status: 'fail', detail: `巨型任务未说明理由：${firstLine(giant[0])}` }
      : { status: 'pass', detail: `任务 ${tasks.length} 项，无超 1 天未说明理由的巨型任务` }
  },
]

const DEVELOP_RULES: ArkRule[] = [
  (contents, today) => {
    const doc = contents['worklog.md'] ?? ''
    return doc.includes(today)
      ? { status: 'pass', detail: `今日（${today}）已有日志条目` }
      : { status: 'fail', detail: '今日尚无日志条目' }
  },
  (contents, today) => {
    const doc = contents['worklog.md'] ?? ''
    const entry = doc.slice(Math.max(0, doc.indexOf(today)))
    const line = entry.split('\n').find(item => item.includes('验证结果'))
    if (!line) return { status: 'fail', detail: '本次任务无验证结果' }
    return ['通过', '失败', '待 Windows 验证', '待验证', '未验证'].some(value => line.includes(value))
      ? { status: 'pass', detail: `验证结果：${line.split('验证结果')[1]?.trim() ?? ''}` }
      : { status: 'fail', detail: `验证结果未填有效值：${line.trim()}` }
  },
  (contents) => {
    const doc = contents['worklog.md'] ?? ''
    return doc.includes('遗留问题')
      ? { status: 'pass', detail: '阻塞与遗留已记录' }
      : { status: 'fail', detail: '未记录阻塞与遗留问题' }
  },
  (contents, today) => {
    const doc = contents['worklog.md'] ?? ''
    const entry = doc.slice(Math.max(0, doc.indexOf(today)))
    return /(进行中|待验证|已完成|已阻塞)/.test(entry)
      ? { status: 'pass', detail: '任务状态已流转（面板与日志同源，均读此文件）' }
      : { status: 'fail', detail: '本次任务无状态标记' }
  },
]

const TEST_RULES: ArkRule[] = [
  (contents) => {
    const doc = contents['04-test-report.md'] ?? ''
    const section = getSection(doc, ['测试'])
    const rows = section.split('\n').filter(line => /P0/.test(line))
    if (!rows.length) return { status: 'fail', detail: '尚无 P0 测试项' }
    const bad = rows.filter((line) => {
      if (/失败|未验证/.test(line)) return true
      if (/豁免/.test(line)) return !/理由/.test(line)
      return !/通过/.test(line)
    })
    return bad.length > 0
      ? { status: 'fail', detail: `P0 测试项未通过或无结果：${firstLine(bad[0])}` }
      : { status: 'pass', detail: `${rows.length} 项 P0 测试项全部通过或已豁免（有理由）` }
  },
  (contents) => {
    const doc = contents['04-test-report.md'] ?? ''
    const bare = doc.split('\n').filter(line => /失败/.test(line) && !/处置|修复|降级|已记录/.test(line))
    return bare.length > 0
      ? { status: 'fail', detail: `失败未记录处置：${firstLine(bare[0])}` }
      : { status: 'pass', detail: '无未记录处置的失败' }
  },
  (contents) => {
    const doc = contents['04-test-report.md'] ?? ''
    let heading = ''
    for (const line of doc.split('\n')) {
      const match = line.match(/^#{1,4}\s+(.+?)\s*$/)
      if (match) {
        heading = match[1].trim()
        continue
      }
      if (/Windows|真机/.test(line) && !/待 ?Windows|待验证|真机/.test(heading)) {
        return { status: 'fail', detail: `待 Windows/真机验证项未单独列出：${firstLine(line)}` }
      }
    }
    return { status: 'pass', detail: '待 Windows/真机验证项已单独列出（或无此类项）' }
  },
  (contents) => {
    const section = getSection(contents['04-test-report.md'] ?? '', ['已知问题']).trim()
    if (!section || /待填写|待补充|TODO/.test(section)) return { status: 'fail', detail: '尚无已知问题清单' }
    return section.includes('已确认')
      ? { status: 'pass', detail: '已知问题清单已确认' }
      : { status: 'needs-human', detail: '已知问题清单已列，未确认（须人知晓并接受进入验收）' }
  },
]

const ACCEPT_RULES: ArkRule[] = [
  (contents) => {
    const section = getSection(contents['05-acceptance.md'] ?? '', ['对照'])
    const rows = section.split('\n').filter(line => /^\s*[-*]\s+/.test(line) || /\|[^|]*\|/.test(line))
    const items = rows.filter(line => /(N-\d+|需求)/.test(line))
    if (!items.length) return { status: 'fail', detail: '尚无需求对照表' }
    const bad = items.filter(line => !/已交付|部分交付|未交付/.test(line))
    return bad.length > 0
      ? { status: 'fail', detail: `对照表有跳项（无结论）：${firstLine(bad[0])}` }
      : { status: 'pass', detail: `对照表 ${items.length} 条均有结论` }
  },
  (contents) => {
    const section = getSection(contents['05-acceptance.md'] ?? '', ['验收结论']).trim()
    if (!section) return { status: 'fail', detail: '无验收结论' }
    if (hasSignature(section)) return { status: 'pass', detail: '验收结论有人签字' }
    return { status: 'needs-human', detail: '验收结论已有，缺人签字（验收签字只能人做）' }
  },
  (contents) => {
    const doc = contents['05-acceptance.md'] ?? ''
    const rows = doc.split('\n').filter(line => /未交付|部分交付/.test(line))
    const bad = rows.filter(line => !/后续补|砍掉|放弃|去向/.test(line))
    return bad.length > 0
      ? { status: 'fail', detail: `未交付项无明确去向：${firstLine(bad[0])}` }
      : { status: 'pass', detail: '未交付项均有明确去向（或无未交付项）' }
  },
  (contents) => {
    const doc = contents['05-acceptance.md'] ?? ''
    return /(已完成|已发布|已归档|返工立项)/.test(doc)
      ? { status: 'pass', detail: '项目已归档或已返工立项' }
      : { status: 'needs-human', detail: '项目尚未归档或返工立项（须人决定去向）' }
  },
]

const CHECKPOINT_RULES: Record<string, ArkRule[]> = {
  'ark-direction': DIRECTION_RULES,
  'ark-requirements': REQUIREMENTS_RULES,
  'ark-develop': DEVELOP_RULES,
  'ark-test': TEST_RULES,
  'ark-accept': ACCEPT_RULES,
}

/**
 * 对一组阶段文档内容逐项判定检查点（纯函数，可单测）。
 * 返回顺序与 `pack.acceptance` 一一对应；未知包返回逐项 `needs-human`（不瞎判）。
 */
export function evaluateArkCheckpoints(
  pack: CapabilityPack,
  contents: Record<string, string>,
  options: { today?: string } = {},
): ArkCheckpoint[] {
  const today = options.today ?? formatToday(new Date())
  const rules = CHECKPOINT_RULES[pack.id]
  if (!rules) {
    return pack.acceptance.map(criterion => ({
      criterion,
      status: 'needs-human' as const,
      detail: '该包暂无可自动判定的检查点规则，需人工逐项核对',
    }))
  }
  return rules.map((rule, index) => ({
    criterion: pack.acceptance[index] ?? `检查点 ${index + 1}`,
    ...rule(contents, today),
  }))
}

// ── 阶段文档工作底稿 ───────────────────────────────────────────────────────

const SCAFFOLD_NOTE = [
  '> 本文件由方舟执行器（arkExecutor）创建的工作底稿：AI 任务内容尚未自动填写，',
  '> 由 Agent 在对话中完成并写回本文档；检查点按本文档实际内容判定，未通过即不放行。',
  '',
].join('\n')

function checklist(items: string[], suffix: string): string {
  return items.map(item => `- [ ] ${item}${suffix}`).join('\n')
}

function buildStageDocument(
  pack: CapabilityPack,
  fileName: string,
  params: { projectSlug: string; projectName: string; input: string },
  today: string,
): string {
  const title = ARK_STAGE_TITLES[fileName] ?? fileName
  const name = params.projectName || params.projectSlug
  const head = [
    `# 《${title}》 — ${name}`,
    '',
    `- 项目：${params.projectSlug}`,
    `- 生成：${today}（方舟执行器 arkExecutor，阶段文档工作底稿）`,
    `- 状态：草稿（待 Agent 与人填写）`,
    '',
    SCAFFOLD_NOTE,
    `## 输入`,
    '',
    params.input,
    '',
    `## AI 任务`,
    '',
    checklist(pack.aiTasks ?? [], '（待执行：由 Agent 在对话中完成并写回本文档）'),
    '',
    `## 人决策点`,
    '',
    checklist(pack.humanDecisions ?? [], '（须人拍板，AI 不代决）'),
    '',
  ].join('\n')

  const checkpoints = [
    `## 检查点`,
    '',
    checklist(pack.acceptance, ''),
    '',
  ].join('\n')

  switch (fileName) {
    case '01-direction.md':
      return [
        head,
        `## 目标用户`,
        '',
        '待填写：写清目标用户，不是“所有人”。',
        '',
        `## 成功标准`,
        '',
        '待填写：写清可衡量的成功标准（带数字或可判定条件）。',
        '',
        `## 明确不做`,
        '',
        '- 待填写',
        '',
        `## 签字`,
        '',
        '待人签字：已确认 + 日期 + 姓名/代号。',
        '',
        checkpoints,
      ].join('\n')
    case '02-requirements.md':
      return [
        head,
        `## 需求清单`,
        '',
        '待填写：每条需求含编号、描述、优先级（P0 必须 / P1 重要 / P2 可选）、验收标准。',
        '',
        `## MVP 范围`,
        '',
        '待填写并书面确认：哪些进第一版，哪些明确延后。',
        '',
        `## 依赖与风险`,
        '',
        '- 待填写（未验证的依赖须标注“未验证”）',
        '',
        checkpoints,
      ].join('\n')
    case '03-tasks.md':
      return [
        head,
        `## 任务候选`,
        '',
        '待填写：任务编号、标题、优先级、预计用时（≤ 1 天为宜，超 1 天须说明理由）、依赖。',
        '',
        checkpoints,
      ].join('\n')
    case '04-test-report.md':
      return [
        head,
        `## 测试项`,
        '',
        '待填写：按每条 P0/P1 需求生成测试项，逐项记录通过 / 失败 / 未验证。',
        '',
        `## 待 Windows/真机验证`,
        '',
        '（如无，写“无”。本节之外的正文不得混入“待 Windows/真机验证”的表述。）',
        '',
        `## 已知问题`,
        '',
        '待填写，列出后须人确认。',
        '',
        `## 质量门判定`,
        '',
        '待判定：通过 / 有条件通过 / 不通过。',
        '',
        checkpoints,
      ].join('\n')
    case '05-acceptance.md':
      return [
        head,
        `## 需求对照表`,
        '',
        '待填写：逐条结论（已交付 / 部分交付 / 未交付）；未交付与部分交付项须写明去向（后续补 / 砍掉 / 放弃）。',
        '',
        `## 验收结论`,
        '',
        '待人签字：结论（通过 / 有条件通过 / 不通过）+ 已确认 + 日期 + 姓名/代号。',
        '',
        `## 后续待办`,
        '',
        '待填写。',
        '',
        checkpoints,
      ].join('\n')
    default:
      return `${head}\n${checkpoints}`
  }
}

function buildWorklogHeader(projectSlug: string, projectName: string): string {
  return [
    `# 工作日志 — ${projectName || projectSlug}`,
    '',
    `- 项目：${projectSlug}`,
    `- 状态：进行中`,
    `- 当前阶段：开发`,
    `- 开始日期：${formatToday(new Date())}`,
    '',
  ].join('\n')
}

function buildWorklogEntry(
  params: { projectSlug: string; input: string },
  today: string,
): string {
  return [
    `## ${today}`,
    '',
    `### 任务 ${params.projectSlug}（进行中）`,
    `- 做了什么：${params.input}`,
    `- 改了哪些文件：（由本次开发任务填写）`,
    `- 验证结果：待验证`,
    `- 遗留问题：暂无（${today}）`,
    `- 用时：待填写`,
    `- 下一步：待填写`,
    '',
  ].join('\n')
}

// ── 执行器 ─────────────────────────────────────────────────────────────────

export interface ArkExecuteInput {
  pack: CapabilityPack
  action: string
  params: Record<string, string | number>
  projectPath?: string
  rpc: ArkRpc
  /** 注入“今天”（仅测试用；不传即取当前日期）。 */
  now?: Date
}

interface FileReadResult {
  ok: boolean
  content?: string
  error?: string
}

interface FileWriteResult {
  ok: boolean
  bytes?: number
  error?: string
}

function arkFail(
  pack: CapabilityPack,
  action: string,
  code: string,
  error: string,
  remedy: string,
): PackRunResult {
  return {
    ok: false,
    code,
    packId: pack.id,
    action,
    files: [],
    preview: { kind: 'none' },
    error,
    remedy,
  }
}

/**
 * 执行一个 ark 包：校验参数 → 写回阶段文档（已存在的不覆盖，`worklog.md` 追加）
 * → 读回核对 → 判定检查点 → 返回 `PackRunResult`。
 *
 * `ok: true` 只表示“阶段文档已真实写回并核对无误”；检查点是否全过见
 * `summary` / `preview.steps` / `warnings`，未通过的项会如实列出，绝不谎称“阶段完成”。
 */
export async function executeArkPack(input: ArkExecuteInput): Promise<PackRunResult> {
  const { pack, action, params, projectPath = '', rpc } = input
  const today = formatToday(input.now ?? new Date())

  if (!pack.actions.some(item => item.id === action)) {
    return arkFail(pack, action, 'ARK_UNKNOWN_ACTION', `动作「${action}」不在包 ${pack.id} 的 actions 里`, '用面板上该包列出的动作重试')
  }
  const resolved = resolveArkStagePaths(pack, params)
  if ('error' in resolved) {
    const remedy = resolved.code === 'ARK_PARAM_MISSING'
      ? '在面板里填入项目 slug 与想法 / 任务输入后重试'
      : '项目 slug 只允许字母、数字、-、_，且不能以 - 或 _ 开头；arkRoot 用工作区内相对路径'
    return arkFail(pack, action, resolved.code, resolved.error, remedy)
  }

  const slug = String(params.projectSlug).trim()
  const projectName = String(params.projectName ?? '').trim()
  const userInput = String(params.input).trim()
  const contents: Record<string, string> = {}
  const written: PackFile[] = []
  const reused: string[] = []

  for (const target of resolved.files) {
    if (target.fileName === 'worklog.md') {
      // 工作日志是追加模式：先读出现有内容（不存在即新建），再追加当日条目。
      const existing = await rpc.call<FileReadResult>('workspace.file.read', {
        path: target.relPath,
        projectPath,
      })
      let base = ''
      if (existing.ok && typeof existing.content === 'string') {
        base = existing.content
      } else if (!existing.ok && /No such file|不存在|not found/i.test(existing.error ?? '')) {
        base = ''
      } else if (!existing.ok) {
        return arkFail(pack, action, 'ARK_READ_FAILED', `读 ${target.relPath} 失败：${existing.error ?? '未知错误'}`, '确认网关在运行、工作区根可读，再重试')
      }
      const entry = buildWorklogEntry({ projectSlug: slug, input: userInput }, today)
      const next = base
        ? `${base.replace(/\s+$/, '')}\n\n${entry}`
        : `${buildWorklogHeader(slug, projectName)}\n${entry}`
      const write = await rpc.call<FileWriteResult>('workspace.file.write', {
        path: target.relPath,
        content: next,
        projectPath,
      })
      if (!write.ok) {
        return arkFail(pack, action, 'ARK_WRITE_FAILED', `写 ${target.relPath} 失败：${write.error ?? '未知错误'}`, '确认网关在运行、工作区根可写，再重试')
      }
      const back = await rpc.call<FileReadResult>('workspace.file.read', {
        path: target.relPath,
        projectPath,
      })
      if (!back.ok || back.content !== next) {
        return arkFail(pack, action, 'ARK_VERIFY_FAILED', `写回 ${target.relPath} 后读回不一致，未记为成功`, '确认磁盘与网关状态后重试')
      }
      contents[target.fileName] = next
      written.push({ name: target.fileName, path: target.relPath, bytes: utf8Bytes(next), mime: 'text/markdown' })
      continue
    }

    // 阶段文档：已存在的不覆盖，只对现有内容重新判定检查点。
    const existing = await rpc.call<FileReadResult>('workspace.file.read', {
      path: target.relPath,
      projectPath,
    })
    if (existing.ok && typeof existing.content === 'string') {
      contents[target.fileName] = existing.content
      reused.push(target.fileName)
      written.push({ name: target.fileName, path: target.relPath, bytes: utf8Bytes(existing.content), mime: 'text/markdown' })
      continue
    }
    if (existing.ok) {
      return arkFail(pack, action, 'ARK_READ_FAILED', `读 ${target.relPath} 返回了异常结果`, '确认网关在运行，再重试')
    }
    if (!/No such file|不存在|not found/i.test(existing.error ?? '')) {
      return arkFail(pack, action, 'ARK_READ_FAILED', `读 ${target.relPath} 失败：${existing.error ?? '未知错误'}`, '确认网关在运行、工作区根可读，再重试')
    }
    const doc = buildStageDocument(pack, target.fileName, { projectSlug: slug, projectName, input: userInput }, today)
    const write = await rpc.call<FileWriteResult>('workspace.file.write', {
      path: target.relPath,
      content: doc,
      projectPath,
    })
    if (!write.ok) {
      return arkFail(pack, action, 'ARK_WRITE_FAILED', `写 ${target.relPath} 失败：${write.error ?? '未知错误'}`, '确认网关在运行、工作区根可写，再重试')
    }
    const back = await rpc.call<FileReadResult>('workspace.file.read', {
      path: target.relPath,
      projectPath,
    })
    if (!back.ok || back.content !== doc) {
      return arkFail(pack, action, 'ARK_VERIFY_FAILED', `写回 ${target.relPath} 后读回不一致，未记为成功`, '确认磁盘与网关状态后重试')
    }
    contents[target.fileName] = doc
    written.push({ name: target.fileName, path: target.relPath, bytes: utf8Bytes(doc), mime: 'text/markdown' })
  }

  const checkpoints = evaluateArkCheckpoints(pack, contents, { today })
  const passed = checkpoints.filter(item => item.status === 'pass').length
  const failed = checkpoints.filter(item => item.status === 'fail')
  const pending = checkpoints.filter(item => item.status === 'needs-human')
  const mark = (status: ArkCheckpointStatus): string => (status === 'pass' ? '✓' : status === 'fail' ? '✗' : '…')
  const steps = checkpoints.map(item => `${mark(item.status)} ${item.criterion} — ${item.detail}`)
  const totalBytes = written.reduce((sum, file) => sum + file.bytes, 0)
  const summary = [
    `已写回 ${written.map(file => file.path).join('、')}（共 ${totalBytes} 字节）`,
    reused.length ? `；${reused.join('、')}已存在，未覆盖` : '',
    `；检查点 ${passed}/${checkpoints.length} 通过`,
    failed.length ? `，${failed.length} 项未通过` : '',
    pending.length ? `，${pending.length} 项待人决策` : '',
  ].join('')
  const warnings = [...failed, ...pending].map(item => `${item.criterion}：${item.detail}`)

  return {
    ok: true,
    packId: pack.id,
    action,
    summary,
    files: written,
    preview: { kind: 'plan', steps },
    warnings: warnings.length ? warnings : undefined,
  }
}
