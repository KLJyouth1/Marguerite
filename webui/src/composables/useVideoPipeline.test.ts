/**
 * useVideoPipeline.test.ts — 调性 → 分镜 → 生成三段式向导的状态机。
 *
 * 覆盖：接单四项缺一不可、3 个调性方向、逐镜头确认/改一处回退、
 * 生成段恒为未接线、版本组保留原版、简报导出。
 *
 * Run: 独立 harness（见 p7-early/harness）。
 */
import { describe, expect, it } from 'vitest'
import {
  VIDEO_CUTS,
  VIDEO_MIX_PRESET,
  isIntakeComplete,
  missingIntakeFields,
  useVideoPipeline,
} from './useVideoPipeline'

const INTAKE = {
  subject: 'Mallow 桌宠宣传片',
  audience: '桌面端新用户',
  placement: '官网首页',
  mustKeep: ['雏菊主题', '山间小屋'],
}

const TONES = [
  { id: 't1', name: '高级质感', description: '克制冷静的质感画面' },
  { id: 't2', name: '松弛生活感', description: '日常、柔软、有呼吸感' },
  { id: 't3', name: '东方诗意', description: '留白、淡彩、诗意镜头' },
]

function readyPipeline() {
  const pipe = useVideoPipeline()
  expect(pipe.setIntake(INTAKE)).toBe(true)
  expect(pipe.proposeTones(TONES)).toBe(true)
  expect(pipe.selectTone('t2')).toBe(true)
  return pipe
}

describe('接单模板：四项缺一不让进生成', () => {
  it('四项齐全才算完成；缺项逐条报出', () => {
    expect(isIntakeComplete(INTAKE)).toBe(true)
    expect(missingIntakeFields(INTAKE)).toEqual([])
    expect(isIntakeComplete({ ...INTAKE, subject: '  ' })).toBe(false)
    expect(missingIntakeFields({ ...INTAKE, subject: '' })).toEqual(['拍什么'])
    expect(missingIntakeFields({ ...INTAKE, mustKeep: [] })).toEqual(['哪些内容必须保留'])
    expect(
      missingIntakeFields({ subject: '', audience: '', placement: '', mustKeep: [] }),
    ).toEqual(['拍什么', '给谁看', '用在哪里', '哪些内容必须保留'])
  })

  it('setIntake 不完整时停在 intake 段，不放行', () => {
    const pipe = useVideoPipeline()
    expect(pipe.setIntake({ ...INTAKE, audience: '' })).toBe(false)
    expect(pipe.phase.value).toBe('intake')
    expect(pipe.canEnterTone.value).toBe(false)
  })
})

describe('定调性：只出文字，3 个方向，选定才进分镜', () => {
  it('非 3 个方向 / id 重复 / 文案为空都拒绝', () => {
    const pipe = useVideoPipeline()
    pipe.setIntake(INTAKE)
    expect(pipe.proposeTones(TONES.slice(0, 2))).toBe(false)
    expect(pipe.proposeTones([TONES[0], TONES[0], TONES[1]])).toBe(false)
    expect(pipe.proposeTones([{ id: 'x', name: '', description: 'd' }, TONES[1], TONES[2]])).toBe(false)
    expect(pipe.tones.value).toEqual([])
  })

  it('选定不存在的调性拒绝；选定后进 storyboard 段', () => {
    const pipe = useVideoPipeline()
    pipe.setIntake(INTAKE)
    pipe.proposeTones(TONES)
    expect(pipe.selectTone('nope')).toBe(false)
    expect(pipe.selectTone('t1')).toBe(true)
    expect(pipe.phase.value).toBe('storyboard')
    expect(pipe.canEnterStoryboard.value).toBe(true)
  })
})

