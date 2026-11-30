/**
 * useVideoGeneration.test.ts — 真实生成链路的 composable 测试。
 *
 * 测的是「事件 → 选包 → run() → markNodeReady/markNodeFailed + 横幅」这条
 * 链路本身，不测任何真实模型：runner 全部注入假实现。
 *
 * 关键诚实断言（绝不能放水）：
 * - PACK_NOT_WIRED / PACK_RPC_PENDING → failed + 横幅，不 ready；
 * - ok 但 files 为空 → failed（NO_FILES），不 ready；
 * - script/audio/edit → 不调 run，直接 NO_EXECUTOR；
 * - 空提示词 → 不调 run。
 *
 * 运行（仓库完整检出）：npm run test:unit -- src/components/marguerite/useVideoGeneration.test.ts
 * 本地独立 harness 见 ../../TEST-REPORT.md（staging 目录根部）。
 */
import { describe, expect, it } from 'vitest'
import { useVideoGeneration, type PacksRunner, type VideoCanvasHandle } from './useVideoGeneration'
import type { PackRunResult } from '../../capabilities/packs/store'

function okResult(files: Array<{ name: string }>): PackRunResult {
  return {
    ok: true,
    packId: 'image-design',
    action: 'design',
    files: files.map((f) => ({ name: f.name, path: `/tmp/${f.name}`, bytes: 1234 })),
    preview: { kind: 'none' },
  }
}

function failResult(code: string, error?: string): PackRunResult {
  return {
    ok: false,
    code,
    packId: 'image-design',
    action: 'design',
    files: [],
    preview: { kind: 'none' },
    error,
  }
}

function makeCanvas(): VideoCanvasHandle & {
  readyCalls: Array<{ id: string; assets: string[] }>
  failedIds: string[]
  generatingIds: string[]
} {
  const canvas = {
    nodes: [
      { id: 'shot-1', kind: 'shot' as const, prompt: 'Wide shot, slow push-in.', status: 'draft' },
      { id: 'script-1', kind: 'script' as const, prompt: 'Opening scene.', status: 'draft' },
      { id: 'audio-1', kind: 'audio' as const, prompt: 'Soft piano.', status: 'draft' },
    ],
    character: { locked: true, turnarounds: { front: 'front-ref', side: null, back: null } },
    readyCalls: [] as Array<{ id: string; assets: string[] }>,
    failedIds: [] as string[],
    generatingIds: [] as string[],
    markNodeGenerating(id: string) {
      this.generatingIds.push(id)
    },
    markNodeReady(id: string, assets: string[]) {
      this.readyCalls.push({ id, assets })
    },
    markNodeFailed(id: string) {
      this.failedIds.push(id)
    },
  }
  return canvas
}

function makeRunner(runImpl: () => Promise<PackRunResult>): PacksRunner & {
  selectPackCalls: Array<{ packId: string; sessionKey?: string }>
  setParamCalls: Array<{ key: string; value: string | number }>
  runCalls: number
} {
  const runner = {
    selectPackCalls: [] as Array<{ packId: string; sessionKey?: string }>,
    setParamCalls: [] as Array<{ key: string; value: string | number }>,
    runCalls: 0,
    selectPack(packId: string, sessionKey?: string) {
      this.selectPackCalls.push({ packId, sessionKey })
    },
    setParam(key: string, value: string | number) {
      this.setParamCalls.push({ key, value })
    },
    async run() {
      this.runCalls += 1
      return runImpl()
    },
  }
  return runner
}

function setup(runImpl: () => Promise<PackRunResult>) {
  const canvas = makeCanvas()
  const runner = makeRunner(runImpl)
  const gen = useVideoGeneration({ canvas: () => canvas, runner: () => runner })
  return { canvas, runner, gen }
}

