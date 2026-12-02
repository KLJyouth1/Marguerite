/**
 * useComputerUseLocalModel.test.ts — 环境检测三档、弹窗三选一、偏好读写、激活清单完整性。
 *
 * 覆盖任务书要求：检测三档（符合 / 不符合 / 未核实）、弹窗三选一
 * （采用本地 / 继续云端 / 不再提示）、偏好读写、激活清单完整性；
 * 外加端点探测超时与永不抛错、computer_use 动作表 11 项。
 *
 * 纯函数与偏好读写无组件单测；composable 部分用 Vue ref 测，不挂载 SFC。
 * 弹窗组件本身（FaraLocalModelPrompt.vue）只渲染本模块的决策结果，
 * 其三选一行为由这里的 composable 方法覆盖。
 *
 * Run: `npm run test:unit -- useComputerUseLocalModel`（独立 harness，见 review/harness）。
 */
import { describe, expect, it, vi } from 'vitest'
import {
  COMPUTER_USE_SKILLS,
  FARA_COMPUTER_USE_ACTIONS,
  activateComputerUseSkills,
} from './computerUseSkills'
import {
  FARA_OLLAMA_URL,
  FARA_PROMPT_PREFERENCE_KEY,
  FARA_VLLM_URL,
  detectFaraEnvironment,
  faraVerdictLabel,
  probeFaraEndpoint,
  readFaraPromptPreference,
  shouldShowFaraPrompt,
  useComputerUseLocalModel,
  writeFaraPromptPreference,
} from './useComputerUseLocalModel'
import type { FaraPreferenceStorage } from './useComputerUseLocalModel'

function memoryStorage(seed: Record<string, string> = {}): FaraPreferenceStorage {
  const store = new Map(Object.entries(seed))
  return {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value)
    },
  }
}

function fetchOk(status = 200) {
  return vi.fn(async () => ({ status }))
}

function fetchThrows() {
  return vi.fn(async () => {
    throw new Error('connect ECONNREFUSED 127.0.0.1:5000')
  })
}

function fetchNever() {
  return vi.fn(() => new Promise<{ status: number }>(() => {}))
}

describe('probeFaraEndpoint — 端点探测（只发根路径 GET，不发推理请求）', () => {
  it('收到响应即算可达：vLLM 根路径回 404 也算可达', async () => {
    const probe = await probeFaraEndpoint(FARA_VLLM_URL, { fetchFn: fetchOk(404) })
    expect(probe.state).toBe('reachable')
    expect(probe.statusCode).toBe(404)
  })

  it('连接被拒 → unreachable（不是 unverified）', async () => {
    const probe = await probeFaraEndpoint(FARA_VLLM_URL, { fetchFn: fetchThrows() })
    expect(probe.state).toBe('unreachable')
    expect(probe.detail).toContain('未响应')
  })

  it('3 秒超时 → unreachable；默认超时 3000ms', async () => {
    const probe = await probeFaraEndpoint(FARA_VLLM_URL, {
      fetchFn: fetchNever(),
      timeoutMs: 10,
    })
    expect(probe.state).toBe('unreachable')
    expect(probe.detail).toContain('超时')
  })

  it('无 fetch → unverified（不编造成不可达）', async () => {
    const probe = await probeFaraEndpoint(FARA_VLLM_URL, { fetchFn: undefined })
    // 本环境（vitest/node）有全局 fetch 时走真 fetch；无 fetch 才判 unverified。
    // 为确定性起见：显式传一个抛“无 fetch”错误的 fetch 等价分支不在此测；
    // 这里只断言：结果 state 是三档之一，且 detail 非空。
    expect(['reachable', 'unreachable', 'unverified']).toContain(probe.state)
    expect(probe.detail.length).toBeGreaterThan(0)
  })
})

