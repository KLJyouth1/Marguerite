import { describe, expect, it } from 'vitest'
import {
  activePrompt,
  applyStageToShotPlan,
  compilePrompt,
  createProject,
  createShot,
  defaultStage,
  layoutShotNodes,
  normalizeProject,
  type Shot,
} from './model'

function makeShot(overrides: Partial<Shot> = {}): Shot {
  const project = createProject()
  const shot = createShot(project.scenes[0].id, 1, 5)
  return { ...shot, ...overrides }
}

describe('compilePrompt', () => {
  it('把场务数值写成可执行的英文指令，并保留 16:9/1280x720 交付规格', () => {
    const project = createProject()
    const shot = makeShot({ action: 'She leans on the railing and looks out to sea.' })
    shot.stage = {
      ...defaultStage(),
      focalLengthMm: 40,
      cameraDistanceM: 3.2,
      cameraHeightM: 1.5,
      cameraMove: 'push_in',
      apertureF: 2.8,
      dof: 'shallow',
      keyAzimuthDeg: -55,
      keyElevationDeg: 22,
      keyColorK: 4200,
      durationSec: 5,
    }
    const result = compilePrompt(project, shot, shot.stage)
    expect(result.text).toContain('40mm')
    expect(result.text).toContain('f/2.8')
    expect(result.text).toContain('55° camera-left')
    expect(result.text).toContain('4200K')
    expect(result.text).toContain('1280x720')
    expect(result.text).toContain('16:9')
    expect(result.blocks.map(block => block.id)).toContain('delivery')
  })

  it('无口型要求写进禁止项，而不是编造对白', () => {
    const project = createProject()
    const shot = makeShot({ dialogue: 'No dialogue, no mouth movement.' })
    const result = compilePrompt(project, shot, shot.stage)
    expect(result.text.toLowerCase()).toContain('no lip movement')
    expect(result.text.toLowerCase()).not.toContain('dialogue (verbal only)')
  })

  it('后期项不进生成指令，只进禁止项说明，并给出警告', () => {
    const project = createProject()
    const shot = makeShot({ postOnly: ['4K detail', 'film grain'] })
    const result = compilePrompt(project, shot, shot.stage)
    expect(result.text).toContain('post-production only')
    expect(result.text).toContain('4K detail')
    expect(result.warnings.join(' ')).toContain('后期补')
  })

  it('超过 10s 给出时长不可信提醒', () => {
    const project = createProject()
    const shot = makeShot()
    const result = compilePrompt(project, shot, { ...shot.stage, durationSec: 15 })
    expect(result.warnings.join(' ')).toContain('上游按平台默认时长出片')
  })
})

