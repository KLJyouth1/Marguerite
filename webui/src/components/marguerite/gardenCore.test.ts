/**
 * gardenCore.test.ts — 技能花圃核心纯逻辑测试（L1 扫描 + 本地存储 + 方舟挂接）。
 *
 * Run in the webui with:
 *   npm run test:unit -- src/components/marguerite/gardenCore.test.ts
 *
 * 覆盖闭环设计 §4.1 / §4.2 / §4.4 的硬规则：
 *   - 合法 manifest 通过；缺字段拒绝；含密钥拒绝；权限理由含糊拒绝；
 *     未声明的外部调用拒绝；已声明的通过。
 *   - 更新版本号不递增直接拒；递增 + 扫描通过后可用时间 = 提交 + 12 小时。
 *   - 24 条种子全部可追溯来源，且 manifest 实际跑 L1 全部通过；
 *     信任分全部为 60（L1 +40、来源 +20，人工 Verified 与方舟验收背书为 0）。
 *   - 评价只允许安装后打分；L1 未通过的提交不进人工队列。
 */
import { describe, expect, it } from 'vitest'
import {
  GARDEN_UPDATE_DELAY_MS,
  rescanGardenUpdate,
  scanGardenManifest,
} from './gardenL1Scan'
import { GARDEN_SEEDS } from './gardenSeeds'
import { computeTrustScore, seedToManifest } from './gardenTypes'
import {
  attachGardenSkillToArk,
  buildArkLogLine,
} from './gardenArkLink'
import {
  installSeed,
  isInstalled,
  loadReviewQueue,
  saveReview,
  submitToReviewQueue,
  uninstallSeed,
  type GardenStorage,
} from './gardenStore'

function memoryStorage(): GardenStorage {
  const map = new Map<string, string>()
  return {
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => {
      map.set(key, value)
    },
  }
}

function validManifest(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id: 'my-skill',
    name: 'My Skill',
    version: '1.0.0',
    kind: 'skill',
    mode: 'coding',
    description: 'Does one useful thing, documented and tested.',
    source: { doc: 'docs/design/example.md', section: '§1' },
    permissions: [
      { scope: 'Read local project files', reason: 'Needs the project files to do its job, read-only.', kind: 'read' },
    ],
    contentRef: 'skills/my-skill/SKILL.md',
    ...overrides,
  }
}

describe('garden L1 scan — manifest validation', () => {
  it('a valid manifest passes every check', () => {
    const result = scanGardenManifest(validManifest())
    expect(result.passed).toBe(true)
    expect(result.failures).toEqual([])
    expect(result.checks.every((c) => c.passed)).toBe(true)
  })

  it('a missing required field is rejected (and never enters the human queue)', () => {
    const bad = validManifest()
    delete bad.description
    const result = scanGardenManifest(bad)
    expect(result.passed).toBe(false)
    expect(result.checks.find((c) => c.id === 'required-fields')?.passed).toBe(false)
    const queued = submitToReviewQueue(memoryStorage(), {
      manifestId: 'my-skill',
      name: 'My Skill',
      version: '1.0.0',
      kind: 'skill',
      scan: result,
    })
    expect(queued.ok).toBe(false)
  })

  it('a bad id and a non-semver version are rejected', () => {
    expect(scanGardenManifest(validManifest({ id: 'Bad ID!' })).passed).toBe(false)
    expect(scanGardenManifest(validManifest({ version: '1.0' })).passed).toBe(false)
  })

  it('a permission without a real reason is rejected as vague', () => {
    const bad = validManifest({
      permissions: [{ scope: 'Write files', reason: '需要', kind: 'write' }],
    })
    const result = scanGardenManifest(bad)
    expect(result.passed).toBe(false)
    expect(result.checks.find((c) => c.id === 'permissions-reasons')?.passed).toBe(false)
  })

  it('an empty permission list is rejected', () => {
    expect(scanGardenManifest(validManifest({ permissions: [] })).passed).toBe(false)
  })

  it('a manifest with no content landing is rejected', () => {
    const bad = validManifest()
    delete bad.contentRef
    expect(scanGardenManifest(bad).passed).toBe(false)
  })
})