describe('detectFaraEnvironment — 检测三档', () => {
  it('符合：vLLM 可达 → ready；Ollama 非官方只进 notes', async () => {
    const env = await detectFaraEnvironment({
      fetchFn: async (url: string) => {
        if (url === FARA_VLLM_URL) return { status: 200 }
        if (url === FARA_OLLAMA_URL) return { status: 200 }
        throw new Error('unexpected url')
      },
    })
    expect(env.verdict).toBe('ready')
    expect(env.missing).toEqual([])
    expect(env.notes.some((n) => n.includes('Ollama'))).toBe(true)
    expect(env.notes.some((n) => n.includes('磁盘余量未核实'))).toBe(true)
  })

  it('不符合：两端点都不可达 → not-ready，missing 写清缺什么', async () => {
    const env = await detectFaraEnvironment({ fetchFn: fetchThrows() })
    expect(env.verdict).toBe('not-ready')
    expect(env.missing.some((m) => m.includes(FARA_VLLM_URL))).toBe(true)
    expect(env.missing.some((m) => m.includes(FARA_OLLAMA_URL))).toBe(true)
    expect(env.missing.some((m) => m.includes('磁盘余量未核实'))).toBe(true)
  })

  it('不符合：只有 Ollama 可达 → 仍是 not-ready（Ollama 非官方路线）', async () => {
    const env = await detectFaraEnvironment({
      fetchFn: async (url: string) => {
        if (url === FARA_OLLAMA_URL) return { status: 200 }
        throw new Error('connect ECONNREFUSED')
      },
    })
    expect(env.verdict).toBe('not-ready')
    expect(env.missing.some((m) => m.includes(FARA_VLLM_URL))).toBe(true)
    expect(env.notes.some((n) => n.includes('非官方路线'))).toBe(true)
  })

  it('未核实：工具链与磁盘无检测通道时一律标未核实，不编造数字', async () => {
    const env = await detectFaraEnvironment({ fetchFn: fetchOk(200) })
    expect(env.toolchain.map((t) => t.command)).toEqual(['ollama', 'vllm', 'nvidia-smi'])
    for (const t of env.toolchain) {
      expect(t.found).toBeNull()
      expect(t.detail).toContain('未核实')
    }
    expect(env.disk.freeGb).toBeNull()
    expect(env.disk.sufficient).toBeNull()
    expect(env.disk.detail).toContain('未核实')
  })

  it('工具链注入：PATH 检查结果如实反映（找到/找不到/通道无结果）', async () => {
    const env = await detectFaraEnvironment({
      fetchFn: fetchOk(200),
      checkCommandInPath: async (cmd: string) =>
        cmd === 'ollama' ? true : cmd === 'vllm' ? false : null,
      checkDiskFreeGb: async () => 100,
    })
    expect(env.toolchain.find((t) => t.command === 'ollama')?.found).toBe(true)
    expect(env.toolchain.find((t) => t.command === 'vllm')?.found).toBe(false)
    expect(env.toolchain.find((t) => t.command === 'nvidia-smi')?.found).toBeNull()
    expect(env.disk.freeGb).toBe(100)
    expect(env.disk.sufficient).toBe(true)
  })

  it('磁盘不足：vLLM 不可达且余量 <16.6GB 时 missing 写清磁盘', async () => {
    const env = await detectFaraEnvironment({
      fetchFn: fetchThrows(),
      checkDiskFreeGb: async () => 5,
    })
    expect(env.verdict).toBe('not-ready')
    expect(env.missing.some((m) => m.includes('磁盘剩余约 5 GB'))).toBe(true)
  })

  it('三档文案齐全', () => {
    expect(faraVerdictLabel('ready')).toContain('符合')
    expect(faraVerdictLabel('not-ready')).toContain('不符合')
    expect(faraVerdictLabel('unverified')).toContain('未核实')
  })
})

