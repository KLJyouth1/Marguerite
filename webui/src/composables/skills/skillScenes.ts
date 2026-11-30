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
  'examples': 'coding',
  'fix': 'coding',
  'miniprogram-dev': 'coding',
  'mobile-app-dev': 'coding',
  'project-audit': 'coding',
  'refactor': 'coding',
  'readonly-code-quality': 'coding',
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