describe('useVideoGeneration — 成功路径（runner 返回真实文件）', () => {
  it('shot 节点：ok + files → markNodeReady（文件名作 assets），无横幅，doll 应为 done', async () => {
    const { canvas, runner, gen } = setup(async () => okResult([{ name: 'shot-1.png' }]))
    const outcome = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(outcome).toBe('ready')
    expect(canvas.readyCalls).toEqual([{ id: 'shot-1', assets: ['shot-1.png'] }])
    expect(canvas.failedIds).toEqual([])
    expect(gen.notice.value).toBeNull()
    expect(runner.selectPackCalls).toEqual([{ packId: 'image-design', sessionKey: '' }])
    expect(runner.setParamCalls).toContainEqual({ key: 'size', value: '1024x1024' })
  })

  it('节点 id 随参数进后端（nodeId）：runner 侧用它给产物文件命名', async () => {
    const { runner, gen } = setup(async () => okResult([{ name: 'shot-1.png' }]))
    await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(runner.setParamCalls).toContainEqual({ key: 'nodeId', value: 'shot-1' })
    // 顺序：prompt / size / nodeId 都在 run() 之前设定。
    const keys = runner.setParamCalls.map((c) => c.key)
    expect(keys).toEqual(['prompt', 'size', 'nodeId'])
  })

  it('提示词会追加角色一致性后缀（角色卡 front 有值且已锁定）', async () => {
    const { runner, gen } = setup(async () => okResult([{ name: 'shot-1.png' }]))
    await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    const promptCall = runner.setParamCalls.find((c) => c.key === 'prompt')
    expect(promptCall).toBeDefined()
    expect(String(promptCall?.value)).toContain('Wide shot.')
    expect(String(promptCall?.value)).toContain('角色一致：front=front-ref；已锁定')
  })

  it('regenerateNode 从 canvas 当前节点读提示词与类型再走同一链路', async () => {
    const { canvas, runner, gen } = setup(async () => okResult([{ name: 'shot-1-v2.png' }]))
    const outcome = await gen.regenerateNode('shot-1')
    expect(outcome).toBe('ready')
    expect(canvas.readyCalls).toEqual([{ id: 'shot-1', assets: ['shot-1-v2.png'] }])
    const promptCall = runner.setParamCalls.find((c) => c.key === 'prompt')
    expect(String(promptCall?.value)).toContain('Wide shot, slow push-in.')
  })

  it('regenerateNode 找不到节点时直接 ignored，不调 run', async () => {
    const { runner, gen } = setup(async () => okResult([{ name: 'x.png' }]))
    expect(await gen.regenerateNode('no-such-node')).toBe('ignored')
    expect(runner.runCalls).toBe(0)
  })
})

describe('useVideoGeneration — 后端未就绪（诚实失败）', () => {
  it('PACK_NOT_WIRED：节点 failed，横幅写清缺 provider 路由与 image 分支，绝不 ready', async () => {
    const { canvas, gen } = setup(async () => failResult('PACK_NOT_WIRED', 'PACK_NOT_WIRED'))
    const outcome = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(outcome).toBe('failed')
    expect(canvas.failedIds).toEqual(['shot-1'])
    expect(canvas.readyCalls).toEqual([])
    expect(gen.notice.value?.code).toBe('PACK_NOT_WIRED')
    expect(gen.notice.value?.message).toContain('生成服务未就绪')
    expect(gen.notice.value?.message).toContain('未生成任何图片')
  })

  it('PACK_RPC_PENDING：节点 failed，横幅写清 packs.execute 内核 RPC 未接入', async () => {
    const { canvas, gen } = setup(async () => failResult('PACK_RPC_PENDING', 'rpc method not found'))
    const outcome = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(outcome).toBe('failed')
    expect(canvas.failedIds).toEqual(['shot-1'])
    expect(gen.notice.value?.code).toBe('PACK_RPC_PENDING')
    expect(gen.notice.value?.message).toContain('packs.execute 内核 RPC 尚未接入')
  })

  it('ok 但 files 为空：按失败处理（NO_FILES），不标 ready', async () => {
    const { canvas, gen } = setup(async () => okResult([]))
    const outcome = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(outcome).toBe('failed')
    expect(canvas.failedIds).toEqual(['shot-1'])
    expect(canvas.readyCalls).toEqual([])
    expect(gen.notice.value?.code).toBe('NO_FILES')
  })

  it('runner 抛异常：节点 failed，横幅为 RUN_THREW，不吞错', async () => {
    const { canvas, gen } = setup(async () => {
      throw new Error('network down')
    })
    const outcome = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(outcome).toBe('failed')
    expect(canvas.failedIds).toEqual(['shot-1'])
    expect(gen.notice.value?.code).toBe('RUN_THREW')
    expect(gen.notice.value?.message).toContain('network down')
  })

  it('dismissNotice 清掉横幅（节点仍保持 failed，不复活）', async () => {
    const { canvas, gen } = setup(async () => failResult('PACK_NOT_WIRED'))
    await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(gen.notice.value).not.toBeNull()
    gen.dismissNotice()
    expect(gen.notice.value).toBeNull()
    expect(canvas.failedIds).toEqual(['shot-1'])
  })
})

