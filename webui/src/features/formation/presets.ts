/** 三种编队预设：只描述开关，不包含任何运行数据。展示名/说明走六语 locale（getter 响应式）。 */

import { presetHint, presetLabel } from './copy'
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
    get label() {
      return presetLabel('solo')
    },
    get hint() {
      return presetHint('solo')
    },
    config: config({ memory: true, knowledgeBase: true, toolDomain: true }),
  },
  {
    id: 'trio',
    get label() {
      return presetLabel('trio')
    },
    get hint() {
      return presetHint('trio')
    },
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
    get label() {
      return presetLabel('expert-swarm')
    },
    get hint() {
      return presetHint('expert-swarm')
    },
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
