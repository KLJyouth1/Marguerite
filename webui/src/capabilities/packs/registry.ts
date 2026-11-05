import type { CapabilityPack } from './schema'

/**
 * 能力包注册表（唯一真源）。
 *
 * 新增领域能力只改这里 + 执行器，不新增页面/路由/左栏入口。
 * 三个样板包（3D / 音频 / 办公文档）已真实接线；其余四个先声明并写清待接线清单。
 */
export const CAPABILITY_PACKS: CapabilityPack[] = [
  // ── 1. 3D 与高斯泼溅 ──────────────────────────────────────────────────
  {
    id: 'three-d-gaussian',
    nameKey: 'packs.threeD.name',
    descKey: 'packs.threeD.desc',
    status: 'wired',
    domain: 'three-d',
    intents: [
      {
        action: 'plan',
        phrases: ['高斯泼溅', 'gaussian splat', 'gaussian splatting', '3d 场景', '3d场景', '点云', '三维重建'],
        keywords: ['3d', 'splat', 'ply', 'mesh', 'model', '建模', '渲染', 'blender', '点云'],
      },
    ],
    actions: [
      { id: 'plan', labelKey: 'packs.threeD.action.plan', producesFiles: true },
      { id: 'export', labelKey: 'packs.threeD.action.export', producesFiles: true },
    ],
    tools: ['packs.execute', 'blender(可选)', 'external-splat-bridge'],
    permissions: { approval: 'none', scopes: ['workspace.write', 'packs.execute'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'source', type: 'path', default: '', labelKey: 'packs.field.source' },
      { key: 'targetFaces', type: 'number', default: 200000, labelKey: 'packs.threeD.field.targetFaces' },
      { key: 'format', type: 'select', default: 'ply', options: ['ply', 'glb', 'obj'], labelKey: 'packs.threeD.field.format' },
      { key: 'engine', type: 'select', default: 'auto', options: ['auto', 'blender', 'external'], labelKey: 'packs.threeD.field.engine' },
    ],
    defaults: { source: '', targetFaces: 200000, format: 'ply', engine: 'auto' },
    acceptance: [
      '产出 plan.json（含输入、目标面数、导出格式、外部桥命令）',
      '本机无 3D/泼溅引擎时不渲染、不伪造预览，只给计划与外部工具桥',
    ],
    degradation: { mode: 'plan-only', reasonKey: 'packs.threeD.degraded' },
  },

  // ── 2. 音频剪辑与生成 ─────────────────────────────────────────────────
  {
    id: 'audio-editing',
    nameKey: 'packs.audio.name',
    descKey: 'packs.audio.desc',
    status: 'wired',
    domain: 'audio',
    intents: [
      {
        action: 'trim',
        phrases: ['剪成', '剪到', '裁剪音频', '截取音频', 'trim the audio', 'cut the audio', '剪辑这段音频'],
        keywords: ['音频', 'audio', 'mp3', 'wav', 'm4a', '铃声', '片头', '播客'],
      },
      {
        action: 'concat',
        phrases: ['拼接音频', '合并音频', '把两段音频', 'concat audio', 'merge audio'],
        keywords: ['拼接', '合并', '串起来', 'concat', 'merge'],
      },
      {
        action: 'denoise',
        phrases: ['降噪', '去噪', 'denoise', 'noise reduction'],
        keywords: ['噪声', '杂音', '底噪'],
      },
      {
        action: 'generate',
        phrases: ['生成一段音频', '合成语音', '文字转语音', 'tts', '朗读这段文字'],
        keywords: ['配音', '语音', '朗读', '播报'],
      },
    ],
    actions: [
      { id: 'trim', labelKey: 'packs.audio.action.trim', producesFiles: true, defaults: { durationSec: 30 } },
      { id: 'concat', labelKey: 'packs.audio.action.concat', producesFiles: true },
      { id: 'denoise', labelKey: 'packs.audio.action.denoise', producesFiles: true },
      { id: 'generate', labelKey: 'packs.audio.action.generate', producesFiles: true },
    ],
    tools: ['ffmpeg', 'powershell(System.Speech)', 'packs.execute'],
    permissions: { approval: 'none', scopes: ['workspace.read', 'workspace.write', 'process.exec:ffmpeg'] },
    preview: { kind: 'audio', inChat: true },
    params: [
      { key: 'source', type: 'path', default: '', labelKey: 'packs.field.source' },
      { key: 'sources', type: 'text', default: '', labelKey: 'packs.audio.field.sources' },
      { key: 'startSec', type: 'number', default: 0, labelKey: 'packs.audio.field.start' },
      { key: 'durationSec', type: 'number', default: 30, labelKey: 'packs.audio.field.duration' },
      { key: 'format', type: 'select', default: 'mp3', options: ['mp3', 'wav', 'm4a'], labelKey: 'packs.field.format' },
      { key: 'text', type: 'text', default: '', labelKey: 'packs.audio.field.text' },
    ],
    defaults: { source: '', sources: '', startSec: 0, durationSec: 30, format: 'mp3', text: '' },
    acceptance: [
      '产出真实音频文件（>0 字节，可被 ffprobe 读出时长）',
      '时长与请求一致（允许 ±0.15s 的编码误差）',
      '文件登记进产物台账并可在对话内播放',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.audio.degraded' },
  },

  // ── 3. PPT 与 Excel ───────────────────────────────────────────────────
  {
    id: 'office-docs',
    nameKey: 'packs.office.name',
    descKey: 'packs.office.desc',
    status: 'wired',
    domain: 'office',
    intents: [
      {
        action: 'pptx',
        phrases: ['做个 ppt', '生成 ppt', '做幻灯片', '演示文稿', 'ppt 大纲', 'make a deck', 'create slides'],
        keywords: ['ppt', 'pptx', '幻灯片', '演示', 'deck', 'slides', '汇报材料'],
      },
      {
        action: 'xlsx',
        phrases: ['生成 excel', '做个表格', '导出表格', 'xlsx', 'make a spreadsheet'],
        keywords: ['excel', 'xlsx', '表格', '工作表', 'spreadsheet', 'csv'],
      },
    ],
    actions: [
      { id: 'pptx', labelKey: 'packs.office.action.pptx', producesFiles: true },
      { id: 'xlsx', labelKey: 'packs.office.action.xlsx', producesFiles: true },
    ],
    tools: ['python(pptx/openpyxl)', 'packs.execute'],
    permissions: { approval: 'none', scopes: ['workspace.write', 'packs.execute'] },
    preview: { kind: 'slides', inChat: true },
    params: [
      { key: 'content', type: 'text', default: '', labelKey: 'packs.office.field.content' },
      { key: 'title', type: 'string', default: '', labelKey: 'packs.office.field.title' },
    ],
    defaults: { content: '', title: '' },
    acceptance: [
      '产出真实 .pptx/.xlsx（ZIP 容器 + 必需 OOXML 部件齐全）',
      'PPT 页数与输入大纲一致；Excel 行列与输入数据一致',
      '对话内渲染内容预览 + 下载按钮，不跳新页面',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.office.degraded' },
  },

  // ── 4. 图像设计（仅声明）─────────────────────────────────────────────
  {
    id: 'image-design',
    nameKey: 'packs.image.name',
    descKey: 'packs.image.desc',
    status: 'declared',
    domain: 'image',
    intents: [
      {
        action: 'design',
        phrases: ['做张海报', '设计 logo', '配图', '封面图', 'banner'],
        keywords: ['海报', 'logo', '插画', '封面', '配图', 'poster', 'image design'],
      },
    ],
    actions: [{ id: 'design', labelKey: 'packs.image.action.design', producesFiles: false }],
    tools: ['image_generate', 'packs.execute'],
    permissions: { approval: 'none', scopes: ['provider.image'] },
    preview: { kind: 'none', inChat: true },
    params: [
      { key: 'prompt', type: 'text', default: '', labelKey: 'packs.field.prompt' },
      { key: 'size', type: 'select', default: '1024x1024', options: ['1024x1024', '1536x1024', '1024x1536'], labelKey: 'packs.field.size' },
    ],
    defaults: { prompt: '', size: '1024x1024' },
    acceptance: ['产出真实图片文件并登记产物'],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.image.degraded' },
    blockers: [
      { missing: '图像 provider 路由（模型档案声明 image 输出）', reasonKey: 'packs.image.blocker.provider' },
      { missing: 'packs.execute 的 image 动作分支', reasonKey: 'packs.image.blocker.executor' },
    ],
  },

  // ── 5. 数据库设计与开发（仅声明）──────────────────────────────────────
  {
    id: 'database-design',
    nameKey: 'packs.database.name',
    descKey: 'packs.database.desc',
    status: 'declared',
    domain: 'database',
    intents: [
      {
        action: 'schema',
        phrases: ['设计数据库', '建表语句', '数据库 schema', 'er 图'],
        keywords: ['数据库', '建表', 'sql', 'schema', 'erd', 'migration', '索引'],
      },
    ],
    actions: [{ id: 'schema', labelKey: 'packs.database.action.schema', producesFiles: false }],
    tools: ['file_write', 'shell_exec'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'db.connect(未接线)'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'engine', type: 'select', default: 'postgres', options: ['postgres', 'mysql', 'sqlite'], labelKey: 'packs.database.field.engine' },
      { key: 'content', type: 'text', default: '', labelKey: 'packs.database.field.content' },
    ],
    defaults: { engine: 'postgres', content: '' },
    acceptance: ['产出可执行的 DDL 文件 + ER 描述'],
    degradation: { mode: 'plan-only', reasonKey: 'packs.database.degraded' },
    blockers: [
      { missing: '真实数据库连接器（psql/mysql/sqlite 驱动）', reasonKey: 'packs.database.blocker.driver' },
      { missing: '迁移回滚与影子库校验', reasonKey: 'packs.database.blocker.rollback' },
    ],
  },

  // ── 6. 后端开发（仅声明）──────────────────────────────────────────────
  {
    id: 'backend-dev',
    nameKey: 'packs.backend.name',
    descKey: 'packs.backend.desc',
    status: 'declared',
    domain: 'backend',
    intents: [
      {
        action: 'scaffold',
        phrases: ['写个接口', '搭后端', 'rest api', 'graphql 服务'],
        keywords: ['后端', '接口', 'api', 'server', 'endpoint', 'crud', '鉴权'],
      },
    ],
    actions: [{ id: 'scaffold', labelKey: 'packs.backend.action.scaffold', producesFiles: false }],
    tools: ['file_write', 'shell_exec', 'git'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'process.exec'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'stack', type: 'select', default: 'rust-axum', options: ['rust-axum', 'node-fastify', 'python-fastapi'], labelKey: 'packs.backend.field.stack' },
      { key: 'content', type: 'text', default: '', labelKey: 'packs.backend.field.content' },
    ],
    defaults: { stack: 'rust-axum', content: '' },
    acceptance: ['脚手架可编译 + 至少一个端点有集成测试'],
    degradation: { mode: 'plan-only', reasonKey: 'packs.backend.degraded' },
    blockers: [
      { missing: '项目模板库与依赖预热（离线可编译）', reasonKey: 'packs.backend.blocker.template' },
      { missing: '端口占用/依赖下载失败的恢复策略', reasonKey: 'packs.backend.blocker.recovery' },
    ],
  },

  // ── 7. 前端开发（仅声明）──────────────────────────────────────────────
  {
    id: 'frontend-dev',
    nameKey: 'packs.frontend.name',
    descKey: 'packs.frontend.desc',
    status: 'declared',
    domain: 'frontend',
    intents: [
      {
        action: 'page',
        phrases: ['做个页面', '写个组件', '前端页面', 'landing page'],
        keywords: ['前端', '页面', '组件', 'vue', 'react', 'css', 'layout'],
      },
    ],
    actions: [{ id: 'page', labelKey: 'packs.frontend.action.page', producesFiles: false }],
    tools: ['file_write', 'shell_exec', 'frontend-preview'],
    permissions: { approval: 'ask', scopes: ['workspace.write', 'process.exec'] },
    preview: { kind: 'plan', inChat: true },
    params: [
      { key: 'framework', type: 'select', default: 'vue3', options: ['vue3', 'react', 'static-html'], labelKey: 'packs.frontend.field.framework' },
      { key: 'content', type: 'text', default: '', labelKey: 'packs.frontend.field.content' },
    ],
    defaults: { framework: 'vue3', content: '' },
    acceptance: ['产出可运行页面（typecheck 通过 + 预览不白屏）'],
    degradation: { mode: 'plan-only', reasonKey: 'packs.frontend.degraded' },
    blockers: [
      { missing: '脚手架模板 + 依赖安装缓存', reasonKey: 'packs.frontend.blocker.template' },
      { missing: '视觉验收（截图基线对比）未接入', reasonKey: 'packs.frontend.blocker.visual' },
    ],
  },
]

export function findPack(id: string): CapabilityPack | undefined {
  return CAPABILITY_PACKS.find(pack => pack.id === id)
}
