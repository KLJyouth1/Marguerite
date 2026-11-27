// 防漂移校验：直接读仓库的 skills/ 目录，核对场景映射与推荐名单。
// 新增技能而没登记场景、或推荐名单与机械规则不一致时，这里会带着技能名变红。
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import {
  CURATED_EXTERNAL_SKILL_PREFIXES,
  RECOMMENDED_MIN_PROMPT_CHARS,
  RECOMMENDED_SKILLS,
  SKILL_SCENE_BY_NAME,
  SKILL_SCENE_IDS,
  SKILL_SCENE_LABEL_KEY,
  isRecommendedSkill,
  skillScene,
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
})
