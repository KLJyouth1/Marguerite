/** 三种编队预设：只描述开关，不包含任何运行数据。 */

import type { FormationConfig, FormationPreset } from './types'

function config(partial: Partial<FormationConfig>): FormationConfig {
  return {
    mainAgent: true,
    multiModel: false,
    subAgents: 0,
    expertTeam: false,
    swarm: false,
    memory: false,
    experience: false,
    knowledgeBase: false,
    toolDomain: false,
    ...partial,
  }
}

export const PRESETS: FormationPreset[] = [
  {
    id: 'solo',
    label: '单主控',
    hint: '一个主控角色直接执行任务。',
    config: config({ memory: true, knowledgeBase: true, toolDomain: true }),
  },
  {
    id: 'trio',
    label: '主控 + 3 子体',
    hint: '三个子体任务并行执行，主控侧不额外建节点。',
    config: config({
      multiModel: true,
      subAgents: 3,
      memory: true,
      knowledgeBase: true,
      toolDomain: true,
    }),
  },
  {
    id: 'expert-swarm',
    label: '主控 + 专家 + 蜂群',
    hint: '三个执行节点 + 一个审查节点 + 三个只读蜂群节点。',
    config: config({
      multiModel: true,
      subAgents: 3,
      expertTeam: true,
      swarm: true,
      memory: true,
      knowledgeBase: true,
      toolDomain: true,
    }),
  },
]

export const DEFAULT_PRESET_ID = 'solo'

export function presetById(id: string): FormationPreset {
  return PRESETS.find((preset) => preset.id === id) ?? PRESETS[0]
}

export function cloneConfig(source: FormationConfig): FormationConfig {
  return { ...source }
}

export function configsEqual(left: FormationConfig, right: FormationConfig): boolean {
  return (
    left.mainAgent === right.mainAgent &&
    left.multiModel === right.multiModel &&
    left.subAgents === right.subAgents &&
    left.expertTeam === right.expertTeam &&
    left.swarm === right.swarm &&
    left.memory === right.memory &&
    left.experience === right.experience &&
    left.knowledgeBase === right.knowledgeBase &&
    left.toolDomain === right.toolDomain
  )
}

export function presetIdForConfig(config: FormationConfig): string | null {
  const match = PRESETS.find((preset) => configsEqual(preset.config, config))
  return match ? match.id : null
}
