/**
 * useToolchainProbe.test.ts — 探测接线的映射与失败语义。
 *
 * 锁定的诚实规则：
 * - 成功映射：四种后端状态（detected / missing / partial / unsupported）
 *   原样进卡片，version 与 checks 一并带入；探测结果里没有的目标保持原样；
 * - 失败（invoke 抛错 / 超时 / 返回体非法 / 未知 state）一律落到
 *   `unchecked`，绝不写成 missing，更不写成 detected；
 * - 后端 checks 为空时合并保留前端既有清单。
 *
 * Run from the webui: `npm run test:unit -- useToolchainProbe`
 */
import { describe, expect, it } from 'vitest'
import {
  applyProbeToTargets,
  mapProbeResult,
  probeToolchains,
} from './useToolchainProbe'
import type {
  ProbeTargetView,
  ToolchainProbeResult,
} from './useToolchainProbe'

function successFixture(): ToolchainProbeResult {
  return {
    probedAt: '2026-11-30T00:53:20Z',
    targets: [
      {
        id: 'android',
        state: 'detected',
        detail: 'Gradle 8.5 found on PATH; emulator not on PATH.',
        version: '8.5',
        checks: [
          { label: 'Gradle installed', done: true },
          { label: 'Android SDK directory present', done: false },
          { label: 'Emulator AVD configured', done: false },
        ],
      },
      {
        id: 'wechat',
        state: 'partial',
        detail:
          'WeChat DevTools found at candidate path C:\\Program Files (x86)\\Tencent\\微信web开发者工具 (candidate path, not yet verified on Windows — treat as unconfirmed).',
        checks: [
          { label: 'WeChat DevTools directory found', done: true },
          { label: 'DevTools CLI executable present', done: true },
        ],
      },
      {
        id: 'ios',
        state: 'unsupported',
        detail:
          'iOS Simulator is only available on macOS (unsupported on this platform, not missing).',
        checks: [{ label: 'Simulator runtime available', done: false }],
      },
      {
        id: 'web',
        state: 'missing',
        detail: 'node and npm were not found on PATH.',
        checks: [
          { label: 'Node available', done: false },
          { label: 'npm available', done: false },
          { label: 'Tauri desktop shell', done: true },
        ],
      },
    ],
  }
}

function defaultViews(): ProbeTargetView[] {
  return (['android', 'wechat', 'ios', 'web'] as const).map((id) => ({
    id,
    label: id,
    subtitle: '',
    toolchain: 'unchecked' as const,
    toolchainDetail: `Not checked — ${id} is unknown, not missing.`,
    checklist: [{ label: 'Default check', done: false }],
    lastBuild: null,
    lastRun: null,
  }))
}

describe('mapProbeResult — success mapping', () => {
  it('maps all four backend states, versions and checks through', () => {
    const outcome = mapProbeResult(successFixture())
    expect(outcome.ok).toBe(true)
    expect(outcome.reason).toBeNull()
    expect(outcome.result.probedAt).toBe('2026-11-30T00:53:20Z')
    const byId = new Map(outcome.result.targets.map((t) => [t.id, t]))
    expect(byId.get('android')?.state).toBe('detected')
    expect(byId.get('android')?.version).toBe('8.5')
    expect(byId.get('wechat')?.state).toBe('partial')
    expect(byId.get('ios')?.state).toBe('unsupported')
    expect(byId.get('web')?.state).toBe('missing')
    expect(byId.get('web')?.checks).toHaveLength(3)
  })

  it('coerces an unknown state to unchecked, never to missing or detected', () => {
    const raw = {
      probedAt: '2026-11-30T00:53:20Z',
      targets: [
        {
          id: 'web',
          state: 'definitely-installed',
          detail: 'Gradle 8.5 found on PATH.',
          checks: [],
        },
      ],
    }
    const outcome = mapProbeResult(raw)
    expect(outcome.ok).toBe(true)
    expect(outcome.result.targets).toHaveLength(1)
    expect(outcome.result.targets[0]?.state).toBe('unchecked')
    expect(outcome.result.targets[0]?.detail).toContain('unknown state')
    expect(outcome.result.targets[0]?.detail).not.toContain('Gradle 8.5 found')
  })

  it('rejects malformed payloads as failed with an all-unchecked result', () => {
    for (const bad of [null, undefined, {}, { probedAt: 'x' }, { targets: [] }, { probedAt: 'x', targets: 'nope' }, { probedAt: 'x', targets: [{ id: 'nope' }] }]) {
      const outcome = mapProbeResult(bad)
      expect(outcome.ok).toBe(false)
      expect(outcome.reason).toBeTruthy()
      expect(outcome.result.targets).toHaveLength(4)
      for (const t of outcome.result.targets) {
        expect(t.state).toBe('unchecked')
      }
    }
  })
})