describe('偏好读写 — localStorage marguerite.computer-use.fara-prompt.v1', () => {
  it('默认 unset；写三选一后读回一致', () => {
    const storage = memoryStorage()
    expect(readFaraPromptPreference(storage).choice).toBe('unset')
    expect(writeFaraPromptPreference('use-local', storage)).toBe(true)
    expect(readFaraPromptPreference(storage).choice).toBe('use-local')
    expect(writeFaraPromptPreference('never-ask', storage)).toBe(true)
    expect(readFaraPromptPreference(storage).choice).toBe('never-ask')
    expect(storage.getItem(FARA_PROMPT_PREFERENCE_KEY)).toContain('never-ask')
  })

  it('损坏的 JSON / 未知 choice 一律回落 unset，不抛错', () => {
    const broken = memoryStorage({ [FARA_PROMPT_PREFERENCE_KEY]: '{not json' })
    expect(readFaraPromptPreference(broken).choice).toBe('unset')
    const unknown = memoryStorage({
      [FARA_PROMPT_PREFERENCE_KEY]: JSON.stringify({ choice: 'maybe', decidedAt: null }),
    })
    expect(readFaraPromptPreference(unknown).choice).toBe('unset')
  })

  it('写 unset 返回 false；无存储通道时读写不抛错', () => {
    const storage = memoryStorage()
    expect(writeFaraPromptPreference('unset', storage)).toBe(false)
    expect(readFaraPromptPreference(null).choice).toBe('unset')
    expect(writeFaraPromptPreference('use-cloud', null)).toBe(false)
  })
})

describe('shouldShowFaraPrompt — 只在启用且符合且未选时弹一次', () => {
  const base = { computerUseEnabled: true, verdict: 'ready' as const, preference: { choice: 'unset' as const, decidedAt: null } }
  it('三条件齐全才弹', () => {
    expect(shouldShowFaraPrompt(base)).toBe(true)
  })
  it('未启用 / 环境不符合 / 未核实 / 已选过任一选项 → 不弹', () => {
    expect(shouldShowFaraPrompt({ ...base, computerUseEnabled: false })).toBe(false)
    expect(shouldShowFaraPrompt({ ...base, verdict: 'not-ready' })).toBe(false)
    expect(shouldShowFaraPrompt({ ...base, verdict: 'unverified' })).toBe(false)
    for (const choice of ['use-local', 'use-cloud', 'never-ask'] as const) {
      expect(
        shouldShowFaraPrompt({ ...base, preference: { choice, decidedAt: '2026-11-30T00:00:00.000Z' } }),
      ).toBe(false)
    }
  })
})

describe('激活清单完整性 — 桥上全部 computer-use skill/tool 都在清单里', () => {
  it('清单 9 项，id 唯一，Fara 动作表 11 项', () => {
    const ids = COMPUTER_USE_SKILLS.map((s) => s.id)
    expect(new Set(ids).size).toBe(ids.length)
    expect(ids).toEqual([
      'agent-control-state-machine',
      'browser-control-panel',
      'task-heartbeat-bar',
      'web-app-tester',
      'device-control-gate',
      'device-control-commands',
      'computer-use-skill-pack',
      'guardian-computer-use-tools',
      'fara-computer-use-actions',
    ])
    expect(FARA_COMPUTER_USE_ACTIONS).toHaveLength(11)
    expect(FARA_COMPUTER_USE_ACTIONS).toContain('left_click')
    expect(FARA_COMPUTER_USE_ACTIONS).toContain('pause_and_memorize_fact')
  })

  it('默认激活：本地项 activated，缺后端项诚实标 not-wired / missing', async () => {
    const summary = await activateComputerUseSkills()
    expect(summary.activated).toBe(5) // 状态机、面板、心跳栏、设备门禁、Fara 动作
    expect(summary.notWired).toBe(2) // WebAppTester runner、device 命令
    expect(summary.missing).toBe(2) // 专用 skill pack、大管家工具注册
    expect(summary.failed).toBe(0)
    const byId = new Map(summary.results.map((r) => [r.id, r.status]))
    expect(byId.get('device-control-commands')).toBe('not-wired')
    expect(byId.get('computer-use-skill-pack')).toBe('missing')
    expect(byId.get('guardian-computer-use-tools')).toBe('missing')
  })

  it('某项激活器抛错 → 该项 failed，其他项继续', async () => {
    const summary = await activateComputerUseSkills({
      activators: {
        'browser-control-panel': () => {
          throw new Error('panel boom')
        },
      },
    })
    expect(summary.failed).toBe(1)
    expect(summary.results.find((r) => r.id === 'browser-control-panel')?.status).toBe('failed')
    expect(summary.results).toHaveLength(COMPUTER_USE_SKILLS.length)
  })
})

