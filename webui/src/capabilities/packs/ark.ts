import type { CapabilityPack } from './schema'

/**
 * 协作方舟五个 Skill 的 pack 定义（阶段 1：Skill 定义落地）。
 *
 * 依据：`docs/design/collaboration-ark-2026-11-30.md` §2–§6（每个 Skill 的
 * 输入 / AI 任务 / 人决策点 / 输出 / 检查点）与
 * `docs/design/ark-skills/README.md`（人类可读索引，两边内容一致）。
 *
 * 状态：全部 `declared` —— 只是定义，未接通执行。`useCapabilityPacks().run()`
 * 对它们返回 `PACK_NOT_WIRED` + 待接线清单（见各包 `blockers`），不假装执行。
 * `packs.execute` 的 ark 执行器与检查点自动判定在阶段 4 联调。
 *
 * 字段映射（pack schema 里的位置）：
 *   输入 → `params`；输出（阶段产物文件）→ `outputs`；
 *   检查点 → `acceptance`；AI 任务 → `aiTasks`；人决策点 → `humanDecisions`。
 */

export const ARK_PACKS: CapabilityPack[] = [
  // ── 1. 方向制定 ───────────────────────────────────────────────────
  {
    id: 'ark-direction',
    nameKey: 'packs.arkDirection.name',
    descKey: 'packs.arkDirection.desc',
    status: 'declared',
    domain: 'ark',
    intents: [
      {
        action: 'decide',
        phrases: ['方向制定', '做还是不做', '这个想法做不做', '立项', '值不值得做'],
        keywords: ['方向', '立项', '想法', '做不做'],
      },
    ],
    actions: [{ id: 'decide', labelKey: 'packs.arkDirection.action.decide', producesFiles: true }],
    tools: ['packs.execute', 'ark.files(未接线)'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'ark.decide'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'projectSlug', type: 'string', default: '', labelKey: 'packs.ark.field.projectSlug', required: true },
      { key: 'projectName', type: 'string', default: '', labelKey: 'packs.ark.field.projectName' },
      { key: 'input', type: 'text', default: '', labelKey: 'packs.ark.field.input', required: true },
      { key: 'arkRoot', type: 'path', default: 'ark', labelKey: 'packs.ark.field.arkRoot' },
    ],
    defaults: { projectSlug: '', projectName: '', input: '', arkRoot: 'ark' },
    aiTasks: [
      '澄清提问：用不超过 5 个问题把想法问清楚（解决谁的什么问题、做成什么样算成功、不做什么）',
      '价值初筛：给出“做 / 暂缓 / 不做”的建议与理由（只列事实与推论，不编造市场数据；没有数据就写“无数据支撑”）',
      '范围初稿：写一页《方向决定书》草稿（目标用户、核心价值、成功标准、明确不做、粗估工作量区间并注明是不确定估计）',
      '冲突检查：对照现有半成品清单，提示是否与已有项目重复或可合并',
    ],
    humanDecisions: [
      '做还是不做、暂缓到何时',
      '核心价值取舍：多个价值点只能留 1 个“第一价值”，其余降级或砍掉',
      '明确不做清单是否接受',
      '工作量上限：最多投入多少时间，到期未完成如何处理（砍范围 / 暂停 / 放弃）',
    ],
    outputs: ['projects/<项目>/01-direction.md《方向决定书》'],
    acceptance: [
      '目标用户写清了（不是“所有人”）',
      '成功标准可衡量（有数字或可判定条件，不是“做得好”）',
      '明确不做清单非空',
      '人已签字（在文档里写“已确认 + 日期 + 姓名/代号”）',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.arkDirection.degraded' },
    blockers: [
      { missing: 'packs.execute 的 ark-direction 执行器（阶段 4 联调）', reasonKey: 'packs.arkDirection.blocker.executor' },
      { missing: '本地 ark/ 文件读写链路（面板只读自选文件，写回待接线）', reasonKey: 'packs.arkDirection.blocker.files' },
    ],
  },

  // ── 2. 需求分析 ───────────────────────────────────────────────────
  {
    id: 'ark-requirements',
    nameKey: 'packs.arkRequirements.name',
    descKey: 'packs.arkRequirements.desc',
    status: 'declared',
    domain: 'ark',
    intents: [
      {
        action: 'specify',
        phrases: ['需求分析', '需求清单', '拆需求', 'MVP 范围', '需求拆解'],
        keywords: ['需求', 'MVP', '范围', '验收标准'],
      },
    ],
    actions: [{ id: 'specify', labelKey: 'packs.arkRequirements.action.specify', producesFiles: true }],
    tools: ['packs.execute', 'ark.files(未接线)'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'ark.specify'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'projectSlug', type: 'string', default: '', labelKey: 'packs.ark.field.projectSlug', required: true },
      { key: 'projectName', type: 'string', default: '', labelKey: 'packs.ark.field.projectName' },
      { key: 'input', type: 'text', default: '', labelKey: 'packs.ark.field.input', required: true },
      { key: 'arkRoot', type: 'path', default: 'ark', labelKey: 'packs.ark.field.arkRoot' },
    ],
    defaults: { projectSlug: '', projectName: '', input: '', arkRoot: 'ark' },
    aiTasks: [
      '需求拆解：把方向拆成需求清单，每条需求含编号、描述、优先级（P0 必须 / P1 重要 / P2 可选）、验收标准',
      '边界划定：明确每一期（MVP / v1 / 后续）的范围，P2 默认不进 MVP',
      '依赖与风险：列出外部依赖与风险点，标出哪些依赖当前未验证',
      '任务初拆：把 P0/P1 需求拆成开发任务候选（每个任务 ≤ 1 天工作量为宜），并给出建议顺序与并行关系',
    ],
    humanDecisions: [
      '每条 P0 需求是否确实必须；P1/P2 的取舍',
      'MVP 范围拍板：哪些进第一版，哪些明确延后',
      '外部依赖是否接受（例如“需要 Windows 本机验证”是否接受为已知风险）',
      '验收标准是否认可是“做完”的定义',
    ],
    outputs: [
      'projects/<项目>/02-requirements.md《需求清单》',
      'projects/<项目>/03-tasks.md《任务拆解》初版',
    ],
    acceptance: [
      '每条 P0/P1 需求都有可判定的验收标准',
      'MVP 范围已书面确认，无“顺便做一下”的模糊项',
      '外部依赖与风险已列出，未验证的已标注',
      '任务无“巨型任务”（单任务超过 1 天需说明理由）',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.arkRequirements.degraded' },
    blockers: [
      { missing: 'packs.execute 的 ark-requirements 执行器（阶段 4 联调）', reasonKey: 'packs.arkRequirements.blocker.executor' },
      { missing: '本地 ark/ 文件读写链路（面板只读自选文件，写回待接线）', reasonKey: 'packs.arkRequirements.blocker.files' },
    ],
  },

  // ── 3. 开发 ──────────────────────────────────────────────────────
  {
    id: 'ark-develop',
    nameKey: 'packs.arkDevelop.name',
    descKey: 'packs.arkDevelop.desc',
    status: 'declared',
    domain: 'ark',
    intents: [
      {
        action: 'build',
        phrases: ['开发任务', '排期', '今天做哪', '任务拆解', '继续做这个项目'],
        keywords: ['排期', '任务', '开发', '进度'],
      },
    ],
    actions: [{ id: 'build', labelKey: 'packs.arkDevelop.action.build', producesFiles: true }],
    tools: ['packs.execute', 'ark.files(未接线)'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'ark.build'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'projectSlug', type: 'string', default: '', labelKey: 'packs.ark.field.projectSlug', required: true },
      { key: 'projectName', type: 'string', default: '', labelKey: 'packs.ark.field.projectName' },
      { key: 'input', type: 'text', default: '', labelKey: 'packs.ark.field.input', required: true },
      { key: 'arkRoot', type: 'path', default: 'ark', labelKey: 'packs.ark.field.arkRoot' },
    ],
    defaults: { projectSlug: '', projectName: '', input: '', arkRoot: 'ark' },
    aiTasks: [
      '排期：按任务依赖排一个可执行的顺序，每日开工时给出“今天做哪 1–3 个任务”',
      '实现辅助：按任务写代码、改代码、写文档（传统 Coding 能力，方舟不替代它，只给它加管理外壳）',
      '日志同步：每完成一个任务，立即更新工作日志（做了什么、改了哪些文件、验证结果、遗留问题），不攒到最后',
      '进度跟进：任务状态流转（待办 → 进行中 → 待验证 → 已完成），发现阻塞立即记录并提示人',
      '到期提醒：按排期提醒“某任务已超期 / 某里程碑临近”，并给出赶工建议（砍范围、拆任务、延期三选一的分析）',
    ],
    humanDecisions: [
      '阻塞时怎么办：等依赖、换方案、砍需求（AI 只给选项，人选）',
      '排期冲突时优先保哪个任务',
      '代码/实现中的关键取舍（架构选型、对外接口、数据格式）',
    ],
    outputs: [
      '实现产物（代码/文档/素材，按项目本身要求）',
      '持续更新的 projects/<项目>/worklog.md（工作日志）与任务状态',
    ],
    acceptance: [
      '日志已更新（无“做了但没记”的任务）',
      '任务有验证结果（自测通过 / 失败原因 / 待 Windows 验证）',
      '阻塞与遗留已记录，未隐藏',
      '状态已流转，面板与日志一致',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.arkDevelop.degraded' },
    blockers: [
      { missing: 'packs.execute 的 ark-develop 执行器（阶段 4 联调）', reasonKey: 'packs.arkDevelop.blocker.executor' },
      { missing: '本地 ark/ 文件读写链路（面板只读自选文件，写回待接线）', reasonKey: 'packs.arkDevelop.blocker.files' },
    ],
  },

  // ── 4. 测试 ──────────────────────────────────────────────────────
  {
    id: 'ark-test',
    nameKey: 'packs.arkTest.name',
    descKey: 'packs.arkTest.desc',
    status: 'declared',
    domain: 'ark',
    intents: [
      {
        action: 'verify',
        phrases: ['测试清单', '质量门', '跑测试', '验收测试', '测一下这个功能'],
        keywords: ['测试', '质量门', '回归', '测试项'],
      },
    ],
    actions: [{ id: 'verify', labelKey: 'packs.arkTest.action.verify', producesFiles: true }],
    tools: ['packs.execute', 'ark.files(未接线)'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'ark.verify'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'projectSlug', type: 'string', default: '', labelKey: 'packs.ark.field.projectSlug', required: true },
      { key: 'projectName', type: 'string', default: '', labelKey: 'packs.ark.field.projectName' },
      { key: 'input', type: 'text', default: '', labelKey: 'packs.ark.field.input', required: true },
      { key: 'arkRoot', type: 'path', default: 'ark', labelKey: 'packs.ark.field.arkRoot' },
    ],
    defaults: { projectSlug: '', projectName: '', input: '', arkRoot: 'ark' },
    aiTasks: [
      '生成检查清单：按每条 P0/P1 需求生成测试项（功能、边界、异常、回归），形成《测试清单》',
      '执行与记录：在本地可执行范围内跑测试/检查，逐项记录通过/失败/未验证',
      '质量门判定：按预设质量门给出“通过 / 有条件通过 / 不通过”的判定建议，列出不通过项与修复建议',
      '回归提示：修复后提示需要重跑哪些项，避免修一处坏一处',
    ],
    humanDecisions: [
      '质量门是否放行（尤其“有条件通过”时，接受哪些已知问题带病进入验收）',
      '失败项的处置：修复、降级为已知问题、砍需求',
      '是否需要在真实环境（Windows 本机、真机）补测',
    ],
    outputs: [
      'projects/<项目>/04-test-report.md《测试报告》（测试项、结果、质量门判定、已知问题清单）',
    ],
    acceptance: [
      '全部 P0 测试项通过（或人书面豁免并记录理由）',
      '无未记录的失败（失败必须有记录与处置）',
      '“待 Windows/真机验证”项已单独列出，不混入“已通过”',
      '已知问题清单已确认（人已知晓并接受进入验收）',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.arkTest.degraded' },
    blockers: [
      { missing: 'packs.execute 的 ark-test 执行器（阶段 4 联调）', reasonKey: 'packs.arkTest.blocker.executor' },
      { missing: '本地 ark/ 文件读写链路（面板只读自选文件，写回待接线）', reasonKey: 'packs.arkTest.blocker.files' },
    ],
  },

  // ── 5. 验收 ──────────────────────────────────────────────────────
  {
    id: 'ark-accept',
    nameKey: 'packs.arkAccept.name',
    descKey: 'packs.arkAccept.desc',
    status: 'declared',
    domain: 'ark',
    intents: [
      {
        action: 'accept',
        phrases: ['验收', '收尾', '发布还是返工', '验收签字', '这个项目能不能发'],
        keywords: ['验收', '收尾', '发布', '归档', '复盘'],
      },
    ],
    actions: [{ id: 'accept', labelKey: 'packs.arkAccept.action.accept', producesFiles: true }],
    tools: ['packs.execute', 'ark.files(未接线)'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'ark.accept'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'projectSlug', type: 'string', default: '', labelKey: 'packs.ark.field.projectSlug', required: true },
      { key: 'projectName', type: 'string', default: '', labelKey: 'packs.ark.field.projectName' },
      { key: 'input', type: 'text', default: '', labelKey: 'packs.ark.field.input', required: true },
      { key: 'arkRoot', type: 'path', default: 'ark', labelKey: 'packs.ark.field.arkRoot' },
    ],
    defaults: { projectSlug: '', projectName: '', input: '', arkRoot: 'ark' },
    aiTasks: [
      '逐项核对：对照需求清单逐条核对交付物，给出“已交付 / 部分交付 / 未交付”对照表',
      '收尾清单：生成收尾事项（文档补齐、版本号、发布说明、归档位置、后续待办）',
      '复盘草稿：基于日志写复盘草稿（原计划 vs 实际、超期原因、哪里可以改进、下次注意什么）',
      '归档：把项目状态置为“已完成 / 已发布 / 已归档”，半成品清单中移除，日志封存',
    ],
    humanDecisions: [
      '验收结论：通过 / 有条件通过 / 不通过（返工）——验收签字只能人做',
      '有条件通过时，接受哪些未交付项、后续何时补',
      '不通过时：返工范围与期限，或直接放弃并归档（放弃也是正式结论，不是烂尾）',
      '发布决策：发不发、发给谁、发哪个渠道',
    ],
    outputs: [
      'projects/<项目>/05-acceptance.md《验收结论》（对照表 + 结论 + 人签字 + 后续待办）',
    ],
    acceptance: [
      '需求对照表逐条有结论，无跳项',
      '验收结论有人签字（姓名/代号 + 日期）',
      '未交付项有明确去向（后续补 / 砍掉 / 放弃），无悬空项',
      '项目已归档或已返工立项，不停在“做了一半没人管”',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.arkAccept.degraded' },
    blockers: [
      { missing: 'packs.execute 的 ark-accept 执行器（阶段 4 联调）', reasonKey: 'packs.arkAccept.blocker.executor' },
      { missing: '本地 ark/ 文件读写链路（面板只读自选文件，写回待接线）', reasonKey: 'packs.arkAccept.blocker.files' },
    ],
  },
]

export function findArkPack(id: string): CapabilityPack | undefined {
  return ARK_PACKS.find(pack => pack.id === id)
}