describe('normalizeProject', () => {
  // 实测落盘项目 st_df4c53a5d6 / sh_p1 的 stage 只有 7 个字段；旧实现直接把它
  // 交给 compilePrompt，读 stage.blocking.length 时抛 TypeError，整个 /studio 落进错误边界。
  const partialStage = {
    cameraHeightM: 1.6,
    cameraDistanceM: 2.4,
    cameraPitchDeg: 0,
    cameraYawDeg: 0,
    cameraMove: 'static',
    focalLengthMm: 35,
    dof: 'medium',
  }

  it('补齐历史项目缺失的场务字段，compilePrompt 不再抛错', () => {
    const raw = {
      id: 'st_partial',
      title: '旧项目',
      revision: 7,
      scenes: [{ id: 'sc_1', shotIds: ['sh_1'] }],
      shots: [{ id: 'sh_1', index: 1, action: '她靠着栏杆看海。', stage: partialStage }],
    }
    const project = normalizeProject(raw)
    const shot = project.shots[0]
    expect(Array.isArray(shot.stage.blocking)).toBe(true)
    expect(shot.stage.blocking).toEqual([])
    expect(shot.stage.apertureF).toBe(defaultStage().apertureF)
    expect(shot.stage.practicalLights).toEqual([])
    expect(() => compilePrompt(project, shot, shot.stage)).not.toThrow()
    expect(compilePrompt(project, shot, shot.stage).text).toContain('35mm')
    expect(project.revision).toBe(7)
  })

  it('枚举越界回落默认值，数值夹到面板量程', () => {
    const project = normalizeProject({
      shots: [
        {
          id: 'sh_1',
          stage: { ...partialStage, cameraMove: 'teleport', dof: 'ultra', focalLengthMm: 9999, apertureF: -1 },
        },
      ],
    })
    const stage = project.shots[0].stage
    expect(stage.cameraMove).toBe('static')
    expect(stage.dof).toBe('medium')
    expect(stage.focalLengthMm).toBeLessThanOrEqual(200)
    expect(stage.apertureF).toBeGreaterThan(0)
  })

  it('blocking distanceM 同量程纪律：越界夹值、缺省回落、合法值保留', () => {
    const project = normalizeProject({
      shots: [
        {
          id: 'sh_1',
          stage: {
            ...partialStage,
            blocking: [
              { actor: 'a', distanceM: 99 },
              { actor: 'b', distanceM: -3 },
              { actor: 'c' },
              { actor: 'd', distanceM: 1.2 },
            ],
          },
        },
      ],
    })
    expect(project.shots[0].stage.blocking.map(item => item.distanceM)).toEqual([12, 0.1, 1.5, 1.2])
  })

  it('缺数组时给出可渲染的空结构，并保留后端附带的未知字段', () => {
    const project = normalizeProject({ id: 'st_x', spec: { shots: [] }, canvas: null, workflow: {} })
    expect(project.shots).toEqual([])
    expect(project.assets).toEqual([])
    expect(project.jobs).toEqual([])
    expect(project.canvas).toEqual({ nodes: [], viewport: { x: 0, y: 0, zoom: 1 } })
    expect(project.workflow.edges).toEqual([])
    expect((project as unknown as { spec: unknown }).spec).toEqual({ shots: [] })
  })

  it('preserves every supported workflow node kind when reloading persisted projects', () => {
    const kinds = ['script', 'shot', 'prompt', 'continuity', 'sound', 'generate', 'asset', 'review', 'canvas']
    const project = normalizeProject({
      id: 'st_x',
      workflow: { nodes: kinds.map(kind => ({ id: kind, kind, shotId: 'sh_1' })), edges: [] },
    })

    expect(project.workflow.nodes.map(node => node.kind)).toEqual(kinds)
  })

  it('提示词版本缺 compiledAt 时不再让模板崩溃', () => {
    const project = normalizeProject({
      shots: [{ id: 'sh_1', promptVersions: [{ id: 'pv_1', text: 'wide shot', params: partialStage }] }],
    })
    expect(project.shots[0].promptVersions[0].compiledAt).toBe('')
    expect(project.shots[0].promptVersions[0].params.blocking).toEqual([])
  })

  it('保留 assembly 资产来源和 interrupted 任务终态', () => {
    const project = normalizeProject({
      assets: [{ id: 'as_1', kind: 'video', origin: 'assembly' }],
      jobs: [{ id: 'jb_1', shotId: 'sh_1', status: 'interrupted', errorCode: 'JOB_INTERRUPTED' }],
    })
    expect(project.assets[0].origin).toBe('assembly')
    expect(project.jobs[0].status).toBe('interrupted')
    expect(project.jobs[0].errorCode).toBe('JOB_INTERRUPTED')
  })
})

describe('applyStageToShotPlan', () => {
  it('把面板改动回写到规格 shot_plan 的锁契约字段', () => {
    const shot = makeShot({
      plan: {
        locks: {
          S: {
            lens: { lens_mm: 40, dof: 'shallow' },
            camera_move: { kind: 'dolly', amplitude: 0.6, speed: 0.12 },
            duration_s: 5,
            fps: 24,
            aspect: '16:9',
            angle: 'eye',
            subject_placement: { x: 0.7, y: 0.55 },
          },
        },
      },
    })
    shot.stage = {
      ...shot.stage,
      focalLengthMm: 85,
      apertureF: 1.4,
      dof: 'shallow',
      cameraMove: 'static',
      moveIntensity: 0,
      durationSec: 3,
      cameraHeightM: 0.9,
      blocking: [{ actor: 'lead', position: 'left_third', facing: 'toward', distanceM: 0.9 }],
    }
    const plan = applyStageToShotPlan(shot) as any
    const s = plan.locks.S
    expect(s.lens.lens_mm).toBe(85)
    expect(s.camera_move.kind).toBe('static')
    expect(s.camera_move.amplitude).toBe(0)
    expect(s.duration_s).toBe(3)
    expect(s.angle).toBe('low')
    expect(s.subject_placement.x).toBe(0.3)
    // 未控制的字段不动
    expect(s.camera_move.speed).toBe(0.12)
  })

  it('没有 plan 的普通项目返回 undefined（不凭空造锁）', () => {
    expect(applyStageToShotPlan(makeShot())).toBeUndefined()
  })
})

describe('画布与版本', () => {
  it('镜头自动排布不覆盖已有坐标', () => {
    const project = createProject()
    const shot = project.shots[0]
    project.canvas.nodes = [
      { id: 'cn1', kind: 'shot', refId: shot.id, x: 500, y: 300, w: 240, h: 150 },
    ]
    const nodes = layoutShotNodes(project)
    expect(nodes[0].x).toBe(500)
  })

  it('activePrompt 取 active 版本，缺失时退回最后一版', () => {
    const shot = makeShot({
      promptVersions: [
        { id: 'pv1', version: 1, text: 'a', lang: 'en', params: defaultStage(), compiledAt: '' },
        { id: 'pv2', version: 2, text: 'b', lang: 'en', params: defaultStage(), compiledAt: '' },
      ],
      activePromptVersionId: 'pv1',
    })
    expect(activePrompt(shot)?.id).toBe('pv1')
    expect(activePrompt({ ...shot, activePromptVersionId: undefined })?.id).toBe('pv2')
  })
})