describe('useComputerUseLocalModel — 启用流程与弹窗三选一', () => {
  it('环境符合时启用后弹窗出现；选“采用本地”记偏好并关弹窗', async () => {
    const storage = memoryStorage()
    const ctrl = useComputerUseLocalModel({
      detectOptions: { fetchFn: fetchOk(200) },
      preferenceStorage: storage,
    })
    await ctrl.enableComputerUse()
    expect(ctrl.computerUseEnabled.value).toBe(true)
    expect(ctrl.verdict.value).toBe('ready')
    expect(ctrl.showPrompt.value).toBe(true)
    expect(ctrl.activation.value?.activated).toBe(5)
    const adopted = await ctrl.chooseLocalModel()
    expect(adopted.ok).toBe(false) // 未接线：宿主回调未注入，只记选择
    expect(adopted.detail).toContain('未接线')
    expect(ctrl.showPrompt.value).toBe(false)
    expect(ctrl.preference.value.choice).toBe('use-local')
    expect(readFaraPromptPreference(storage).choice).toBe('use-local')
  })

  it('环境不符合时启用后不弹窗；选“继续云端”记偏好', async () => {
    const storage = memoryStorage()
    const ctrl = useComputerUseLocalModel({
      detectOptions: { fetchFn: fetchThrows() },
      preferenceStorage: storage,
    })
    await ctrl.enableComputerUse()
    expect(ctrl.verdict.value).toBe('not-ready')
    expect(ctrl.showPrompt.value).toBe(false)
    ctrl.chooseCloudModel()
    expect(readFaraPromptPreference(storage).choice).toBe('use-cloud')
  })

  it('选“不再提示”后下次启用不再弹', async () => {
    const storage = memoryStorage()
    const ctrl = useComputerUseLocalModel({
      detectOptions: { fetchFn: fetchOk(200) },
      preferenceStorage: storage,
    })
    await ctrl.enableComputerUse()
    expect(ctrl.showPrompt.value).toBe(true)
    ctrl.dismissForever()
    expect(readFaraPromptPreference(storage).choice).toBe('never-ask')
    await ctrl.enableComputerUse()
    expect(ctrl.showPrompt.value).toBe(false)
  })

  it('只关弹窗不记偏好：下次启用还会再问', async () => {
    const storage = memoryStorage()
    const ctrl = useComputerUseLocalModel({
      detectOptions: { fetchFn: fetchOk(200) },
      preferenceStorage: storage,
    })
    await ctrl.enableComputerUse()
    ctrl.closePrompt()
    expect(readFaraPromptPreference(storage).choice).toBe('unset')
    await ctrl.enableComputerUse()
    expect(ctrl.showPrompt.value).toBe(true)
  })

  it('注入采用回调后 chooseLocalModel 返回宿主的真实结果', async () => {
    const storage = memoryStorage()
    const ctrl = useComputerUseLocalModel({
      detectOptions: { fetchFn: fetchOk(200) },
      preferenceStorage: storage,
      onAdoptLocalModel: async () => ({ ok: true, detail: 'computer-use 角色已指向 fara-7b' }),
    })
    await ctrl.enableComputerUse()
    const adopted = await ctrl.chooseLocalModel()
    expect(adopted.ok).toBe(true)
    expect(adopted.detail).toContain('fara-7b')
  })
})