describe('probeToolchains — failure semantics', () => {
  it('invoke rejection stays unchecked and carries the reason', async () => {
    const outcome = await probeToolchains({
      invoke: () => Promise.reject(new Error('window.__TAURI_INTERNALS__ is not defined')),
    })
    expect(outcome.ok).toBe(false)
    expect(outcome.reason).toContain('__TAURI_INTERNALS__')
    for (const t of outcome.result.targets) {
      expect(t.state).toBe('unchecked')
      expect(t.detail).toContain('did not complete')
    }
  })

  it('a never-resolving invoke times out as unchecked, not missing', async () => {
    const outcome = await probeToolchains({
      invoke: () => new Promise(() => {}),
      timeoutMs: 25,
    })
    expect(outcome.ok).toBe(false)
    expect(outcome.reason).toContain('timed out')
    for (const t of outcome.result.targets) {
      expect(t.state).toBe('unchecked')
    }
  })

  it('calls exactly the toolchain_probe command', async () => {
    const seen: string[] = []
    await probeToolchains({
      invoke: (command) => {
        seen.push(command)
        return Promise.resolve(successFixture())
      },
    })
    expect(seen).toEqual(['toolchain_probe'])
  })
})

describe('applyProbeToTargets — merge', () => {
  it('merges probed targets by id and leaves absent ids untouched', () => {
    const partial: ToolchainProbeResult = {
      probedAt: '2026-11-30T00:53:20Z',
      targets: [
        {
          id: 'android',
          state: 'detected',
          detail: 'Gradle 8.5 found on PATH.',
          version: '8.5',
          checks: [{ label: 'Gradle installed', done: true }],
        },
      ],
    }
    const merged = applyProbeToTargets(defaultViews(), partial)
    const android = merged.find((t) => t.id === 'android')
    expect(android?.toolchain).toBe('detected')
    expect(android?.toolchainDetail).toBe('Gradle 8.5 found on PATH.')
    expect(android?.checklist).toEqual([{ label: 'Gradle installed', done: true }])
    // Labels/subtitles/lastBuild/lastRun are untouched by the probe.
    expect(android?.label).toBe('android')
    expect(android?.lastBuild).toBeNull()
    const web = merged.find((t) => t.id === 'web')
    expect(web?.toolchain).toBe('unchecked')
    expect(web?.checklist).toEqual([{ label: 'Default check', done: false }])
  })

  it('keeps the frontend checklist when the backend returns no checks', () => {
    const result: ToolchainProbeResult = {
      probedAt: '2026-11-30T00:53:20Z',
      targets: [
        {
          id: 'ios',
          state: 'unchecked',
          detail: 'Probe did not complete: timed out (unknown, not missing).',
          checks: [],
        },
      ],
    }
    const merged = applyProbeToTargets(defaultViews(), result)
    const ios = merged.find((t) => t.id === 'ios')
    expect(ios?.toolchain).toBe('unchecked')
    expect(ios?.toolchainDetail).toContain('did not complete')
    expect(ios?.checklist).toEqual([{ label: 'Default check', done: false }])
  })
})
