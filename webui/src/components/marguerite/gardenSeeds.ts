/**
 * gardenSeeds.ts — 技能花圃阶段 1 的 24 个精品种子内容。
 *
 * 来源只能是桥上已有的真实内容（任务要求）；每个种子必须可追溯到来源，
 * 见每条的 source（仓库内文档/代码路径 + 章节）。不要现编假 Skill，
 * 不要编造不存在的能力、数据或作者。
 *
 * 种子构成（24 条）：
 *   方舟通用化变体 ×5 —— docs/design/collaboration-ark-2026-11-30.md §2–§6
 *   视频模板 ×5         —— docs/design/video-pipeline-design-2026-11-30.md §2–§5
 *                        + webui/src/components/marguerite/VideoCanvas.vue
 *                          （节点种类 script / character / scene / shot / audio / edit）
 *   编程模板 ×3         —— CodingWorkspace.vue（工具链探测、iOS 卡片）
 *                        + webui/src/capabilities/packs/registry.ts
 *   办公模板 ×3         —— webui/src/capabilities/packs/office.ts
 *                          （OFFICE_FORMATS: pptx / docx / xlsx）
 *   MCP 服务 ×8         —— docs/design/mcp-catalog-2026-11-29.md（仅 ✅ 已核实官方入口项）
 *
 * 诚实说明（写进数据，不靠注释口头保证）：
 *   - 全部种子 l1Passed: true，但这是“断言”：gardenCore.test.ts 会把
 *     每条种子的 manifest 实际跑一遍 L1 扫描器，通过才算数。
 *   - 全部种子 verified: false：人工 Verified 由 Noah + 核心用户兼任，
 *     冷启动期尚未排期；种子不搞“官方免检”，与投稿走同一套审核。
 *   - 全部方舟变体的 acceptanceSummary: null：尚无真实项目验收记录，
 *     绝不伪造“已用它验收通过 X 个项目”的背书。
 *   - 不写安装量、不写评分：安装量只计“安装后真实使用过一次”的用户
 *     （闭环设计 §4.2），评分只允许安装使用后打分；原型期两者均为零，
 *     界面如实显示“暂无”，不编数字。
 */
import type { GardenSeed } from './gardenTypes'

const ARK_DOC = 'docs/design/collaboration-ark-2026-11-30.md'
const VIDEO_DOC = 'docs/design/video-pipeline-design-2026-11-30.md'
const MCP_DOC = 'docs/design/mcp-catalog-2026-11-29.md'
const PUBLISHED_AT = '2026-11-30'

/** 模板类种子共用的权限：只读本地文件，不写、不上传、不联网。 */
const TEMPLATE_READ_ONLY = [
  {
    scope: '读取本地项目文件（只读）',
    reason: '模板只读项目现有的资料与文档作填充依据，不修改、不上传任何文件。',
    kind: 'read' as const,
  },
]

