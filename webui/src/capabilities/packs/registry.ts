import type { CapabilityPack } from './schema'

/**
 * 能力包注册表（唯一真源）。
 *
 * 新增领域能力只改这里 + 执行器，不新增页面/路由/左栏入口。
 * 各包只列出已接线的动作。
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
      {
        action: 'docx',
        phrases: ['写份报告', '生成 word', '导出 docx', '做一份方案', 'make a report'],
        keywords: ['word', 'docx', '报告', '方案', '纪要', '文档', 'report'],
      },
    ],
    actions: [
      { id: 'pptx', label: 'PPT 演示文稿', producesFiles: true },
      { id: 'docx', label: 'Word 文档', producesFiles: true },
      { id: 'xlsx', label: 'Excel 工作表', producesFiles: true },
    ],
    tools: [
      'office_artifact_create',
      '/api/office/templates',
      '/api/office/preview',
      '/api/office/generate',
      '/api/office/reveal',
    ],
    permissions: { approval: 'none', scopes: ['workspace.write', 'office.generate'] },
    preview: { kind: 'slides', inChat: true },
    params: [
      { key: 'template', type: 'select', default: 'formal-report', label: '模板' },
      { key: 'title', type: 'string', default: '', label: '标题' },
      { key: 'subtitle', type: 'string', default: '', label: '副标题' },
      { key: 'outline', type: 'text', default: '', label: '内容大纲' },
    ],
    defaults: { template: 'formal-report', title: '', subtitle: '', outline: '' },
    acceptance: [
      'docx / pptx / xlsx 都是真 OOXML：ZIP 容器 + 必需部件齐全，WPS/Office 能直接打开',
      '同一模板的配色与字体来自设计令牌，PPT 主题部件被回写（不是逐段刷色）',
      'PPT 页数 = 预览页数；Excel 里是真公式、真条件格式、原生长图表',
      '失败必须带错误码与修复建议（缺字体 / 图片路径不存在 / 列数超限），不静默',
    ],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.office.degraded' },
  },

  {
    id: 'image-design',
    nameKey: 'packs.image.name',
    descKey: 'packs.image.desc',
    status: 'wired',
    domain: 'image',
    intents: [{ action: 'design', phrases: ['封面卡片', 'svg cover'], keywords: ['svg'] }],
    actions: [{ id: 'design', label: 'SVG', producesFiles: true }],
    tools: ['packs.execute'],
    permissions: { approval: 'none', scopes: ['workspace.write'] },
    preview: { kind: 'none', inChat: true },
    params: [
      { key: 'title', type: 'string', default: 'Cover', labelKey: 'packs.image.field.title' },
      { key: 'size', type: 'select', default: '1024x1024', options: ['1024x1024', '1536x1024', '1024x1536'], labelKey: 'packs.image.field.size' },
    ],
    defaults: { title: 'Cover', size: '1024x1024' },
    acceptance: ['离线生成 SVG 文件'],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.image.desc' },
  },
  {
    id: 'database-design',
    nameKey: 'packs.database.name',
    descKey: 'packs.database.desc',
    status: 'wired',
    domain: 'database',
    intents: [{ action: 'schema', phrases: ['建表语句', 'sqlite schema'], keywords: ['sqlite ddl'] }],
    actions: [{ id: 'schema', label: 'SQLite DDL', producesFiles: true }],
    tools: ['packs.execute'],
    permissions: { approval: 'none', scopes: ['workspace.write'] },
    preview: { kind: 'none', inChat: true },
    params: [
      { key: 'table', type: 'string', default: 'items', labelKey: 'packs.database.field.table' },
      { key: 'columns', type: 'text', default: 'id INTEGER\nname TEXT', labelKey: 'packs.database.field.columns' },
    ],
    defaults: { table: 'items', columns: 'id INTEGER\nname TEXT' },
    acceptance: ['离线生成 SQLite DDL 文件'],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.database.desc' },
  },
  {
    id: 'backend-dev',
    nameKey: 'packs.backend.name',
    descKey: 'packs.backend.desc',
    status: 'wired',
    domain: 'backend',
    intents: [{ action: 'openapi', phrases: ['接口契约', 'openapi contract'], keywords: ['openapi 3.1 get'] }],
    actions: [{ id: 'openapi', label: 'OpenAPI 3.1 GET', producesFiles: true }],
    tools: ['packs.execute'],
    permissions: { approval: 'none', scopes: ['workspace.write'] },
    preview: { kind: 'none', inChat: true },
    params: [
      { key: 'title', type: 'string', default: 'Items API', labelKey: 'packs.backend.field.title' },
      { key: 'path', type: 'string', default: '/items', labelKey: 'packs.backend.field.path' },
    ],
    defaults: { title: 'Items API', path: '/items' },
    acceptance: ['离线生成 OpenAPI 3.1 GET 文件'],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.backend.desc' },
  },
  {
    id: 'frontend-dev',
    nameKey: 'packs.frontend.name',
    descKey: 'packs.frontend.desc',
    status: 'wired',
    domain: 'frontend',
    intents: [{ action: 'page', phrases: ['静态页面', 'static page'], keywords: ['html'] }],
    actions: [{ id: 'page', label: 'HTML', producesFiles: true }],
    tools: ['packs.execute'],
    permissions: { approval: 'none', scopes: ['workspace.write'] },
    preview: { kind: 'none', inChat: true },
    params: [
      { key: 'title', type: 'string', default: 'Overview', labelKey: 'packs.frontend.field.title' },
      { key: 'content', type: 'text', default: 'Hello', labelKey: 'packs.frontend.field.content' },
    ],
    defaults: { title: 'Overview', content: 'Hello' },
    acceptance: ['离线生成 HTML 文件'],
    degradation: { mode: 'explicit-fail', reasonKey: 'packs.frontend.desc' },
  },
]

export function findPack(id: string): CapabilityPack | undefined {
  return CAPABILITY_PACKS.find(pack => pack.id === id)
}
