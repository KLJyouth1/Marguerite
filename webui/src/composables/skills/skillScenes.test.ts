// 防漂移校验：直接读仓库的 skills/ 目录，核对场景映射与推荐名单。
// 新增技能而没登记场景、或推荐名单与机械规则不一致时，这里会带着技能名变红。
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import {
  CURATED_EXTERNAL_SKILL_PREFIXES,
  INTENT_KEYWORDS_BY_SCENE,
  INTENT_SUGGESTION_LIMIT,
  RECOMMENDED_MIN_PROMPT_CHARS,
  RECOMMENDED_SKILLS,
  SKILL_SCENE_BY_NAME,
  SKILL_SCENE_IDS,
  SKILL_SCENE_LABEL_KEY,
  detectIntentScenes,
  isRecommendedSkill,
  skillScene,
  suggestSkillsForPrompt,
} from './skillScenes'

// 本文件在 webui/src/composables/skills/ 下，仓库根在往上四层。
const SKILLS_DIR = resolve(dirname(fileURLToPath(import.meta.url)), '../../../../skills')

interface YamlSkill {
  name: string
  description: string
  promptChars: number
}

function scalar(text: string, key: string): string {
  const match = text.match(new RegExp(`^${key}:[ \\t]*(.*?)[ \\t]*$`, 'm'))
  return match ? match[1].trim() : ''
}

/** 只取 prompt_template 块的正文长度：从 `prompt_template: |` 起到下一个顶格键为止。 */
function promptChars(text: string): number {
  const lines = text.replace(/\r\n/g, '\n').split('\n')
  const start = lines.findIndex(line => /^prompt_template:[ \t]*\|/.test(line))
  if (start < 0) return 0
  const body: string[] = []
  for (let i = start + 1; i < lines.length; i += 1) {
    const line = lines[i]
    if (line.trim() && !/^\s/.test(line)) break
    body.push(line.trim())
  }
  return body.join('\n').length
}

function yamlSkills(): YamlSkill[] {
  return readdirSync(SKILLS_DIR)
    .filter(entry => entry.endsWith('.yaml'))
    .sort()
    .map((entry) => {
      const text = readFileSync(join(SKILLS_DIR, entry), 'utf8')
      return {
        name: scalar(text, 'name'),
        description: scalar(text, 'description'),
        promptChars: promptChars(text),
      }
    })
}

function directorySkills(): string[] {
  return readdirSync(SKILLS_DIR)
    .filter(entry => statSync(join(SKILLS_DIR, entry)).isDirectory())
    .sort()
}

/** 与 skillScenes.ts 头部注释同一条规则。 */
function qualifiesAsRecommended(skill: YamlSkill): boolean {
  if (CURATED_EXTERNAL_SKILL_PREFIXES.some(prefix => skill.name.startsWith(prefix))) return true
  const hasTriggerMarker = /触发词?[:：]/.test(skill.description)
  return hasTriggerMarker && skill.promptChars >= RECOMMENDED_MIN_PROMPT_CHARS
}

