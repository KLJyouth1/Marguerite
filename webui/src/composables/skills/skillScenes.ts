// 技能的场景分类与推荐梯队。
//
// 分类是展示层的元数据：技能 YAML 只有八个固定字段，没有分类键；改 YAML 结构会牵动
// Rust 加载器与市场索引生成器，所以映射放在这里，由 skillScenes.test.ts 直接读
// skills/ 目录做防漂移校验——新增技能而没登记场景时，那条测试会带着技能名变红。
//
// 场景（8 个）：
// - coding      编码与审查：接口、数据库、代码规范、小程序与移动端、项目审计
// - workflow    工程流程：调试纪律、可靠性、交付团队、superpowers 流程库
// - design      设计与图像：界面与审美、分层改图、资产入库
// - video       视频与剧本：剪辑、超分、连续性、剧本
// - generation  生成与 3D：图片 / 视频 / 音频生成管线、ComfyUI、Blender
// - automation  浏览器与桌面：网页取证、桌面操控、应用 CLI
// - writing     写作与办公：研究方法、数据纪律、文风、公文、WPS
// - plugins     插件与技能包：DSH 市场操作、第三方技能包
//
// 推荐梯队的判定是机械的，不凭印象挑：
// 描述里写明了触发词标记（「触发：」或「触发词：」——只是句子里有「触发」两个字不算，
// 例如「触发热更新事件」），且提示词模板不少于 RECOMMENDED_MIN_PROMPT_CHARS 字；
// 或者来自 CURATED_EXTERNAL_SKILL_PREFIXES 里登记的外部成熟库。
// skillScenes.test.ts 会按同一条规则从 skills/*.yaml 重算一遍并与名单逐个比对。

export type SkillScene =
  | 'coding'
  | 'workflow'
  | 'design'
  | 'video'
  | 'generation'
  | 'automation'
  | 'writing'
  | 'plugins'

/** 筛选值：八个场景，外加「未分类」——给用户自己装的、这里没登记的技能留一个去处。 */
export type SkillSceneFilter = SkillScene | 'uncategorized'

export const SKILL_SCENE_IDS: readonly SkillScene[] = [
  'coding',
  'workflow',
  'design',
  'video',
  'generation',
  'automation',
  'writing',
  'plugins',
]

/** 显式写出每个键名：check-i18n 只统计源码里的字面量键，不解析模板字符串。 */
export const SKILL_SCENE_LABEL_KEY: Readonly<Record<SkillSceneFilter, string>> = {
  coding: 'cronSkills.skills.scene.coding',
  workflow: 'cronSkills.skills.scene.workflow',
  design: 'cronSkills.skills.scene.design',
  video: 'cronSkills.skills.scene.video',
  generation: 'cronSkills.skills.scene.generation',
  automation: 'cronSkills.skills.scene.automation',
  writing: 'cronSkills.skills.scene.writing',
  plugins: 'cronSkills.skills.scene.plugins',
  uncategorized: 'cronSkills.skills.scene.uncategorized',
}

/** 技能名 → 场景。键是 skills/ 下的 YAML `name`，或目录型技能的目录名。 */
export const SKILL_SCENE_BY_NAME: Readonly<Record<string, SkillScene>> = {
  // 编码与审查
  'backend-api-design': 'coding',
  'bug-hunt-brain': 'coding',
  'code-style-review': 'coding',
  'commit': 'coding',
  'db-schema-review': 'coding',
  'doc': 'coding',
  'explain': 'coding',
  'fix': 'coding',
  'miniprogram-dev': 'coding',
  'mobile-app-dev': 'coding',
  'project-audit': 'coding',
  'refactor': 'coding',
  'test': 'coding',
  // 工程流程
  'agent-team-debug': 'workflow',
  'engineering-reliability-discipline': 'workflow',
  'delivery-squad': 'workflow',
  'superpowers-brainstorming': 'workflow',
  'superpowers-executing-plans': 'workflow',
  'superpowers-finishing-a-development-branch': 'workflow',
  'superpowers-receiving-code-review': 'workflow',
  'superpowers-sync-upstream': 'workflow',
  'superpowers-systematic-debugging': 'workflow',
  'superpowers-test-driven-development': 'workflow',
  'superpowers-using-git-worktrees': 'workflow',
  'superpowers-verification-before-completion': 'workflow',
  'superpowers-writing-plans': 'workflow',
  'superpowers-writing-skills': 'workflow',
  // 设计与图像
  'admin-console-design': 'design',
  'asset-library': 'design',
  'frontend-aesthetics': 'design',
  'psd-layer-edit': 'design',
  // 视频与剧本
  'film-continuity-supervisor': 'video',
  'local-ffmpeg-edit': 'video',
  'openmotion-director': 'video',
  'screenplay-studio': 'video',
  'vertical-film-pipeline': 'video',
  'video-edit-pipeline': 'video',
  'video-superresolution': 'video',
  // 生成与 3D
  'blender-swarm-modeling': 'generation',
  'blender-skills': 'generation',
  'blender3d': 'generation',
  'comfyui-pipeline': 'generation',
  'media-gen-pipeline': 'generation',
  'workflow-canvas': 'generation',
  // 浏览器与桌面
  'agent-browser-forensics': 'automation',
  'browser-ops': 'automation',
  'cli-anything-computer-use': 'automation',
  'fps': 'automation',
  'marguerite-desktop-control': 'automation',
  // 写作与办公
  'chinese-official-writing': 'writing',
  'cli-anything-wps': 'writing',
  'competition-pitch-deck': 'writing',
  'data-authenticity': 'writing',
  'de-ai-writing': 'writing',
  'deep-research-method': 'writing',
  'love-strategist': 'writing',
  'relationship-coach': 'writing',
  'wps-office-ops': 'writing',
  // 插件与技能包
  'codebuddy': 'plugins',
  'dsh-market-install': 'plugins',
  'dsh-market-list': 'plugins',
  'dsh-market-search': 'plugins',
  'dsh-market-upgrade': 'plugins',
  'trae': 'plugins',
  'trae-kb': 'plugins',
  'workbuddy': 'plugins',
}