describe('garden L1 scan — secret scan', () => {
  it('a GitHub PAT in the description is rejected', () => {
    const bad = validManifest({ description: 'Use token ghp_abcdefghij0123456789ABCD for setup.' })
    const result = scanGardenManifest(bad)
    expect(result.passed).toBe(false)
    expect(result.checks.find((c) => c.id === 'secret-scan')?.passed).toBe(false)
  })

  it('an api_key assignment nested in a permission reason is rejected', () => {
    const bad = validManifest({
      permissions: [
        {
          scope: 'Call vendor API',
          reason: 'Needs api_key = "sk-live-0123456789abcdef" to call the vendor.',
          kind: 'external',
        },
      ],
    })
    expect(scanGardenManifest(bad).passed).toBe(false)
  })

  it('a PEM private key block is rejected', () => {
    const bad = validManifest({ description: '-----BEGIN PRIVATE KEY-----\nMIIEvgIBADANBg==\n-----END PRIVATE KEY-----' })
    expect(scanGardenManifest(bad).passed).toBe(false)
  })

  it('ordinary text mentioning the word token is not flagged', () => {
    const ok = validManifest({ description: 'Token-based auth is configured by the user, never stored here.' })
    expect(scanGardenManifest(ok).passed).toBe(true)
  })
})

describe('garden L1 scan — undeclared network calls', () => {
  it('a URL in the description without externalCalls is rejected', () => {
    const bad = validManifest({ description: 'Fetches data from https://api.example.com/v1/items on every run.' })
    const result = scanGardenManifest(bad)
    expect(result.passed).toBe(false)
    expect(result.checks.find((c) => c.id === 'external-calls-declared')?.passed).toBe(false)
  })

  it('the same URL with the host declared in externalCalls passes', () => {
    const ok = validManifest({
      description: 'Fetches data from https://api.example.com/v1/items on every run.',
      externalCalls: ['api.example.com'],
    })
    expect(scanGardenManifest(ok).passed).toBe(true)
  })

  it('a docsUrl link alone does not count as an undeclared call', () => {
    const ok = validManifest({ docsUrl: 'https://example.com/docs' })
    expect(scanGardenManifest(ok).passed).toBe(true)
  })
})

describe('garden L1 scan — update rescan + 12-hour delay', () => {
  it('a version that does not increase is rejected before scanning', () => {
    const rescan = rescanGardenUpdate({
      currentVersion: '1.0.0',
      newManifest: validManifest({ version: '1.0.0' }),
      submittedAtMs: 1_000_000,
    })
    expect(rescan.versionBumped).toBe(false)
    expect(rescan.scan.passed).toBe(false)
    expect(rescan.availableAtMs).toBeNull()
  })

  it('a bumped version that passes rescan is available exactly 12h after submission', () => {
    const submittedAtMs = 1_000_000
    const rescan = rescanGardenUpdate({
      currentVersion: '1.0.0',
      newManifest: validManifest({ version: '1.1.0' }),
      submittedAtMs,
    })
    expect(rescan.versionBumped).toBe(true)
    expect(rescan.scan.passed).toBe(true)
    expect(rescan.availableAtMs).toBe(submittedAtMs + GARDEN_UPDATE_DELAY_MS)
    expect(GARDEN_UPDATE_DELAY_MS).toBe(12 * 60 * 60 * 1000)
  })

  it('a bumped version that fails the scan has no availability time', () => {
    const rescan = rescanGardenUpdate({
      currentVersion: '1.0.0',
      newManifest: validManifest({ version: '1.1.0', description: 'key ghp_abcdefghij0123456789ABCD' }),
      submittedAtMs: 1_000_000,
    })
    expect(rescan.versionBumped).toBe(true)
    expect(rescan.scan.passed).toBe(false)
    expect(rescan.availableAtMs).toBeNull()
  })
})

