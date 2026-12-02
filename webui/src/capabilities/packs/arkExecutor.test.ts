import { describe, expect, it } from 'vitest'
import { ARK_PACKS, findArkPack } from './ark'
import { validatePack } from './schema'
import {
  evaluateArkCheckpoints,
  executeArkPack,
  formatToday,
  getSection,
  hasSignature,
  listItems,
  resolveArkStagePaths,
  type ArkRpc,
} from './arkExecutor'

/**
 * 方舟执行器测试（阶段 4 联调验收）。
 *
 * 覆盖：路径解析与参数校验、检查点判定（每包“写满的文档全过、底稿不过”）、
 * 执行器写回链路（写盘 → 读回核对 → 登记产物；已存在文件不覆盖；
 * `worklog.md` 追加不丢旧内容）、失败码（缺参 / 路径非法 / 写失败 / 读回不一致）。
 * 全部用注入的假 RPC 跑，不碰真实网关；真实 pytest 与部署联调待 Windows 本机。
 */

const TODAY = '2026-12-02'
const NOW = new Date(2026, 11, 2, 12, 0, 0)
const PARAMS = { projectSlug: 'demo', projectName: '演示项目', input: '做一个菜谱 App', arkRoot: 'ark' }

function statuses(packId: string, contents: Record<string, string>): string[] {
  const pack = findArkPack(packId)!
  return evaluateArkCheckpoints(pack, contents, { today: TODAY }).map(item => item.status)
}

/** 内存假网关：`workspace.file.read/write` 的最小实现（不存在即报 No such file）。 */
function makeFakeRpc(initial: Record<string, string> = {}) {
  const files = new Map(Object.entries(initial))
  let writes = 0
  let corruptNextReadback = false
  const rpc: ArkRpc = {
    async call<T>(method: string, params: Record<string, unknown>): Promise<T> {
      const path = String(params.path ?? '')
      if (method === 'workspace.file.read') {
        if (!files.has(path)) {
          return { ok: false, error: 'No such file or directory (os error 2)' } as T
        }
        const content = files.get(path)!
        if (corruptNextReadback) {
          corruptNextReadback = false
          return { ok: true, path, content: `${content}\n<!-- 被篡改 -->`, bytes: content.length } as T
        }
        return { ok: true, path, content, bytes: content.length } as T
      }
      if (method === 'workspace.file.write') {
        writes += 1
        files.set(path, String(params.content ?? ''))
        return { ok: true, path, bytes: String(params.content ?? '').length } as T
      }
      throw new Error(`unexpected method ${method}`)
    },
  }
  return {
    rpc,
    files,
    writeCount: () => writes,
    corruptNextReadback: () => {
      corruptNextReadback = true
    },
  }
}

describe('resolveArkStagePaths', () => {
  it('resolves the design §7.1 layout with the default ark root', () => {
    const resolved = resolveArkStagePaths(findArkPack('ark-direction')!, PARAMS)
    expect(resolved).toEqual({
      dir: 'ark/projects/demo',
      files: [{ fileName: '01-direction.md', relPath: 'ark/projects/demo/01-direction.md' }],
    })
    const req = resolveArkStagePaths(findArkPack('ark-requirements')!, PARAMS)
    expect(req).toEqual({
      dir: 'ark/projects/demo',
      files: [
        { fileName: '02-requirements.md', relPath: 'ark/projects/demo/02-requirements.md' },
        { fileName: '03-tasks.md', relPath: 'ark/projects/demo/03-tasks.md' },
      ],
    })
    expect(resolveArkStagePaths(findArkPack('ark-develop')!, PARAMS)).toEqual({
      dir: 'ark/projects/demo',
      files: [{ fileName: 'worklog.md', relPath: 'ark/projects/demo/worklog.md' }],
    })
  })

  it('rejects a missing slug or input instead of silently defaulting', () => {
    expect(resolveArkStagePaths(findArkPack('ark-direction')!, { ...PARAMS, projectSlug: '' })).toEqual(
      expect.objectContaining({ code: 'ARK_PARAM_MISSING' }),
    )
    expect(resolveArkStagePaths(findArkPack('ark-direction')!, { ...PARAMS, input: '   ' })).toEqual(
      expect.objectContaining({ code: 'ARK_PARAM_MISSING' }),
    )
  })

  it('rejects path traversal in the slug and the ark root', () => {
    for (const slug of ['../x', 'a/b', 'a b', '-demo', '_demo']) {
      expect(resolveArkStagePaths(findArkPack('ark-direction')!, { ...PARAMS, projectSlug: slug })).toEqual(
        expect.objectContaining({ code: 'ARK_PATH_INVALID' }),
      )
    }
    for (const arkRoot of ['../ark', '/abs/ark', 'a/../b', 'ark\\win']) {
      expect(resolveArkStagePaths(findArkPack('ark-direction')!, { ...PARAMS, arkRoot })).toEqual(
        expect.objectContaining({ code: 'ARK_PATH_INVALID' }),
      )
    }
  })
})