/** 外部成熟库：它们的描述不写触发词（靠自然语言匹配），单列一张登记表。 */
export const CURATED_EXTERNAL_SKILL_PREFIXES: readonly string[] = ['superpowers-']

/** 推荐门槛：提示词模板至少这么长，才算写透了用法而不是一句话。 */
export const RECOMMENDED_MIN_PROMPT_CHARS = 400

/** 推荐梯队。名单由上面那条机械规则得出，测试会重算比对，不要手工增删。 */
export const RECOMMENDED_SKILLS: ReadonlySet<string> = new Set([
  'agent-team-debug',
  'asset-library',
  'backend-api-design',
  'blender-swarm-modeling',
  'browser-ops',
  'bug-hunt-brain',
  'code-style-review',
  'competition-pitch-deck',
  'comfyui-pipeline',
  'db-schema-review',
  'engineering-reliability-discipline',
  'film-continuity-supervisor',
  'frontend-aesthetics',
  'local-ffmpeg-edit',
  'media-gen-pipeline',
  'miniprogram-dev',
  'mobile-app-dev',
  'project-audit',
  'psd-layer-edit',
  'screenplay-studio',
  'superpowers-brainstorming',
  'superpowers-executing-plans',
  'superpowers-finishing-a-development-branch',
  'superpowers-receiving-code-review',
  'superpowers-sync-upstream',
  'superpowers-systematic-debugging',
  'superpowers-test-driven-development',
  'superpowers-using-git-worktrees',
  'superpowers-verification-before-completion',
  'superpowers-writing-plans',
  'superpowers-writing-skills',
  'video-edit-pipeline',
  'video-superresolution',
  'vertical-film-pipeline',
  'workflow-canvas',
  'wps-office-ops',
])

/** 技能的场景；没登记的返回 null（界面上归入「未分类」）。 */
export function skillScene(name: string): SkillScene | null {
  return SKILL_SCENE_BY_NAME[name] ?? null
}

export function isRecommendedSkill(name: string): boolean {
  return RECOMMENDED_SKILLS.has(name)
}

// ---------------------------------------------------------------------------
// 意图 → 场景 → 技能：机械命中，不新造分类器。
// ---------------------------------------------------------------------------
//
// 计划要求「意图识别 → 选 skills / 插件 / tools」，但同时禁止新造分类器（一个模型
// 调用会让每次输入都多一次往返与一份不可解释的失败面）。因此这里沿用本文件既有的
// 机械口径：与「触发词标记 + 提示词字数」同一种思路 —— 关键词命中即算，命中数高者
// 靠前；命中数相同时按 SKILL_SCENE_IDS 的声明顺序，保证同一输入永远得到同一结果。
//
// 关键词表是**数据**，不是判据：改动它不需要改任何逻辑；新增场景时本表必须同步补齐，
// 否则 skillScenes.test.ts 会变红。

