import { describe, expect, it } from 'vitest'
import { ARK_PACKS, findArkPack } from './ark'
import { CAPABILITY_PACKS, findPack } from './registry'
import { validatePack } from './schema'
import { detectPackIntent } from './intents'

/**
 * 协作方舟五个 Skill 的 pack 契约测试。
 *
 * 依据：`docs/design/collaboration-ark-2026-11-30.md` §2–§6（每个 Skill 的
 * 输入 / AI 任务 / 人决策点 / 输出 / 检查点）与落地计划阶段 1 验收标准：
 * 5 个 pack 定义文件齐全、字段与设计稿一一对应、检查点可在执行时逐项判定、
 * 人决策点有明确标注（AI 不会越权代决）。
 */
describe('ark packs', () => {
  it('declares five skills, one per stage, in design order', () => {
    expect(ARK_PACKS.map(pack => pack.id)).toEqual([
      'ark-direction',
      'ark-requirements',
      'ark-develop',
      'ark-test',
      'ark-accept',
    ])
  })

  it('passes schema validation for every ark pack', () => {
    for (const pack of ARK_PACKS) {
      expect(validatePack(pack), pack.id).toEqual([])
    }
  })

  it('registers every ark pack in the single registry', () => {
    for (const pack of ARK_PACKS) {
      expect(findPack(pack.id)).toBe(pack)
    }
    expect(CAPABILITY_PACKS).toContainEqual(expect.objectContaining({ id: 'ark-direction' }))
    expect(findArkPack('ark-test')?.id).toBe('ark-test')
  })

  it('marks every ark pack declared (definition only, no executor yet)', () => {
    for (const pack of ARK_PACKS) {
      expect(pack.status, pack.id).toBe('declared')
      expect(pack.domain, pack.id).toBe('ark')
      expect(pack.blockers?.length, pack.id).toBeGreaterThan(0)
    }
  })

  it('carries the design checkpoints verbatim (four per skill)', () => {
    const expected: Record<string, string[]> = {
      'ark-direction': [
        '目标用户写清了（不是“所有人”）',
        '成功标准可衡量（有数字或可判定条件，不是“做得好”）',
        '明确不做清单非空',
        '人已签字（在文档里写“已确认 + 日期 + 姓名/代号”）',
      ],
      'ark-requirements': [
        '每条 P0/P1 需求都有可判定的验收标准',
        'MVP 范围已书面确认，无“顺便做一下”的模糊项',
        '外部依赖与风险已列出，未验证的已标注',
        '任务无“巨型任务”（单任务超过 1 天需说明理由）',
      ],
      'ark-develop': [
        '日志已更新（无“做了但没记”的任务）',
        '任务有验证结果（自测通过 / 失败原因 / 待 Windows 验证）',
        '阻塞与遗留已记录，未隐藏',
        '状态已流转，面板与日志一致',
      ],
      'ark-test': [
        '全部 P0 测试项通过（或人书面豁免并记录理由）',
        '无未记录的失败（失败必须有记录与处置）',
        '“待 Windows/真机验证”项已单独列出，不混入“已通过”',
        '已知问题清单已确认（人已知晓并接受进入验收）',
      ],
      'ark-accept': [
        '需求对照表逐条有结论，无跳项',
        '验收结论有人签字（姓名/代号 + 日期）',
        '未交付项有明确去向（后续补 / 砍掉 / 放弃），无悬空项',
        '项目已归档或已返工立项，不停在“做了一半没人管”',
      ],
    }
    for (const pack of ARK_PACKS) {
      expect(pack.acceptance, pack.id).toEqual(expected[pack.id])
    }
  })

  it('labels every human decision point (AI must not decide in their place)', () => {
    for (const pack of ARK_PACKS) {
      expect(pack.humanDecisions?.length, pack.id).toBeGreaterThan(0)
      for (const decision of pack.humanDecisions!) {
        expect(decision.trim(), pack.id).not.toBe('')
      }
    }
    // 验收签字只能人做 —— 这条必须在定义里写明。
    expect(findArkPack('ark-accept')?.humanDecisions?.join('')).toContain('验收签字只能人做')
  })

  it('lists AI tasks and stage outputs for every skill', () => {
    for (const pack of ARK_PACKS) {
      expect(pack.aiTasks?.length, pack.id).toBeGreaterThan(0)
      expect(pack.outputs?.length, pack.id).toBeGreaterThan(0)
    }
    expect(findArkPack('ark-direction')?.outputs).toEqual([
      'projects/<项目>/01-direction.md《方向决定书》',
    ])
    expect(findArkPack('ark-requirements')?.outputs).toEqual([
      'projects/<项目>/02-requirements.md《需求清单》',
      'projects/<项目>/03-tasks.md《任务拆解》初版',
    ])
    expect(findArkPack('ark-accept')?.outputs).toEqual([
      'projects/<项目>/05-acceptance.md《验收结论》（对照表 + 结论 + 人签字 + 后续待办）',
    ])
  })

  it('requires the project slug and the idea as inputs', () => {
    for (const pack of ARK_PACKS) {
      const keys = pack.params.map(param => param.key)
      expect(keys, pack.id).toEqual(['projectSlug', 'projectName', 'input', 'arkRoot'])
      expect(pack.params.find(param => param.key === 'projectSlug')?.required, pack.id).toBe(true)
      expect(pack.params.find(param => param.key === 'input')?.required, pack.id).toBe(true)
      expect(pack.defaults.arkRoot, pack.id).toBe('ark')
    }
  })

  it('fails explicitly instead of pretending to execute', () => {
    for (const pack of ARK_PACKS) {
      expect(pack.degradation.mode, pack.id).toBe('explicit-fail')
      expect(pack.preview.inChat, pack.id).toBe(true)
    }
  })

  it('resolves ark intents without stealing existing packs', () => {
    expect(detectPackIntent('这个想法做不做，帮我做个方向制定')?.packId).toBe('ark-direction')
    expect(detectPackIntent('帮我拆一下需求，定 MVP 范围')?.packId).toBe('ark-requirements')
    expect(detectPackIntent('今天做哪几个开发任务，帮我排期')?.packId).toBe('ark-develop')
    expect(detectPackIntent('按质量门跑一下测试清单')?.packId).toBe('ark-test')
    expect(detectPackIntent('这个项目能不能发，帮我验收签字')?.packId).toBe('ark-accept')
    // 已有包的意图不受影响。
    expect(detectPackIntent('把这段音频剪成 30 秒')?.packId).toBe('audio-editing')
    expect(detectPackIntent('帮我做个 10 页的 PPT')?.packId).toBe('office-docs')
  })
})