describe('skillScenes', () => {
  it('exposes eight scenes with a label key for every filter value', () => {
    expect(SKILL_SCENE_IDS).toHaveLength(8)
    expect(new Set(SKILL_SCENE_IDS).size).toBe(8)
    for (const scene of SKILL_SCENE_IDS) {
      expect(SKILL_SCENE_LABEL_KEY[scene]).toBe(`cronSkills.skills.scene.${scene}`)
    }
    expect(SKILL_SCENE_LABEL_KEY.uncategorized).toBe('cronSkills.skills.scene.uncategorized')
  })

  it('returns null for a skill that was never registered', () => {
    expect(skillScene('not-a-real-skill')).toBeNull()
    expect(isRecommendedSkill('not-a-real-skill')).toBe(false)
  })

  it('assigns every bundled YAML skill and directory skill to a declared scene', () => {
    const names = [...yamlSkills().map(skill => skill.name), ...directorySkills()]
    expect(names.length).toBeGreaterThan(0)
    const unmapped = names.filter(name => !SKILL_SCENE_BY_NAME[name])
    // 失败时把技能名直接印出来：去 skillScenes.ts 的 SKILL_SCENE_BY_NAME 登记一个场景。
    expect(unmapped, `这些技能还没登记场景：${unmapped.join(', ')}`).toEqual([])

    const unknownScenes = Object.values(SKILL_SCENE_BY_NAME)
      .filter(scene => !(SKILL_SCENE_IDS as readonly string[]).includes(scene))
    expect(unknownScenes).toEqual([])
  })

  it('has no stale mapping entries for skills that no longer exist', () => {
    const names = new Set([...yamlSkills().map(skill => skill.name), ...directorySkills()])
    const stale = Object.keys(SKILL_SCENE_BY_NAME).filter(name => !names.has(name))
    expect(stale, `这些映射对应的技能已不存在：${stale.join(', ')}`).toEqual([])
  })

  it('derives the recommended list from the documented rule, nothing hand-picked', () => {
    const skills = yamlSkills()
    const expected = skills.filter(qualifiesAsRecommended).map(skill => skill.name).sort()
    const listed = [...RECOMMENDED_SKILLS].sort()
    expect(listed, '推荐名单与规则算出来的不一致（多出的或漏掉的见差异）').toEqual(expected)

    // 每个被推荐的技能都必须真实存在
    const names = new Set(skills.map(skill => skill.name))
    const phantom = listed.filter(name => !names.has(name))
    expect(phantom).toEqual([])
  })

  it('does not recommend a one-line skill, nor one whose description merely contains the word 触发', () => {
    // 六个一句话技能不进推荐梯队
    expect(isRecommendedSkill('commit')).toBe(false)
    expect(isRecommendedSkill('explain')).toBe(false)
    expect(isRecommendedSkill('refactor')).toBe(false)
    // 「触发热更新事件」不是触发词标记
    expect(isRecommendedSkill('dsh-market-install')).toBe(false)
    // 写明了触发词标记且提示词写透了用法的，进推荐梯队
    expect(isRecommendedSkill('engineering-reliability-discipline')).toBe(true)
  })

  // ---- 意图 → 场景 → 技能（机械命中） ----

  it('gives every scene at least one intent keyword', () => {
    for (const scene of SKILL_SCENE_IDS) {
      expect(
        INTENT_KEYWORDS_BY_SCENE[scene].length,
        `场景 ${scene} 没有任何意图关键词`,
      ).toBeGreaterThan(0)
    }
  })

  it('detects nothing for empty input instead of guessing a scene', () => {
    expect(detectIntentScenes('')).toEqual([])
    expect(detectIntentScenes('   \n\t ')).toEqual([])
    expect(suggestSkillsForPrompt('')).toEqual([])
  })

  it('orders scenes by keyword hit count, deterministically', () => {
    // 同时命中 coding（多个）与 design（一个）→ coding 必须在前
    const scenes = detectIntentScenes('帮我重构这个 Rust 接口，补上单元测试，顺便看下界面')
    expect(scenes[0]).toBe('coding')
    expect(scenes).toContain('design')
    // 同一输入两次结果必须逐字节一致（无随机、无时间依赖）
    expect(detectIntentScenes('帮我重构这个 Rust 接口，补上单元测试，顺便看下界面'))
      .toEqual(scenes)
  })

  it('only ever suggests recommended skills that belong to a detected scene', () => {
    const prompt = '帮我重构这个 Rust 接口并补单元测试'
    const scenes = detectIntentScenes(prompt)
    const suggested = suggestSkillsForPrompt(prompt)
    expect(suggested.length).toBeGreaterThan(0)
    for (const name of suggested) {
      expect(isRecommendedSkill(name), `${name} 不在推荐梯队却被建议`).toBe(true)
      expect(scenes, `${name} 的场景未被意图命中`).toContain(skillScene(name))
    }
  })

  it('honours the suggestion limit', () => {
    const broad = '代码 接口 数据库 重构 测试 视频 剪辑 设计 界面 浏览器 自动化 写作 公文 渲染 生成'
    expect(suggestSkillsForPrompt(broad, 3).length).toBeLessThanOrEqual(3)
    expect(suggestSkillsForPrompt(broad, 0)).toEqual([])
    expect(suggestSkillsForPrompt(broad).length).toBeLessThanOrEqual(INTENT_SUGGESTION_LIMIT)
  })

  it('never suggests a one-line skill even when its scene matches', () => {
    // commit / explain / refactor 是一句话技能：命中 coding 也不得被建议
    const suggested = suggestSkillsForPrompt('帮我看看这段代码并提交')
    expect(suggested).not.toContain('commit')
    expect(suggested).not.toContain('explain')
  })

  // ---- EQ-02（2026-12-10 缺口清单 G-5 / G-4 / G-2） ----

  it('matches English keywords on word boundaries, not as substrings', () => {
    // 子串误报三例：'ui'⊂build/guide/quick、'api'⊂capital、'market'⊂marketing。
    // 该句不含任何场景关键词的完整词形，修复前会因 includes 误命中 design/coding/plugins。
    expect(
      detectIntentScenes('please build a guide and quickly review the capital of marketing'),
    ).toEqual([])
    // 真正的独立英文词仍须命中，词边界不得把召回一起砍掉
    const scenes = detectIntentScenes('design the UI and fix the api layer')
    expect(scenes).toContain('design')
    expect(scenes).toContain('coding')
  })

  it('covers the gap domains from the EQ-02 list: testing, debugging, stock, vm, kb', () => {
    // G-4：coding 只收「单元测试」，裸词「测试 / test」不命中
    expect(detectIntentScenes('帮我写测试')).toContain('coding')
    expect(detectIntentScenes('run the test suite')).toContain('coding')
    // G-4：coding/workflow 均无 'debug'，workflow 只收「调试纪律」
    expect(detectIntentScenes('debug this crash')).toContain('coding')
    expect(detectIntentScenes('帮我调试这个流程')).toContain('workflow')
    // G-4：股票/金融/行情/回测/基金/投资 零收录 → 归 writing（研究/数据同族）
    expect(detectIntentScenes('帮我看看这只股票的行情，顺便做个回测')).toContain('writing')
    // G-4：VM/沙箱/隔离/还原点 零收录 → 归 automation（桌面/沙箱同族）
    expect(detectIntentScenes('在沙箱虚拟机里跑，记得开隔离')).toContain('automation')
    expect(detectIntentScenes('start a vm sandbox')).toContain('automation')
    // G-4：知识库/记忆/检索 零收录 → 归 writing（调研/研究同族）
    expect(detectIntentScenes('从知识库里检索我存过的记忆')).toContain('writing')
  })

  it('treats a plugins-only hit as an explicit empty suggestion, not a silent miss', () => {
    // G-2：plugins 场景成员无一达到推荐门槛（机械规则，见 :110 的重算比对），
    // 命中 plugins 但建议为空是**已声明的语义**，不是意图识别失灵——此断言锁定该语义，
    // 将来若有 plugins 技能进入 RECOMMENDED_SKILLS，本测试会红并提醒同步改口径。
    expect(detectIntentScenes('帮我安装这个插件，看看技能市场')).toContain('plugins')
    expect(suggestSkillsForPrompt('帮我安装这个插件')).toEqual([])
  })
})