/** 每个场景的意图关键词（中文为主，保留常见英文术语）。 */
export const INTENT_KEYWORDS_BY_SCENE: Readonly<Record<SkillScene, readonly string[]>> = {
  coding: [
    '代码', '编程', '接口', '数据库', '重构', '单元测试', '测试', '报错', '编译',
    '代码审查', '修复', '调试', '类型', '函数', '模块', '依赖',
    'api', 'sql', 'refactor', 'typescript', 'rust', 'python', 'bug', 'lint',
    'test', 'debug',
  ],
  workflow: [
    '流程', '计划', '实施', '交付', '验收', '回滚', '分支', '调试纪律', '调试',
    '可靠性', '排期', '里程碑', '复盘',
    'plan', 'verify', 'rollback', 'worktree', 'checklist', 'debug',
  ],
  design: [
    '设计', '界面', '审美', '排版', '配色', '视觉', '图层', '品牌',
    '图标', '设计稿', '样式',
    'ui', 'ux', 'psd', 'layout', 'design',
  ],
  video: [
    '视频', '剪辑', '剧本', '字幕', '超分', '分镜', '连续性', '镜头',
    '成片', '调色',
    'ffmpeg', 'video', 'storyboard',
  ],
  generation: [
    '生成', '渲染', '3d', '建模', '图片生成', '文生图', '文生视频', '音频',
    '配音', '合成',
    'blender', 'comfyui', 'tts', 'render',
  ],
  automation: [
    '浏览器', '网页', '抓取', '桌面', '操控', '鼠标', '键盘', '自动化',
    '截图', '窗口', '点击', '虚拟机', '沙箱', '隔离', '还原点',
    'browser', 'screenshot', 'cli', 'desktop', 'vm',
  ],
  writing: [
    '写作', '文案', '公文', '报告', '调研', '研究', '数据', '演示',
    '文风', '润色', '恋爱', '情感', '约会', '翻译',
    '股票', '行情', '回测', '基金', '投资', '金融',
    '知识库', '记忆', '检索',
    'ppt', 'wps', 'research', 'report', 'translate',
  ],
  plugins: [
    '插件', '技能包', '市场', '安装技能', '升级技能', '第三方技能',
    'dsh', 'trae', 'market',
  ],
}

/** 一次建议最多返回多少个技能（避免把整个推荐梯队糊到界面上）。 */
export const INTENT_SUGGESTION_LIMIT = 6

// EQ-02 G-5（2026-12-10）：纯子串 `text.includes` 会让英文短词误命中——'ui'⊂build/guide/quick、
// 'api'⊂capital、'market'⊂marketing。ASCII 词形关键词改为词边界匹配（前后须是非字母数字，
// 串首串尾也算）；含中文的关键词仍用子串（中文无词形边界可言，词长本身已足够特异）。
const ASCII_KEYWORD_RE = /^[a-z0-9]+$/
const BOUNDARY_RE_CACHE = new Map<string, RegExp>()

function keywordHits(text: string, keyword: string): boolean {
  const kw = keyword.toLowerCase()
  if (ASCII_KEYWORD_RE.test(kw)) {
    // kw 已限定为 [a-z0-9]，无需转义即可安全嵌入正则。
    let re = BOUNDARY_RE_CACHE.get(kw)
    if (!re) {
      re = new RegExp(`(?:^|[^a-z0-9])${kw}(?:[^a-z0-9]|$)`)
      BOUNDARY_RE_CACHE.set(kw, re)
    }
    return re.test(text)
  }
  return text.includes(kw)
}

/**
 * 机械识别提示词命中的场景；命中数多者靠前，同分按声明顺序。
 *
 * 空输入返回空数组 —— 「没命中」不得被伪装成「命中了某个场景」。
 */
export function detectIntentScenes(prompt: string): SkillScene[] {
  const text = prompt.trim().toLowerCase()
  if (!text) return []
  const scored: { scene: SkillScene; hits: number; order: number }[] = []
  SKILL_SCENE_IDS.forEach((scene, order) => {
    const hits = INTENT_KEYWORDS_BY_SCENE[scene].filter(keyword =>
      keywordHits(text, keyword),
    ).length
    if (hits > 0) scored.push({ scene, hits, order })
  })
  return scored
    .sort((a, b) => (b.hits - a.hits) || (a.order - b.order))
    .map(entry => entry.scene)
}

/**
 * 按意图给出建议技能。
 *
 * 两条硬约束（与本文件既有的机械口径一致）：
 * 1. 只从 `RECOMMENDED_SKILLS` 里取 —— 未达推荐门槛的一句话技能不进建议；
 * 2. 只取场景命中了意图的技能 —— 不得因为「它很常用」就越过意图乱推。
 *
 * 空结果的已声明语义（EQ-02 G-2，2026-12-10）：plugins 场景成员（codebuddy、dsh-market-*、
 * trae、trae-kb、workbuddy）按机械规则无一达到推荐门槛，因此**仅命中 plugins** 的输入返回
 * 空数组是明确语义（该场景暂无可推荐的技能），不是意图识别失灵；skillScenes.test.ts 有
 * 一条测试锁定该语义，将来任何 plugins 成员进入推荐梯队都会让它变红并提醒同步口径。
 * 其余场景命中后必有建议（coding/workflow/design/video/generation/automation/writing 均有
 * 推荐成员，见 RECOMMENDED_SKILLS）。
 */
export function suggestSkillsForPrompt(
  prompt: string,
  limit: number = INTENT_SUGGESTION_LIMIT,
): string[] {
  const scenes = detectIntentScenes(prompt)
  if (scenes.length === 0 || limit <= 0) return []
  const wanted = new Set(scenes)
  const picked: string[] = []
  for (const scene of scenes) {
    const inScene = [...RECOMMENDED_SKILLS]
      .filter(name => SKILL_SCENE_BY_NAME[name] === scene && wanted.has(scene))
      .sort()
    for (const name of inScene) {
      if (picked.length >= limit) return picked
      if (!picked.includes(name)) picked.push(name)
    }
  }
  return picked
}