describe('定分镜：逐镜头确认，改一处回退待确认', () => {
  it('时长非法 / 画面或卖点为空拒绝入表', () => {
    const pipe = readyPipeline()
    expect(pipe.addShot({ durationSec: 0, frame: 'x', sellingPoint: 'y', sound: '' })).toBeNull()
    expect(pipe.addShot({ durationSec: 5, frame: '', sellingPoint: 'y', sound: '' })).toBeNull()
    expect(pipe.addShot({ durationSec: 5, frame: 'x', sellingPoint: '', sound: '' })).toBeNull()
    expect(pipe.shots.value).toHaveLength(0)
  })

  it('全部确认后才进 generate 段；改一处回退', () => {
    const pipe = readyPipeline()
    const s1 = pipe.addShot({ durationSec: 5, frame: '云海山顶小屋', sellingPoint: '雏菊主题', sound: '风声' })
    const s2 = pipe.addShot({ durationSec: 8, frame: 'Mallow 戴王冠', sellingPoint: '原创娃娃', sound: '钢琴' })
    expect(pipe.totalDurationSec.value).toBe(13)
    expect(pipe.canEnterGenerate.value).toBe(false)
    expect(pipe.confirmShot('nope')).toBe(false)
    pipe.confirmShot(s1!.id)
    expect(pipe.canEnterGenerate.value).toBe(false)
    pipe.confirmShot(s2!.id)
    expect(pipe.canEnterGenerate.value).toBe(true)
    expect(pipe.phase.value).toBe('generate')
    // 改一处：该镜头回待确认，整体退出 generate。
    expect(pipe.editShot(s1!.id, { frame: '云海山顶小屋（夜）' })).toBe(true)
    expect(pipe.canEnterGenerate.value).toBe(false)
    expect(pipe.phase.value).toBe('storyboard')
    expect(pipe.editShot(s1!.id, { durationSec: 0 })).toBe(false)
  })
})

describe('生成段：恒为未接线，不调后端', () => {
  it('requestGenerate 永远返回未接线原因', () => {
    const pipe = readyPipeline()
    expect(pipe.generateState.value).toBe('not-wired')
    const res = pipe.requestGenerate()
    expect(res.ok).toBe(false)
    expect(res.reason).toContain('未接线')
    expect(res.reason).toContain('packs.execute')
  })
})

describe('版本组与剪辑工程', () => {
  it('剪辑工程四档齐全；非法 cut 拒绝', () => {
    const pipe = readyPipeline()
    expect(VIDEO_CUTS.map((c) => c.id)).toEqual(['full', 'short-15', 'horizontal', 'vertical'])
    expect(pipe.selectCut('vertical')).toBe(true)
    expect(pipe.cutId.value).toBe('vertical')
    expect(pipe.selectCut('nope')).toBe(false)
  })

  it('新版保留原版：basedOn 须指向已存在的版', () => {
    const pipe = readyPipeline()
    expect(pipe.createVersion('', null)).toBeNull()
    expect(pipe.createVersion('v2', 'nope')).toBeNull()
    const v1 = pipe.createVersion('初版', null)
    expect(v1?.basedOn).toBeNull()
    const v2 = pipe.createVersion('改构图', v1!.id)
    expect(v2?.basedOn).toBe(v1!.id)
    expect(pipe.versions.value).toHaveLength(2)
  })
})

describe('简报导出：调性 + 接单四项 + 分镜表进 AGENTS.md', () => {
  it('导出含调性、必须保留项、分镜与混音预设', () => {
    const pipe = readyPipeline()
    const shot = pipe.addShot({ durationSec: 5, frame: '云海山顶小屋', sellingPoint: '雏菊主题', sound: '风声' })
    pipe.confirmShot(shot!.id)
    const brief = pipe.exportBrief()
    expect(brief).toContain('松弛生活感')
    expect(brief).toContain('雏菊主题')
    expect(brief).toContain('山间小屋')
    expect(brief).toContain('云海山顶小屋')
    expect(brief).toContain('已确认')
    expect(brief).toContain(VIDEO_MIX_PRESET)
  })
})