describe('useVideoGeneration — 不发调用的分支', () => {
  it('script 节点：无执行器，不调 run，直接 NO_EXECUTOR 失败', async () => {
    const { canvas, runner, gen } = setup(async () => okResult([{ name: 'x.png' }]))
    const outcome = await gen.requestGeneration({ nodeId: 'script-1', kind: 'script', prompt: 'Opening.' })
    expect(outcome).toBe('no-executor')
    expect(runner.runCalls).toBe(0)
    expect(canvas.failedIds).toEqual(['script-1'])
    expect(gen.notice.value?.code).toBe('NO_EXECUTOR')
  })

  it('audio 节点：同样 NO_EXECUTOR，不借图像包冒充音频生成', async () => {
    const { runner, gen } = setup(async () => okResult([{ name: 'x.png' }]))
    const outcome = await gen.requestGeneration({ nodeId: 'audio-1', kind: 'audio', prompt: 'Soft piano.' })
    expect(outcome).toBe('no-executor')
    expect(runner.runCalls).toBe(0)
  })

  it('空提示词：不调 run，EMPTY_PROMPT 失败', async () => {
    const { canvas, runner, gen } = setup(async () => okResult([{ name: 'x.png' }]))
    const outcome = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: '   ' })
    expect(outcome).toBe('failed')
    expect(runner.runCalls).toBe(0)
    expect(canvas.failedIds).toEqual(['shot-1'])
    expect(gen.notice.value?.code).toBe('EMPTY_PROMPT')
  })

  it('canvas 为空（已切走视频模式）：直接 ignored，不抛错', async () => {
    const runner = makeRunner(async () => okResult([{ name: 'x.png' }]))
    const gen = useVideoGeneration({ canvas: () => null, runner: () => runner })
    expect(await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'x' })).toBe('ignored')
    expect(runner.runCalls).toBe(0)
  })

  it('同一节点在途时重复请求被忽略，只调一次 run；完成后可再次生成', async () => {
    let release!: (value: PackRunResult) => void
    const deferred = new Promise<PackRunResult>((resolve) => {
      release = resolve
    })
    const { canvas, runner, gen } = setup(() => deferred)
    const first = gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(gen.isGenerating('shot-1')).toBe(true)
    const second = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(second).toBe('ignored')
    expect(runner.runCalls).toBe(1)
    release(okResult([{ name: 'shot-1.png' }]))
    expect(await first).toBe('ready')
    expect(gen.isGenerating('shot-1')).toBe(false)
    expect(canvas.readyCalls).toHaveLength(1)
    // 完成后再次请求应正常发出
    const third = await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    expect(third).toBe('ready')
    expect(runner.runCalls).toBe(2)
  })

  it('每次生成开始都先调 markNodeGenerating（含重生成路径）', async () => {
    const { canvas, gen } = setup(async () => okResult([{ name: 'shot-1.png' }]))
    await gen.requestGeneration({ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
    await gen.regenerateNode('shot-1')
    expect(canvas.generatingIds).toEqual(['shot-1', 'shot-1'])
  })
})