export const GARDEN_SEEDS: GardenSeed[] = [
  // ── 方舟通用化变体 ×5（模板；方舟 Skill 本身不直接进集市） ──
  {
    id: 'ark-direction-template',
    name: '方向决定书模板',
    kind: 'template',
    mode: 'all',
    description: '把一个模糊想法变成“做还是不做、做成什么样”的书面决定：输入、AI 任务、人决策点、输出与检查点按方舟方向 Skill 的结构排好。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: ARK_DOC, section: '§2（Skill 1 ark-direction）' },
    arkVariant: { arkSkillId: 'ark-direction', designSection: '§2', acceptanceSummary: null },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'ark-requirements-template',
    name: '需求清单模板',
    kind: 'template',
    mode: 'all',
    description: '把方向决定拆成可验收的需求清单与范围边界：每条需求写清验收标准，范围外事项单独列出。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: ARK_DOC, section: '§3（Skill 2 ark-requirements）' },
    arkVariant: { arkSkillId: 'ark-requirements', designSection: '§3', acceptanceSummary: null },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'ark-develop-template',
    name: '任务拆解模板',
    kind: 'template',
    mode: 'all',
    description: '按方舟开发 Skill 拆任务：任务卡、负责人、日志与进度更新格式一次排好，边做边记、边更新进度。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: ARK_DOC, section: '§4（Skill 3 ark-develop）' },
    arkVariant: { arkSkillId: 'ark-develop', designSection: '§4', acceptanceSummary: null },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'ark-test-template',
    name: '测试检查清单',
    kind: 'template',
    mode: 'all',
    description: '按方舟测试 Skill 的检查清单验证功能与质量门：不合格不进入验收，每项结果写清通过或失败。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: ARK_DOC, section: '§5（Skill 4 ark-test）' },
    arkVariant: { arkSkillId: 'ark-test', designSection: '§5', acceptanceSummary: null },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'ark-accept-template',
    name: '验收结论模板',
    kind: 'template',
    mode: 'all',
    description: '对照需求逐项验收，决定发布、返工或归档：验收结论、签字与收尾成档按方舟验收 Skill 的结构排好。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: ARK_DOC, section: '§6（Skill 5 ark-accept）' },
    arkVariant: { arkSkillId: 'ark-accept', designSection: '§6', acceptanceSummary: null },
    l1Passed: true,
    verified: false,
  },

  // ── 视频模板 ×5（调性 → 分镜 → 生成，三段式向导的落点） ──
  {
    id: 'video-tone-brief',
    name: '调性方向单',
    kind: 'template',
    mode: 'video',
    description: '定调性只出文字、不出画面：先读产品资料，输出 3 个调性方向（只写文字说明），选定一个方向后才进入分镜。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: VIDEO_DOC, section: '§2 第一段（定调性）' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'video-shot-list',
    name: '分镜表',
    kind: 'template',
    mode: 'video',
    description: '按选定调性排出分镜表，每镜头写清时长、画面、对应卖点、声音；品牌宣传、场景营销、产品展示三类任务的分镜重点各不相同。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: VIDEO_DOC, section: '§2 第二段（定分镜）' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'video-project-brief',
    name: '接单四项',
    kind: 'template',
    mode: 'video',
    description: '新建项目必填四项，缺一项不让进生成：拍什么、给谁看、用在哪里、哪些内容必须保留；四项进项目 AGENTS.md。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: VIDEO_DOC, section: '§3（接单模板）' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'video-character-reference',
    name: '角色一致性参考',
    kind: 'template',
    mode: 'video',
    description: '角色一致性做法：多角度参考图 + 逐字标识词 + IP-Adapter 强度默认 0.7；静帧先行——角色表、场景表、首帧静帧确认后再动画。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: VIDEO_DOC, section: '§4（版本组与资产沉淀）' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'video-audio-cue',
    name: '音效分镜单',
    kind: 'template',
    mode: 'video',
    description: '音效与画面分镜表同行写清，不事后补：混音预设四轨（−14 LUFS / −1 dBTP 真峰值）+ 两行音效法 + 口型同步四路拆分。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: VIDEO_DOC, section: '§5（诚实边界·音效）' },
    l1Passed: true,
    verified: false,
  },

  // ── 编程模板 ×3 ──
  {
    id: 'coding-toolchain-checklist',
    name: '多端工具链自查清单',
    kind: 'template',
    mode: 'coding',
    description: '对照 CodingWorkspace 的工具链探测结果逐项自查：已检出、缺失、部分、未检查、不可用五种状态各是什么意思、下一步做什么。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '读取本地工具链探测结果（只读）',
        reason: '清单只读 Tauri toolchain_probe 已返回的结果作对照，不重新执行探测、不改本机工具链。',
        kind: 'read',
      },
    ],
    source: { doc: 'webui/src/components/marguerite/CodingWorkspace.vue', section: '工具链探测（toolchain_probe）' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'coding-ios-checklist',
    name: 'iOS 模拟器检查清单',
    kind: 'template',
    mode: 'coding',
    description: 'iOS 卡片检查清单：模拟器是否可用、卡片显隐由用户定（Noah 拍板“用户定”），不可用时如实显示原因、不伪装已就绪。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: 'webui/src/components/marguerite/CodingWorkspace.vue', section: 'iOS 卡片（用户定显隐）' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'coding-scaffold-checklist',
    name: '前后端脚手架检查清单',
    kind: 'template',
    mode: 'coding',
    description: '对照能力包注册表的前后端脚手架动作逐项检查：backend-dev scaffold 与 frontend-dev page 各自的输入、产出与验收标准。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: TEMPLATE_READ_ONLY,
    source: { doc: 'webui/src/capabilities/packs/registry.ts', section: 'backend-dev / frontend-dev' },
    l1Passed: true,
    verified: false,
  },

  // ── 办公模板 ×3（office-docs 包的三种真实格式） ──
  {
    id: 'office-pptx-template',
    name: '演示 PPT 模板',
    kind: 'template',
    mode: 'office',
    description: '演示文稿模板：按 office-docs 包的 pptx 动作走，参数取当前文档，生成的文件为真实内容；演讲者备注不进 .pptx。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '读取当前文档（只读）',
        reason: '生成参数取当前文档，不读其他文档。',
        kind: 'read',
      },
      {
        scope: '写出 .pptx 文件',
        reason: '把生成的演示文稿落盘到用户选定的位置；只写这一个文件。',
        kind: 'write',
      },
    ],
    source: { doc: 'webui/src/capabilities/packs/office.ts', section: 'OFFICE_FORMATS: pptx' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'office-docx-template',
    name: '企业文档模板',
    kind: 'template',
    mode: 'office',
    description: '企业文档模板：按 office-docs 包的 docx 动作走，参数取当前文档，生成的文件为真实内容而非样张。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '读取当前文档（只读）',
        reason: '生成参数取当前文档，不读其他文档。',
        kind: 'read',
      },
      {
        scope: '写出 .docx 文件',
        reason: '把生成的文档落盘到用户选定的位置；只写这一个文件。',
        kind: 'write',
      },
    ],
    source: { doc: 'webui/src/capabilities/packs/office.ts', section: 'OFFICE_FORMATS: docx' },
    l1Passed: true,
    verified: false,
  },
  {
    id: 'office-xlsx-template',
    name: '数据表模板',
    kind: 'template',
    mode: 'office',
    description: '数据表模板：按 office-docs 包的 xlsx 动作走，参数取当前文档，生成的文件为真实内容而非样张。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '读取当前文档（只读）',
        reason: '生成参数取当前文档，不读其他文档。',
        kind: 'read',
      },
      {
        scope: '写出 .xlsx 文件',
        reason: '把生成的工作表落盘到用户选定的位置；只写这一个文件。',
        kind: 'write',
      },
    ],
    source: { doc: 'webui/src/capabilities/packs/office.ts', section: 'OFFICE_FORMATS: xlsx' },
    l1Passed: true,
    verified: false,
  },

  // ── MCP 服务 ×8（仅 ✅ 已核实官方入口项；权限范围抄目录文档原文） ──
  {
    id: 'mcp-x',
    name: 'X（原 Twitter）',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方 MCP：读帖、搜索、用户、趋势；发布文章；只读模式可关闭发帖工具。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '读帖、搜索、用户、趋势（只读）',
        reason: '浏览与搜索是目录文档核实的官方能力范围。',
        kind: 'read',
      },
      {
        scope: '发布文章（写操作）',
        reason: '发帖须经用户逐次确认；只读模式可关闭发帖工具。',
        kind: 'write',
      },
    ],
    source: { doc: MCP_DOC, section: '§1 社交 S1（✅ 已核实官方入口）' },
    docsUrl: 'https://api.x.com/mcp',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-douyin',
    name: '抖音开放平台',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方 MCP：内容与数据类只读能力（以平台文档为准）。注意：代替用户发布内容到抖音的 video.create 只对党政机关开放，本条目不含发布能力。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '内容与数据类只读能力',
        reason: '以抖音开放平台文档为准的只读范围；不含发布。',
        kind: 'read',
      },
    ],
    source: { doc: MCP_DOC, section: '§1 社交 S7（✅ 已核实官方入口）' },
    docsUrl: 'https://developer.open-douyin.com/docs/resource/zh-CN/dop/ability/mcp-service/mcp-service-desc',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-feishu',
    name: '飞书 / Lark',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方 CLI（MIT，2500+ API）：消息、日历、文档、多维表格、邮箱、任务、会议。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '消息收发、日程、待办、文档、多维表格、审批',
        reason: '目录文档核实的官方 CLI 能力范围；每项写操作须经用户确认。',
        kind: 'write',
      },
    ],
    source: { doc: MCP_DOC, section: '§2 效率办公 P1（✅ 已核实官方入口）' },
    docsUrl: 'https://open.feishu.cn',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-notion',
    name: 'Notion',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方托管 MCP：工作区搜索、页面与数据库读写；部分搜索需 Business / Enterprise 套餐。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '工作区搜索、页面与数据库读写',
        reason: '目录文档核实的官方托管 MCP 能力范围；写操作须经用户确认。',
        kind: 'write',
      },
    ],
    source: { doc: MCP_DOC, section: '§2 效率办公 P8（✅ 已核实官方入口）' },
    docsUrl: 'https://mcp.notion.com/mcp',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-slack',
    name: 'Slack',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方托管 MCP：消息搜索与收发、频道、文件、成员、画布；工作区管理员审批每个客户端。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '消息搜索与收发、频道、文件、成员、画布',
        reason: '目录文档核实的官方托管 MCP 能力范围；须经工作区管理员审批。',
        kind: 'write',
      },
    ],
    source: { doc: MCP_DOC, section: '§2 效率办公 P9（✅ 已核实官方入口）' },
    docsUrl: 'https://mcp.slack.com/mcp',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-github',
    name: 'GitHub',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方 MCP：仓库、代码、Issue、PR 读写；默认建议只读（另有 /readonly 只读端点）。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '仓库、代码、Issue、PR 读写',
        reason: '目录文档核实的官方 MCP 能力范围；默认建议只读，写操作须经用户确认。',
        kind: 'write',
      },
    ],
    source: { doc: MCP_DOC, section: '§2 效率办公 P10（✅ 已核实官方入口）' },
    docsUrl: 'https://api.githubcopilot.com/mcp/',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-gmail',
    name: 'Gmail / Google Workspace',
    kind: 'mcp-service',
    mode: 'all',
    description: 'Google 官方 MCP（Developer Preview）：搜索、读信、管理标签、建草稿；无发送工具——发送必须由用户在 Gmail 里按发送。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '搜索、读信、管理标签、建草稿',
        reason: '目录文档核实的官方能力范围；明确不含发送工具。',
        kind: 'read',
      },
    ],
    source: { doc: MCP_DOC, section: '§3 邮箱 E1（✅ 已核实官方入口）' },
    docsUrl: 'https://gmailmcp.googleapis.com/mcp/v1',
    l1Passed: true,
    verified: false,
  },
  {
    id: 'mcp-didi',
    name: '滴滴出行',
    kind: 'mcp-service',
    mode: 'all',
    description: '官方 MCP：估价、直接下单、查单、取消；或只生成回 App 下单的链接（默认推荐后者）。',
    version: '1.0.0',
    publishedAt: PUBLISHED_AT,
    permissions: [
      {
        scope: '估价、行程查询（只读）',
        reason: '目录文档核实的官方能力范围。',
        kind: 'read',
      },
      {
        scope: '直接下单（写操作）',
        reason: '下单须经用户逐次确认；默认推荐只生成回 App 下单的链接，不直接下单。',
        kind: 'write',
      },
    ],
    source: { doc: MCP_DOC, section: '§5 打车出行 R1（✅ 已核实官方入口）' },
    docsUrl: 'https://mcp.didichuxing.com/',
    l1Passed: true,
    verified: false,
  },
]

export function findGardenSeed(id: string): GardenSeed | undefined {
  return GARDEN_SEEDS.find((seed) => seed.id === id)
}