describe('checkpoint helpers', () => {
  it('extracts a section by heading keyword and lists its items', () => {
    const doc = '# 标题\n\n## 目标用户\n\n上班族\n\n## 明确不做\n\n- 不做社交\n- 不做商城\n'
    expect(getSection(doc, ['目标用户']).trim()).toBe('上班族')
    expect(listItems(getSection(doc, ['明确不做']))).toEqual(['- 不做社交', '- 不做商城'])
    expect(getSection(doc, ['不存在'])).toBe('')
  })

  it('counts a signature only with confirmation + date + name', () => {
    expect(hasSignature('已确认 2026-12-02 确认人：Noah')).toBe(true)
    expect(hasSignature('已确认（缺日期与姓名）')).toBe(false)
    expect(hasSignature('2026-12-02 Noah（未写已确认）')).toBe(false)
  })

  it('formats today as a local YYYY-MM-DD date', () => {
    expect(formatToday(NOW)).toBe('2026-12-02')
  })
})

describe('evaluateArkCheckpoints', () => {
  const directionFull = [
    '# 《方向决定书》 — 演示项目',
    '',
    '## 输入',
    '',
    '做一个菜谱 App',
    '',
    '## 目标用户',
    '',
    '上班族（每天自己做一顿晚饭的人）',
    '',
    '## 成功标准',
    '',
    '上线 30 天内有 100 个真实用户每周至少打开 3 次',
    '',
    '## 明确不做',
    '',
    '- 不做社交',
    '- 不做商城',
    '',
    '## 签字',
    '',
    '已确认 2026-12-02 确认人：Noah',
    '',
  ].join('\n')

  it('passes a complete direction doc and fails the scaffold', () => {
    expect(statuses('ark-direction', { '01-direction.md': directionFull })).toEqual([
      'pass',
      'pass',
      'pass',
      'pass',
    ])
    // 底稿：目标用户/成功标准/不做清单全是占位，签字缺失 → 3 项 fail + 1 项待人。
    const scaffold = [
      '## 目标用户',
      '',
      '待填写：写清目标用户，不是“所有人”。',
      '',
      '## 成功标准',
      '',
      '待填写：写清可衡量的成功标准（带数字或可判定条件）。',
      '',
      '## 明确不做',
      '',
      '- 待填写',
      '',
      '## 签字',
      '',
      '待人签字：已确认 + 日期 + 姓名/代号。',
      '',
    ].join('\n')
    expect(statuses('ark-direction', { '01-direction.md': scaffold })).toEqual([
      'fail',
      'fail',
      'fail',
      'needs-human',
    ])
    // “所有人”当目标用户不算写清。
    expect(statuses('ark-direction', { '01-direction.md': directionFull.replace('上班族（每天自己做一顿晚饭的人）', '所有人') })[0]).toBe('fail')
  })

  it('passes complete requirements and rejects an empty task list', () => {
    const req = [
      '## 需求清单',
      '',
      '- N-01（P0）：用户登录（验收标准：输入正确账号可登录）',
      '- N-02（P1）：菜谱搜索（验收标准：输入关键词 1 秒内出结果）',
      '',
      '## MVP 范围',
      '',
      '第一版只做登录与搜索，已确认。',
      '',
      '## 依赖与风险',
      '',
      '- 依赖：无外部服务（未验证：无）',
      '',
    ].join('\n')
    const tasks = ['## 任务候选', '', '- T-01 登录页（0.5 天）', '- T-02 搜索框（1 天）', ''].join('\n')
    expect(statuses('ark-requirements', { '02-requirements.md': req, '03-tasks.md': tasks })).toEqual([
      'pass',
      'pass',
      'pass',
      'pass',
    ])
    // 巨型任务无理由 → 第 4 项 fail。
    const giant = tasks.replace('- T-02 搜索框（1 天）', '- T-02 整个 App（5 天）')
    expect(statuses('ark-requirements', { '02-requirements.md': req, '03-tasks.md': giant })[3]).toBe('fail')
    // 巨型任务写了理由 → 通过。
    const giantOk = tasks.replace('- T-02 搜索框（1 天）', '- T-02 整个 App（5 天，理由：一次性迁移旧数据）')
    expect(statuses('ark-requirements', { '02-requirements.md': req, '03-tasks.md': giantOk })[3]).toBe('pass')
    // MVP 未书面确认 → 待人。
    expect(statuses('ark-requirements', { '02-requirements.md': req.replace('，已确认。', '。'), '03-tasks.md': tasks })[1]).toBe('needs-human')
  })

  it('passes a worklog with today’s verified entry', () => {
    const log = [
      '# 工作日志 — 演示项目',
      '',
      '## 2026-12-02',
      '',
      '### 任务 demo（进行中）',
      '- 做了什么：登录页',
      '- 改了哪些文件：src/login.vue',
      '- 验证结果：通过',
      '- 遗留问题：暂无（2026-12-02）',
      '- 用时：约 2 小时',
      '- 下一步：搜索框',
      '',
    ].join('\n')
    expect(statuses('ark-develop', { 'worklog.md': log })).toEqual(['pass', 'pass', 'pass', 'pass'])
    expect(statuses('ark-develop', { 'worklog.md': '# 工作日志\n\n## 2026-12-01\n\n旧条目\n' })).toEqual([
      'fail',
      'fail',
      'fail',
      'fail',
    ])
  })

  it('passes a clean test report and flags bare failures', () => {
    const report = [
      '## 测试项',
      '',
      '- P0 登录（通过）',
      '- P0 搜索（通过）',
      '- P1 收藏（豁免，理由：本期不做）',
      '',
      '## 待 Windows/真机验证',
      '',
      '- 登录页在真机上测（待排期）',
      '',
      '## 已知问题',
      '',
      '- 搜索慢 0.2 秒，已确认。',
      '',
    ].join('\n')
    expect(statuses('ark-test', { '04-test-report.md': report })).toEqual(['pass', 'pass', 'pass', 'pass'])
    // 失败无处置 → 第 2 项 fail；Windows 验证混在正文 → 第 3 项 fail。
    const bad = report
      .replace('- P0 搜索（通过）', '- P0 搜索（失败）')
      .replace('## 待 Windows/真机验证', '## 其他')
      .replace('- 登录页在真机上测（待排期）', '- 登录页在 Windows 上测（待排期）')
    expect(statuses('ark-test', { '04-test-report.md': bad })).toEqual(['fail', 'fail', 'fail', 'pass'])
  })

  it('passes a signed acceptance and waits for a human signature', () => {
    const acceptance = [
      '## 需求对照表',
      '',
      '- N-01 用户登录：已交付',
      '- N-02 菜谱搜索：部分交付，去向：后续补',
      '',
      '## 验收结论',
      '',
      '有条件通过。已确认 2026-12-02 确认人：Noah',
      '',
      '## 后续待办',
      '',
      '- 补齐搜索',
      '',
      '## 归档',
      '',
      '项目状态：已归档',
      '',
    ].join('\n')
    expect(statuses('ark-accept', { '05-acceptance.md': acceptance })).toEqual([
      'pass',
      'pass',
      'pass',
      'pass',
    ])
    const unsigned = acceptance.replace('已确认 2026-12-02 确认人：Noah', '（待签字）')
    expect(statuses('ark-accept', { '05-acceptance.md': unsigned })[1]).toBe('needs-human')
    const noDest = acceptance.replace('，去向：后续补', '')
    expect(statuses('ark-accept', { '05-acceptance.md': noDest })[2]).toBe('fail')
  })
})

