import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import i18n from '@/i18n'
import { useSkillsCatalog } from './useSkillsCatalog'

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: vi.fn() }),
}))

function catalogWith(skills: Array<Record<string, unknown>>) {
  return useSkillsCatalog({
    waitForConnection: vi.fn(async () => undefined),
    call: vi.fn(async () => ({ skills })),
  } as never, {
    proposals: ref([]),
    autoEnabledSkills: ref([]),
    proposalsSettings: ref({
      available: false,
      enabled: false,
      on_dream_complete: false,
      auto_enable: false,
      auto_enable_max_risk: 'low' as const,
    }),
    loadProposals: vi.fn(async () => undefined),
  })
}

// local-ffmpeg-edit 属于「视频与剧本」且在推荐梯队；commit 属于「编码与审查」但不在；
// my-own-skill 没登记场景；元技能单独成组，不计入场景数量。
const SKILLS = [
  { name: 'local-ffmpeg-edit', status: 'ready', description: '本地剪辑' },
  { name: 'commit', status: 'ready', description: '提交信息' },
  { name: 'my-own-skill', status: 'ready', description: '用户自己装的' },
  { name: 'superpowers-brainstorming', status: 'ready', kind: 'meta' },
]

function listedNames(catalog: ReturnType<typeof useSkillsCatalog>): string[] {
  return catalog.visibleLayerGroups.value.flatMap(group => group.skills.map(skill => skill.name))
}

function tileKeys(catalog: ReturnType<typeof useSkillsCatalog>): string[] {
  return catalog.sceneTiles.value.map(tile => `${tile.key}=${tile.count}`)
}

describe('useSkillsCatalog scene filter', () => {
  it('counts every scene from the loaded list and leaves meta skills out of the counts', async () => {
    const catalog = catalogWith(SKILLS)
    await catalog.loadData()

    expect(catalog.sceneFilter.value).toBe('all')
    expect(tileKeys(catalog)).toEqual([
      'all=3',
      'coding=1',
      'workflow=0',
      'design=0',
      'video=1',
      'generation=0',
      'automation=0',
      'writing=0',
      'plugins=0',
      'uncategorized=1',
    ])
    expect(listedNames(catalog).sort()).toEqual([
      'commit',
      'local-ffmpeg-edit',
      'my-own-skill',
    ])
  })

  it('narrows the list to one scene and puts unregistered skills under uncategorized', async () => {
    const catalog = catalogWith(SKILLS)
    await catalog.loadData()

    catalog.setSceneFilter('video')
    expect(listedNames(catalog)).toEqual(['local-ffmpeg-edit'])

    catalog.setSceneFilter('uncategorized')
    expect(listedNames(catalog)).toEqual(['my-own-skill'])

    catalog.setSceneFilter('all')
    expect(listedNames(catalog)).toHaveLength(3)
  })

  it('keeps only the recommended tier, stacked on top of the scene filter', async () => {
    const catalog = catalogWith(SKILLS)
    await catalog.loadData()

    catalog.setRecommendedOnly(true)
    expect(listedNames(catalog)).toEqual(['local-ffmpeg-edit'])

    catalog.setSceneFilter('coding')
    expect(listedNames(catalog)).toEqual([])
    expect(catalog.emptyMessage.value).toBe(i18n.global.t('cronSkills.skills.emptyScene'))
  })

  it('stacks the scene filter with the search text', async () => {
    const catalog = catalogWith(SKILLS)
    await catalog.loadData()

    catalog.filterText.value = 'ffmpeg'
    catalog.setSceneFilter('coding')
    expect(listedNames(catalog)).toEqual([])

    catalog.setSceneFilter('video')
    expect(listedNames(catalog)).toEqual(['local-ffmpeg-edit'])
  })

  it('drops the uncategorized tile once every loaded skill has a scene', async () => {
    const catalog = catalogWith(SKILLS.filter(skill => skill.name !== 'my-own-skill'))
    await catalog.loadData()

    expect(tileKeys(catalog)).not.toContain('uncategorized=0')
    expect(tileKeys(catalog).some(key => key.startsWith('uncategorized'))).toBe(false)
  })
})
