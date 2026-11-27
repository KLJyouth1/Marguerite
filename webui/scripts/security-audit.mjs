// webui 依赖审计闸门：默认拒绝 + 显式审核豁免。
//
// 为什么不是裸 `npm audit`：2026-11-18 起 npm 对 picomatch（<=4.0.7，
// GHSA-fc5q-39xc-vjpf）给出 "Patched versions: None" 的通告 —— 上游还没发修复版，
// 任何依赖升级都消不掉它，而它只出现在构建期工具链（vue-tsc / vitest / vite）里。
// 裸命令会让门禁永久变红且无法通过合法手段转绿；静默放行又等于拆闸。
//
// 规则（fail-closed）：
//   1. `npm audit --json --audit-level=moderate` 列出的每个 moderate+ 通告，
//      必须精确命中 allowlist 的 GHSA id 才放行，且打印 [ALLOWED] 具名原因；
//   2. 任何未登记通告 → 退出 1（新债必须处理或走审核）；
//   3. allowlist 里登记了但通告已消失 → 退出 1（豁免过期要删，防止僵尸豁免）；
//   4. npm 运行失败 → 退出 1（只在 node_modules 已安装时才会被调用）。
//
// --self-test 用合成通告证明上面三条读数都真实（正例绿 / 未登记红 / 僵尸豁免红）。

import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const HERE = dirname(fileURLToPath(import.meta.url))
const ALLOWLIST = join(HERE, 'security-audit-allowlist.json')

function loadAllowlist() {
  const data = JSON.parse(readFileSync(ALLOWLIST, 'utf8'))
  return new Map((data.entries || []).map((e) => [e.ghsa, e]))
}

function evaluate(advisories, allowlist) {
  const seen = new Set()
  const allowed = []
  const blocked = []
  // npm v10 的 audit JSON 形如 { vulnerabilities: { pkg: { severity, via: [string | {severity, url, title}] } } }。
  // 直接受影响的包其 via 是对象（url 含 GHSA id）；传递依赖的 via 是指向受压包的
  // 字符串（如 ["picomatch"]），必须解析到那个包的 GHSA，否则会被误判成未登记。
  const severityOf = (item) => (item.severity || '').toLowerCase()
  const idsByPackage = new Map()
  for (const [name, item] of Object.entries(advisories || {})) {
    if (!['moderate', 'high', 'critical'].includes(severityOf(item))) continue
    const via = Array.isArray(item.via) ? item.via : []
    const ids = via
      .filter((entry) => entry && typeof entry === 'object' && entry.url)
      .map((entry) => (String(entry.url).match(/GHSA-[a-z0-9-]+/i) || [''])[0])
      .filter(Boolean)
    if (ids.length) idsByPackage.set(name, ids)
  }
  // 传递依赖可能嵌套多层（vue-tsc → @vue/language-core → picomatch），递归解析。
  const resolveIds = (name, seen) => {
    if (idsByPackage.has(name)) return idsByPackage.get(name)
    if (seen.has(name)) return []
    seen.add(name)
    const item = (advisories || {})[name] || {}
    const via = Array.isArray(item.via) ? item.via : []
    const out = new Set()
    for (const entry of via) {
      if (typeof entry === 'string') {
        for (const id of resolveIds(entry, seen)) out.add(id)
      }
    }
    return [...out]
  }
  for (const [name, item] of Object.entries(advisories || {})) {
    if (!['moderate', 'high', 'critical'].includes(severityOf(item))) continue
    const via = Array.isArray(item.via) ? item.via : []
    const ids = new Set(resolveIds(name, new Set()))
    const titles = via
      .filter((entry) => entry && typeof entry === 'object')
      .map((entry) => entry.title || '')
      .filter(Boolean)
    if (ids.size === 0) {
      blocked.push({ ghsa: '(no-ghsa)', name, severity: severityOf(item), title: titles.join('; ') })
      continue
    }
    for (const ghsa of ids) {
      if (allowlist.has(ghsa)) {
        seen.add(ghsa)
        allowed.push({ ghsa, name, severity: severityOf(item), reason: allowlist.get(ghsa).reason })
      } else {
        blocked.push({ ghsa, name, severity: severityOf(item), title: titles.join('; ') })
      }
    }
  }
  const stale = [...allowlist.keys()].filter((id) => !seen.has(id))
  return { allowed, blocked, stale }
}