describe('executeArkPack', () => {
  it('writes the scaffold, verifies the read-back, and reports checkpoints honestly', async () => {
    const fake = makeFakeRpc()
    const pack = findArkPack('ark-direction')!
    const result = await executeArkPack({ pack, action: 'decide', params: PARAMS, rpc: fake.rpc, now: NOW })
    expect(result.ok).toBe(true)
    expect(result.code).toBeUndefined()
    expect(result.files).toEqual([
      {
        name: '01-direction.md',
        path: 'ark/projects/demo/01-direction.md',
        bytes: expect.any(Number),
        mime: 'text/markdown',
      },
    ])
    expect(result.summary).toContain('检查点 0/4 通过')
    expect(result.summary).toContain('1 项待人决策')
    expect(result.warnings?.length).toBe(4)
    const written = fake.files.get('ark/projects/demo/01-direction.md')!
    expect(written).toContain('做一个菜谱 App')
    expect(written).toContain('AI 任务内容尚未自动填写')
  })

  it('does not overwrite an existing stage doc, only re-evaluates it', async () => {
    const existing = [
      '# 《方向决定书》 — 演示项目',
      '',
      '## 目标用户',
      '',
      '上班族',
      '',
      '## 成功标准',
      '',
      '上线 30 天内有 100 个真实用户每周至少打开 3 次',
      '',
      '## 明确不做',
      '',
      '- 不做社交',
      '',
      '## 签字',
      '',
      '已确认 2026-12-02 确认人：Noah',
      '',
    ].join('\n')
    const fake = makeFakeRpc({ 'ark/projects/demo/01-direction.md': existing })
    const pack = findArkPack('ark-direction')!
    const result = await executeArkPack({ pack, action: 'decide', params: PARAMS, rpc: fake.rpc, now: NOW })
    expect(result.ok).toBe(true)
    expect(fake.writeCount()).toBe(0)
    expect(result.summary).toContain('已存在，未覆盖')
    expect(result.summary).toContain('检查点 4/4 通过')
    expect(fake.files.get('ark/projects/demo/01-direction.md')).toBe(existing)
  })

  it('appends to the worklog without dropping old entries', async () => {
    const old = '# 工作日志 — 演示项目\n\n## 2026-12-01\n\n旧条目\n'
    const fake = makeFakeRpc({ 'ark/projects/demo/worklog.md': old })
    const pack = findArkPack('ark-develop')!
    const result = await executeArkPack({ pack, action: 'build', params: PARAMS, rpc: fake.rpc, now: NOW })
    expect(result.ok).toBe(true)
    const next = fake.files.get('ark/projects/demo/worklog.md')!
    expect(next).toContain('## 2026-12-01')
    expect(next).toContain('旧条目')
    expect(next).toContain('## 2026-12-02')
    expect(next).toContain('验证结果：待验证')
    expect(result.summary).toContain('检查点 4/4 通过')
  })

  it('runs every ark pack end to end without PACK_NOT_WIRED', async () => {
    for (const pack of ARK_PACKS) {
      expect(validatePack(pack), pack.id).toEqual([])
      const fake = makeFakeRpc()
      const result = await executeArkPack({
        pack,
        action: pack.actions[0].id,
        params: PARAMS,
        rpc: fake.rpc,
        now: NOW,
      })
      expect(result.ok, pack.id).toBe(true)
      expect(result.code, pack.id).not.toBe('PACK_NOT_WIRED')
      expect(result.files.length, pack.id).toBeGreaterThan(0)
    }
  })

  it('fails explicitly on bad params, unknown actions, and broken writes', async () => {
    const pack = findArkPack('ark-direction')!
    const noSlug = await executeArkPack({
      pack,
      action: 'decide',
      params: { ...PARAMS, projectSlug: '' },
      rpc: makeFakeRpc().rpc,
      now: NOW,
    })
    expect(noSlug.ok).toBe(false)
    expect(noSlug.code).toBe('ARK_PARAM_MISSING')
    expect(noSlug.remedy).toContain('项目 slug')

    const badSlug = await executeArkPack({
      pack,
      action: 'decide',
      params: { ...PARAMS, projectSlug: '../x' },
      rpc: makeFakeRpc().rpc,
      now: NOW,
    })
    expect(badSlug.code).toBe('ARK_PATH_INVALID')

    const badAction = await executeArkPack({
      pack,
      action: 'nope',
      params: PARAMS,
      rpc: makeFakeRpc().rpc,
      now: NOW,
    })
    expect(badAction.code).toBe('ARK_UNKNOWN_ACTION')

    const failingRpc: ArkRpc = {
      async call<T>(method: string): Promise<T> {
        // 读不到文件（走新建分支），写失败：执行器应报 ARK_WRITE_FAILED。
        if (method === 'workspace.file.read') {
          return { ok: false, error: 'No such file or directory (os error 2)' } as T
        }
        return { ok: false, error: '网关不可达' } as T
      },
    }
    const writeFailed = await executeArkPack({ pack, action: 'decide', params: PARAMS, rpc: failingRpc, now: NOW })
    expect(writeFailed.code).toBe('ARK_WRITE_FAILED')
    expect(writeFailed.remedy).toContain('网关')

    const fake = makeFakeRpc()
    fake.corruptNextReadback()
    const verifyFailed = await executeArkPack({ pack, action: 'decide', params: PARAMS, rpc: fake.rpc, now: NOW })
    expect(verifyFailed.code).toBe('ARK_VERIFY_FAILED')
  })
})