describe('garden seeds — traceable and L1-clean', () => {
  it('ships exactly 24 seeds: 5 ark variants, 5 video, 3 coding, 3 office, 8 mcp', () => {
    expect(GARDEN_SEEDS).toHaveLength(24)
    const byId = (prefix: string) => GARDEN_SEEDS.filter((s) => s.id.startsWith(prefix)).length
    expect(byId('ark-')).toBe(5)
    expect(byId('video-')).toBe(5)
    expect(byId('coding-')).toBe(3)
    expect(byId('office-')).toBe(3)
    expect(byId('mcp-')).toBe(8)
  })

  it('every seed has a traceable source (repo path + section) and a permission list with reasons', () => {
    for (const seed of GARDEN_SEEDS) {
      expect(seed.source.doc.trim().length, `${seed.id}: source.doc`).toBeGreaterThan(0)
      expect(seed.source.section.trim().length, `${seed.id}: source.section`).toBeGreaterThan(0)
      expect(seed.permissions.length, `${seed.id}: permissions`).toBeGreaterThan(0)
      for (const perm of seed.permissions) {
        expect(perm.reason.trim().length, `${seed.id}: permission reason`).toBeGreaterThanOrEqual(8)
      }
    }
  })

  it('every seed manifest actually passes the L1 scanner (no fake L1 badge)', () => {
    for (const seed of GARDEN_SEEDS) {
      const result = scanGardenManifest(seedToManifest(seed))
      expect(result.passed, `${seed.id}: ${result.failures.join('; ')}`).toBe(true)
      expect(seed.l1Passed).toBe(true)
    }
  })

  it('no seed claims human Verified or a real Ark acceptance record', () => {
    for (const seed of GARDEN_SEEDS) {
      expect(seed.verified, `${seed.id}: verified`).toBe(false)
      if (seed.arkVariant) expect(seed.arkVariant.acceptanceSummary).toBeNull()
    }
  })

  it('every seed scores exactly 60: L1 +40 and traceable source +20, nothing else', () => {
    for (const seed of GARDEN_SEEDS) {
      const trust = computeTrustScore(seed)
      expect(trust.score, seed.id).toBe(60)
      expect(trust.parts.find((p) => p.key === 'l1')?.earned).toBe(true)
      expect(trust.parts.find((p) => p.key === 'source')?.earned).toBe(true)
      expect(trust.parts.find((p) => p.key === 'ark')?.earned).toBe(false)
      expect(trust.parts.find((p) => p.key === 'verified')?.earned).toBe(false)
    }
  })
})

describe('garden store — local install, review, queue', () => {
  it('install records locally and uninstall removes the record', () => {
    const storage = memoryStorage()
    expect(isInstalled(storage, 'video-shot-list')).toBe(false)
    installSeed(storage, 'video-shot-list', '1.0.0')
    expect(isInstalled(storage, 'video-shot-list')).toBe(true)
    uninstallSeed(storage, 'video-shot-list')
    expect(isInstalled(storage, 'video-shot-list')).toBe(false)
  })

  it('a review is refused before install and accepted after install', () => {
    const storage = memoryStorage()
    const refused = saveReview(storage, { seedId: 'video-shot-list', rating: 5, text: 'Great.', at: '2026-11-30T00:00:00.000Z' })
    expect(refused.ok).toBe(false)
    installSeed(storage, 'video-shot-list', '1.0.0')
    const accepted = saveReview(storage, { seedId: 'video-shot-list', rating: 5, text: 'Great.', at: '2026-11-30T00:00:00.000Z' })
    expect(accepted.ok).toBe(true)
  })

  it('a rating outside 1–5 is refused', () => {
    const storage = memoryStorage()
    installSeed(storage, 'video-shot-list', '1.0.0')
    expect(saveReview(storage, { seedId: 'video-shot-list', rating: 6, text: '', at: '' }).ok).toBe(false)
  })

  it('a passing scan enters the human queue; a failing scan does not', () => {
    const storage = memoryStorage()
    const ok = submitToReviewQueue(storage, {
      manifestId: 'my-skill',
      name: 'My Skill',
      version: '1.0.0',
      kind: 'skill',
      scan: scanGardenManifest(validManifest()),
    })
    expect(ok.ok).toBe(true)
    expect(ok.entry?.status).toBe('pending-human-review')
    expect(loadReviewQueue(storage)).toHaveLength(1)
    const bad = submitToReviewQueue(storage, {
      manifestId: 'bad-skill',
      name: 'Bad Skill',
      version: '1.0.0',
      kind: 'skill',
      scan: scanGardenManifest(validManifest({ description: 'key ghp_abcdefghij0123456789ABCD' })),
    })
    expect(bad.ok).toBe(false)
    expect(loadReviewQueue(storage)).toHaveLength(1)
  })
})

describe('garden ark link — attach to an Ark task', () => {
  it('attaching generates a paste-ready log line and records it locally', () => {
    const storage = memoryStorage()
    const result = attachGardenSkillToArk(storage, {
      seedId: 'ark-accept-template',
      seedName: '验收结论模板',
      arkTaskId: 'T-03',
    })
    expect(result.ok).toBe(true)
    expect(result.link?.logLine).toContain('T-03')
    expect(result.link?.logLine).toContain('ark-accept-template')
    expect(buildArkLogLine({ seedId: 'x', seedName: 'X', arkTaskId: 'T-03', at: '2026-11-30' })).toContain('T-03')
  })

  it('an empty Ark task id is refused', () => {
    const storage = memoryStorage()
    expect(attachGardenSkillToArk(storage, { seedId: 'x', seedName: 'X', arkTaskId: ' ' }).ok).toBe(false)
  })
})