function runNpmAudit() {
  try {
    // Windows 上 npm 是 .cmd，CreateProcess 不能直启，需经 cmd.exe；命令串为
    // 常量、不含任何外部输入。Unix 直接 argv 调 npm。
    const isWin = process.platform === 'win32'
    const bin = isWin ? (process.env.ComSpec || 'cmd.exe') : 'npm'
    const args = isWin
      ? ['/d', '/s', '/c', 'npm audit --json --audit-level=moderate']
      : ['audit', '--json', '--audit-level=moderate']
    execFileSync(bin, args, {
      cwd: join(HERE, '..'),
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    })
    return {}
  } catch (error) {
    // npm audit 在有 moderate+ 通告时退出码非 0，但 stdout 仍是 JSON。
    try {
      const parsed = JSON.parse(error.stdout || '{}')
      return parsed.vulnerabilities || {}
    } catch {
      console.error('[security-audit] npm audit 输出无法解析，按红处理')
      return null
    }
  }
}

function report(advisories, allowlist) {
  if (advisories === null) return 1
  const { allowed, blocked, stale } = evaluate(advisories, allowlist)
  for (const item of allowed) {
    console.log(`[ALLOWED] ${item.ghsa} (${item.name}, ${item.severity}) — ${item.reason}`)
  }
  for (const item of blocked) {
    console.log(`[BLOCKED] ${item.ghsa} (${item.name}, ${item.severity}) ${item.title}`)
  }
  for (const id of stale) {
    console.log(`[STALE] allowlist 登记了 ${id}，但当前审计已无此通告 —— 删除该豁免（豁免只能随风险消失而消失）`)
  }
  if (blocked.length || stale.length) {
    console.log(`security-audit: FAIL — ${blocked.length} 未登记 / ${stale.length} 过期豁免`)
    return 1
  }
  console.log(`security-audit: PASS — 0 未登记通告；${allowed.length} 条具名豁免在册`)
  return 0
}

function viaObj(severity, ids) {
  return {
    severity,
    via: ids.map((id) => ({
      severity,
      url: `https://github.com/advisories/${id}`,
      title: 'self-test fixture',
    })),
  }
}

function selfTest() {
  const allow = new Map([
    ['GHSA-test-allow', { ghsa: 'GHSA-test-allow', reason: 'self-test fixture' }],
  ])
  const cases = [
    {
      name: 'allowed advisory stays green',
      advisories: { picomatch: viaObj('high', ['GHSA-test-allow']) },
      want: 0,
    },
    {
      name: 'unlisted advisory goes red',
      advisories: { foo: viaObj('moderate', ['GHSA-test-new']) },
      want: 1,
    },
    {
      name: 'stale allowlist entry goes red',
      advisories: {},
      want: 1,
    },
    {
      name: 'low severity ignored (allowed advisory also present keeps allowlist fresh)',
      advisories: { picomatch: viaObj('high', ['GHSA-test-allow']), bar: viaObj('low', ['GHSA-test-low']) },
      want: 0,
    },
    {
      name: 'two-level transitive via resolves to allowed root',
      advisories: {
        picomatch: viaObj('high', ['GHSA-test-allow']),
        mid: { severity: 'high', via: ['picomatch'] },
        top: { severity: 'high', via: ['mid'] },
      },
      want: 0,
    },
  ]
  let failed = 0
  for (const item of cases) {
    const { blocked, stale } = evaluate(item.advisories, allow)
    const got = blocked.length || stale.length ? 1 : 0
    const ok = got === item.want
    if (!ok) failed += 1
    console.log(`[SELFTEST] ${ok ? 'ok  ' : 'FAIL'} ${item.name} (exit=${got}, want=${item.want})`)
  }
  console.log(`[SELFTEST] ${failed === 0 ? 'PASS' : 'FAIL'} ${cases.length - failed}/${cases.length}`)
  return failed === 0 ? 0 : 1
}

if (process.argv.includes('--self-test')) {
  process.exit(selfTest())
}
process.exit(report(runNpmAudit(), loadAllowlist()))
