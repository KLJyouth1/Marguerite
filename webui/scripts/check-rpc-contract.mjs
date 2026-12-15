// RPC 契约守卫：前端 `supportsMethod('X')` 门控的方法，必须在网关 SUPPORTED_METHODS 声明。
//
// 为什么需要它：`supportsMethod()` 是前端做「功能入口可见性」判断的唯一依据，而它只读
// 握手帧里的 `features.methods`（= Rust 的 `SUPPORTED_METHODS` 常量）。一旦某个方法
// 实现了却漏声明，前端就会**永远**判定不支持——功能不是"偶尔失败"，而是**根本点不到**：
//   - sessions.promptCacheKeepalive.*（提示缓存保活对话框永不渲染）
//   - migration.sources.preview（数据迁移预览被跳过）
//   - onboarding.imageGeneration.models.discover（图片生成模型列表永远为空）
// 这三个都是真实发生过的漂移，且没有任何守卫拦得住，故补此守卫。
//
// 范围说明：这里只校验 `supportsMethod('X')` 的**静态字面量**（门控点，危害最大且可
// 静态判定）；`rpc.call('X')` 的动态拼接（如 `'models.local.' + x`）无法静态校验，
// 且 `rpc.call` 不查 supportsMethod（未声明仍可调用），故不纳入。
//
// 2026-12-07：字面量正则可被**常量写法**绕过 —— `supportsMethod(META_DRAFTS_LIST_METHOD)`
// 完全不进 `gated`，于是「把方法名抽成常量」这一个动作就能让本守卫对该门控点失明。
// 现补常量解析：模块级 `const NAME = 'a.b'`（含 `export const`）先建索引，
// `supportsMethod(NAME)` 解析出方法名后与字面量同等对待；解析不出（函数形参、
// 计算值）仍跳过 —— 那与动态拼接同类，静态不可判定。

import { readFileSync, readdirSync } from 'node:fs'
import { dirname, resolve, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const SRC_DIR = resolve(here, '..', 'src')
const PROTOCOL = resolve(here, '..', '..', 'core', 'src', 'gateway', 'protocol.rs')

const SRC_EXT = ['.vue', '.ts', '.tsx', '.js', '.mjs']
const TEST_FILE_RE = /\.(test|spec)\./
// `supportsMethod('a.b')` / `supportsMethod("a.b")`
const GATE_RE = /supportsMethod\s*\(\s*(['"])([A-Za-z0-9_.\-]+)\1\s*\)/g
// `supportsMethod(SOME_CONST)` —— 常量写法，字面量正则看不见，必须单独解析。
const GATE_CONST_RE = /supportsMethod\s*\(\s*([A-Za-z_$][A-Za-z0-9_$]*)\s*\)/g
// `const NAME = 'a.b'` / `export const NAME: string = 'a.b'`
const CONST_DECL_RE =
  /(?:^|[\s;])(?:export\s+)?const\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*(?::[^=]+)?=\s*(['"])([A-Za-z0-9_.\-]+)\2/g

function sourceFiles(dir, out = []) {
  for (const ent of readdirSync(dir, { withFileTypes: true })) {
    const full = resolve(dir, ent.name)
    if (ent.isDirectory()) sourceFiles(full, out)
    else if (SRC_EXT.some((e) => ent.name.endsWith(e)) && !TEST_FILE_RE.test(ent.name)) out.push(full)
  }
  return out
}

/** 去掉行注释，避免注释里的方法名被当成声明。 */
function stripComments(text) {
  // 不要用整块注释正则剥离：protocol.rs 的行注释里存在 `skills/trae/**` 与
  // `settings.*` / `auto_enabled.*` 这类文本，其中的星号加斜杠会被误判成块注释结尾，
  // 把大半个 SUPPORTED_METHODS 数组吞掉（曾只解析出 120 条）。
  return text.replace(/^\s*\/\/.*$/gm, '')
}

function supportedMethods() {
  const src = readFileSync(PROTOCOL, 'utf8')
  const start = src.indexOf('SUPPORTED_METHODS')
  if (start < 0) throw new Error('protocol.rs 里找不到 SUPPORTED_METHODS')
  const open = src.indexOf('[', start)
  const close = src.indexOf('];', open)
  const block = stripComments(src.slice(open, close))
  const out = new Set()
  for (const m of block.matchAll(/"([^"]+)"/g)) out.add(m[1])
  return out
}

/** 声明表里是否有重复条目（重复无害但会让清单腐化，且掩盖"改了这里忘了那里"）。 */
function duplicateDeclarations() {
  const src = readFileSync(PROTOCOL, 'utf8')
  const start = src.indexOf('SUPPORTED_METHODS')
  const open = src.indexOf('[', start)
  const close = src.indexOf('];', open)
  const block = stripComments(src.slice(open, close))
  const seen = new Map()
  for (const m of block.matchAll(/"([^"]+)"/g)) seen.set(m[1], (seen.get(m[1]) ?? 0) + 1)
  return [...seen.entries()].filter(([, n]) => n > 1).map(([m, n]) => `${m} ×${n}`)
}

const declared = supportedMethods()
if (declared.size < 200) {
  console.error(`[check-rpc-contract] SUPPORTED_METHODS 只解析出 ${declared.size} 条，解析规则可能已失效`)
  process.exit(1)
}

/**
 * 扫一组「文件路径 → 源码」文本，返回 { gated, unresolved }。
 * 抽成函数是为了让 `--self-test` 能用合成夹具证明本守卫**真会红**。
 */
function scanGateMethods(fileTexts) {
  const gated = new Map()
  const unresolved = []
  /** 文件 → { 常量名: 方法名 }。**按文件隔离**：裸名 `METHOD` 在不同文件里可以是不同方法。 */
  const constMethodsByFile = new Map()

  function record(method, file) {
    if (!gated.has(method)) gated.set(method, new Set())
    gated.get(method).add(file)
  }

  for (const [file, text] of fileTexts) {
    const consts = new Map()
    CONST_DECL_RE.lastIndex = 0
    let m
    while ((m = CONST_DECL_RE.exec(text))) consts.set(m[1], m[3])
    constMethodsByFile.set(file, consts)
  }

  /** 把 `@/x` / 相对路径解析成仓内真实文件（仅需覆盖 .ts/.vue 这类源码后缀）。 */
  function resolveImport(fromFile, spec) {
    let base
    if (spec.startsWith('@/')) base = resolve(SRC_DIR, spec.slice(2))
    else if (spec.startsWith('.')) base = resolve(dirname(fromFile), spec)
    else return null
    for (const cand of [base, `${base}.ts`, `${base}.vue`, resolve(base, 'index.ts')]) {
      if (fileTexts.has(cand)) return cand
    }
    return null
  }

  /** `import { A, B as C } from '...'` → { 本地名: { file, name } }。 */
  function importedConsts(text, fromFile) {
    const out = new Map()
    for (const m of text.matchAll(/import\s*\{([^}]*)\}\s*from\s*(['"])([^'"]+)\2/g)) {
      const target = resolveImport(fromFile, m[3])
      if (!target) continue
      for (const part of m[1].split(',')) {
        const name = part.trim()
        if (!name) continue
        const [src, local] = name.split(/\s+as\s+/).map((s) => s.trim())
        out.set(local || src, { file: target, name: src })
      }
    }
    return out
  }

  /** 常量名 → 方法名：先本文件声明，再跟随 import 到的那个文件的声明。 */
  function resolveConstMethod(file, name, imports) {
    const local = constMethodsByFile.get(file)
    if (local?.has(name)) return local.get(name)
    const imp = imports.get(name)
    if (!imp) return null
    const remote = constMethodsByFile.get(imp.file)
    return remote?.get(imp.name) ?? null
  }

  for (const [file, text] of fileTexts) {
    GATE_RE.lastIndex = 0
    let m
    while ((m = GATE_RE.exec(text))) record(m[2], file)
    GATE_CONST_RE.lastIndex = 0
    const constGates = [...text.matchAll(GATE_CONST_RE)].map((x) => x[1])
    if (constGates.length === 0) continue
    const imports = importedConsts(text, file)
    for (const name of constGates) {
      const method = resolveConstMethod(file, name, imports)
      // 解析不出 = 形参 / 计算值（如 `supportsMethod(method)`），与动态拼接同类，
      // 静态不可判定；只列出来供人工复核，不判红（否则会误伤合法的动态门控）。
      if (method) record(method, file)
      else unresolved.push(`${name}   ← ${file}`)
    }
  }
  return { gated, unresolved }
}

// ─────────────────────────────────────────────────────────────────────────────
// --self-test：用合成夹具证明「字面量写法」与「常量写法」两侧读数都真实。
//
// 为什么必须有它：本守卫的正则是**量具**。若只跑真实仓库，它恒为绿（97 个门控全部已声明），
// 无法区分「真的没问题」与「量具瞎了」。故用两组夹具反向证明它会红：
//   正例（字面量 + 方法不存在）必须判红 —— 证明收紧没有把原有能力改坏；
//   负例（常量 + 方法不存在）必须判红 —— 证明 2026-12-07 的常量解析真的生效。
// 修复前负例恒绿（常量根本不进 gated），这就是 WEB-03 的绕过。
// ─────────────────────────────────────────────────────────────────────────────
function selfTest() {
  const declaredFixture = new Set(['known.method'])
  // 夹具键必须过 `resolve()`：Windows 上 `resolve('/f', './consts')` 产出 `C:\f\consts`，
  // 若键写成 posix 风格就会让跨文件解析静默失配（曾使第 4 个夹具假绿）。
  const fx = (name) => resolve(SRC_DIR, '__selftest__', name)
  const cases = [
    {
      name: '正例：字面量写法 + 方法不存在 → 必须判红',
      files: new Map([[fx('a.ts'), "if (rpc.supportsMethod('ghost.literal')) return"]]),
      expectRed: true,
    },
    {
      name: '负例：常量写法 + 方法不存在 → 必须判红（修复前恒绿 = 绕过）',
      files: new Map([
        [fx('a.ts'), "const M = 'ghost.const'\nif (rpc.supportsMethod(M)) return"],
      ]),
      expectRed: true,
    },
    {
      name: '对照：常量写法 + 方法已声明 → 必须判绿（不能误报）',
      files: new Map([
        [fx('a.ts'), "const M = 'known.method'\nif (rpc.supportsMethod(M)) return"],
      ]),
      expectRed: false,
    },
    {
      name: '对照：跨文件 import 常量 + 方法不存在 → 必须判红',
      files: new Map([
        [fx('consts.ts'), "export const M = 'ghost.imported'"],
        [
          fx('a.ts'),
          "import { M } from './consts'\nif (rpc.supportsMethod(M)) return",
        ],
      ]),
      expectRed: true,
    },
    {
      name: '对照：形参写法（静态不可判定）→ 不判红、且必须进 unresolved',
      files: new Map([
        [fx('a.ts'), 'function f(rpc, method) { return rpc.supportsMethod(method) }'],
      ]),
      expectRed: false,
      expectUnresolved: ['method'],
    },
  ]

  let failed = 0
  for (const c of cases) {
    const { gated, unresolved } = scanGateMethods(c.files)
    const missing = [...gated.keys()].filter((m) => !declaredFixture.has(m))
    const red = missing.length > 0
    let ok = red === c.expectRed
    if (c.expectUnresolved) {
      const names = unresolved.map((u) => u.slice(0, u.lastIndexOf('   ← ')))
      ok = ok && c.expectUnresolved.every((n) => names.includes(n))
    }
    if (!ok) failed += 1
    console.log(
      `[self-test] ${ok ? 'PASS' : 'FAIL'} — ${c.name}` +
        `（读到 ${[...gated.keys()].join(', ') || '无'}；未声明 ${missing.join(', ') || '无'}` +
        `；不可判定 ${unresolved.length}）`,
    )
  }
  if (failed) {
    console.error(`[self-test] ${failed} 个夹具读数不符 —— 量具本身不可信`)
  } else {
    console.log(`[self-test] OK — ${cases.length} 个夹具读数全部符合预期`)
  }
  return failed ? 1 : 0
}

if (process.argv.includes('--self-test')) {
  process.exit(selfTest())
}

const scanFiles = sourceFiles(SRC_DIR)
const fileTexts = new Map()
for (const file of scanFiles) fileTexts.set(file, readFileSync(file, 'utf8'))

const { gated: rawGated, unresolved: rawUnresolved } = scanGateMethods(fileTexts)
/** 键换成仓内相对路径，仅用于报错可读性。 */
const gated = new Map(
  [...rawGated].map(([method, files]) => [
    method,
    new Set([...files].map((f) => relative(resolve(here, '..'), f))),
  ]),
)
const unresolved = rawUnresolved.map((u) => {
  const sep = '   ← '
  const i = u.lastIndexOf(sep)
  return `${u.slice(0, i)}${sep}${relative(resolve(here, '..'), u.slice(i + sep.length))}`
})

if (gated.size === 0) {
  console.error('[check-rpc-contract] 没有扫到任何 supportsMethod 门控点，扫描规则可能已失效')
  process.exit(1)
}

const missing = [...gated.entries()]
  .filter(([method]) => !declared.has(method))
  .sort(([a], [b]) => a.localeCompare(b))

if (missing.length) {
  console.error(
    `[check-rpc-contract] ${missing.length} 个 supportsMethod 门控的方法未在 SUPPORTED_METHODS 声明` +
      '（对应功能入口永远不会显示）：',
  )
  for (const [method, files] of missing) {
    console.error(`  - ${method}   ← ${[...files].join(', ')}`)
  }
  console.error('\n修法：在 core/src/gateway/protocol.rs 的 SUPPORTED_METHODS 里补上该方法。')
  process.exit(1)
}

console.log(
  `[check-rpc-contract] OK — ${gated.size} 个 supportsMethod 门控方法全部已在 SUPPORTED_METHODS 声明`,
)
if (unresolved.length) {
  console.log(
    `[check-rpc-contract] 注：${unresolved.length} 个 supportsMethod(非常量标识符) 门控点静态不可判定，未纳入校验：`,
  )
  for (const u of unresolved) console.log(`  - ${u}`)
}

// ─────────────────────────────────────────────────────────────────────────────
// 反方向：SUPPORTED_METHODS 里声明的方法，必须真的有人实现
//
// 为什么需要它：声明是握手帧里唯一的「能力清单」，UI 据此显示功能入口。若声明了一个
// 没人实现的方法，用户看到入口、点了必然失败。真实案例：`exec.proposals.create/update/
// remove/approve/apply` 这 5 个名字**侧车里根本不存在**（侧车只有 pending_count/list/
// show/accept/reject/settings.*/auto_enabled.*），是早期 API 的残留名；`migration.preview`
// 与 `onboarding.channel.configure` 同理。
//
// 实现来源（四处任一即可）：
//   1. Rust dispatch 臂（methods.rs / goal.rs / ops_dispatch.rs）
//   2. ASYNC_ONLY_METHODS / RUST_FIRST_METHODS
//   3. Python 侧车 METHOD_SCOPES（权威清单，侧车实现了就一定在里面）
// ─────────────────────────────────────────────────────────────────────────────

const CORE_GATEWAY = resolve(here, '..', '..', 'core', 'src', 'gateway')
const SCOPES_PY = resolve(here, '..', '..', 'pyengine', 'src', 'opensquilla', 'gateway', 'scopes.py')

/** 方法名可含点也可不含（`health` / `status` 都是真实方法），故点号段用 `*`。 */
const ARM_RE = /^\s*"([A-Za-z0-9_]+(?:\.[A-Za-z0-9_\-]+)*)"\s*=>/gm
/** `agent_rpc_err` 里对「错误码字符串」的 match 不是 RPC 臂。 */
const ERR_CODE_LOOKALIKES = new Set(['agent.exists', 'agent.not_found', 'agent.builtin_immutable'])

function namesInList(file, constName) {
  const src = stripComments(readFileSync(file, 'utf8'))
  const i = src.indexOf(constName)
  if (i < 0) return new Set()
  const open = src.indexOf('[', i)
  const close = src.indexOf('];', open)
  const out = new Set()
  for (const m of src.slice(open, close).matchAll(/"([^"]+)"/g)) out.add(m[1])
  return out
}

function implementedMethods() {
  const out = new Set()
  for (const f of ['methods.rs', 'goal.rs', 'ops_dispatch.rs']) {
    const src = stripComments(readFileSync(resolve(CORE_GATEWAY, f), 'utf8'))
    for (const m of src.matchAll(ARM_RE)) out.add(m[1])
  }
  for (const name of ERR_CODE_LOOKALIKES) out.delete(name)
  for (const constName of ['ASYNC_ONLY_METHODS', 'RUST_FIRST_METHODS']) {
    for (const m of namesInList(resolve(CORE_GATEWAY, 'methods.rs'), constName)) out.add(m)
  }
  // Python 侧车权威清单：`"method.name": SCOPE,`
  const py = stripComments(readFileSync(SCOPES_PY, 'utf8'))
  for (const m of py.matchAll(/"([A-Za-z0-9_]+(?:\.[A-Za-z0-9_\-]+)*)"\s*:/g)) out.add(m[1])
  return out
}

const implemented = implementedMethods()
if (implemented.size < 200) {
  console.error(
    `[check-rpc-contract] 只解析出 ${implemented.size} 条实现，解析规则可能已失效（拒绝静默通过）`,
  )
  process.exit(1)
}

const dupes = duplicateDeclarations()
if (dupes.length) {
  console.error(`[check-rpc-contract] SUPPORTED_METHODS 有 ${dupes.length} 条重复声明：`)
  for (const d of dupes) console.error(`  - ${d}`)
  process.exit(1)
}

const phantom = [...declared].filter((m) => !implemented.has(m)).sort()
if (phantom.length) {
  console.error(
    `[check-rpc-contract] ${phantom.length} 条声明找不到任何实现（幽灵声明：UI 会显示入口但调用必失败）：`,
  )
  for (const m of phantom) console.error(`  - ${m}`)
  console.error(
    '\n修法：在 core/src/gateway/protocol.rs 的 SUPPORTED_METHODS 里删掉它，' +
      '或按 Python 侧车 scopes.py 的真实方法名改正。',
  )
  process.exit(1)
}

console.log(
  `[check-rpc-contract] OK — SUPPORTED_METHODS ${declared.size} 条声明全部有实现（幽灵声明 0 条）`,
)

// ─────────────────────────────────────────────────────────────────────────────
// 双实现守卫：命中 Python 代理前缀 **且** 有 Rust dispatch 臂的方法，必须在白名单内
//
// 为什么需要它（2026-10-09 实测）：
//   `PY_ENGINE_PREFIXES` 命中即「优先代理到 Python 侧车」，侧车离线才回落 Rust。
//   于是同一方法的行为**取决于侧车是否在线** —— 两侧字段形状/状态源/读写同源都可能不同。
//   已成病例：`artifacts.list`（Rust 侧登记产物、Python 侧应答空库 ⇒ 产物面板永远空）。
//   实测全仓 47 个方法处于此状态，其中 `channels.*` 的 Rust 臂是**空桩**
//   （`json!({"channels": []})`）⇒ 侧车离线时渠道列表**静默变空**。
//
//   本守卫**不要求立刻修完 47 个**（那是独立工作流），只保证：
//   **不再有第 48 个悄悄加入**。新增一条必须显式二选一 ——
//     ① 同源：加入 `methods.rs` 的 `RUST_OWNED_METHODS`（禁止代理）；
//     ② 委托：把方法名加进下面的白名单，并在 PR 里说明为何两侧可共存。
//
//   补充说明（RUST_FIRST 误报）：命中 `RUST_FIRST_METHODS` 的方法行为**不随侧车在线与否变化**——
//   `dispatch` 在 ② `RUST_FIRST_METHODS` 段直接调用 Rust 实现且非 null 即 return，Rust 侧恒抢答，
//   Python 侧车永不接管。故其「双实现」是**静态共存**而非运行时切换，本质与本守卫要防的
//   「行为随侧车切换」不同，属误报。本守卫暂以基线（DUAL_IMPL_BASELINE）方式容忍这类方法，
//   后续可加 `&& !rustFirst.has(m)` 过滤条件收敛，把纯 RUST_FIRST 方法移出双实现名单。
//   （2026-10-24）已把该过滤**落到判定逻辑**：`dualImplementations()` 解析
//   `RUST_FIRST_METHODS` 并 `!rustFirst.has(m)`，因此不再需要往基线里手工加豁免。
// ─────────────────────────────────────────────────────────────────────────────

/**
 * 既有双实现基线（2026-10-09 起，待逐项语义审计）。**只许减少，不许新增。**
 * RUST_FIRST 方法由判定逻辑自动剔除，**不要**再为它们新增基线条目。
 */
const DUAL_IMPL_BASELINE = new Set([
  // 2026-11-14：会话实时快照/水合是**有意**的双实现，不是漂移。
  // Rust 臂先显式代理侧车（实时流缓冲只在侧车），侧车失败/离线时才回退到
  // `messages_snapshot_degraded` / `messages_hydrate_rust` 的诚实降级；hydrate 在线时
  // 还会 `merge_hydration(rust, sidecar)` 合并两侧。行为确实随侧车在线与否变化，
  // 故按「委托」登记，不伪装成 Rust 独占。
  'sessions.messages.hydrate', 'sessions.messages.snapshot',
  'artifacts.edit_inline', 'artifacts.get', 'artifacts.list',
  'artifacts.open_in_system', 'artifacts.register',
  'channels.pairings', 'channels.status',
  'memory.import.apply', 'memory.import.cancel', 'memory.import.discard',
  'memory.import.info', 'memory.import.retry', 'memory.import.start',
  'memory.import.status', 'memory.import.undo',
  'models.gate.check', 'models.list',
  'models.local.catalog', 'models.local.deploy', 'models.local.download',
  'models.local.finetune', 'models.local.finetune.cancel',
  'models.local.finetune.list',
  'models.local.recommend', 'models.local.remove',
  'models.local.start', 'models.local.status', 'models.local.stop',
  'models.local.system',
  'models.profiles.add', 'models.profiles.list', 'models.profiles.remove',
  'models.profiles.set_active', 'models.profiles.set_copilot',
  'models.routing.get', 'models.routing.set',
  'onboarding.catalog', 'onboarding.ensemble.configure',
  'onboarding.provider.configure', 'onboarding.router.configure',
  'onboarding.status',
  'providers.status', 'router.decision', 'router.selflearning.status',
])

function dualImplementations() {
  const src = stripComments(
    readFileSync(resolve(CORE_GATEWAY, 'methods.rs'), 'utf8'),
  )
  const block = src.match(/PY_ENGINE_PREFIXES:\s*&\[&str\]\s*=\s*&\[([\s\S]*?)\];/)
  if (!block) return null
  const prefixes = [...block[1].matchAll(/"([^"]+)"/g)].map((m) => m[1])
  const arms = new Set(
    [...src.matchAll(/^\s*"([a-z0-9_.]+)"\s*=>/gm)].map((m) => m[1]),
  )
  // RUST_OWNED_METHODS 里的方法已被显式禁止代理，不算双实现
  const owned = new Set(
    [...(src.match(/RUST_OWNED_METHODS:\s*&\[&str\]\s*=\s*&\[([\s\S]*?)\];/)?.[1] ?? '')
      .matchAll(/"([^"]+)"/g)].map((m) => m[1]),
  )
  // RUST_FIRST_METHODS：Rust 臂恒抢答（非 null 即 return），侧车永不接管。
  // 这类方法的「双实现」只是静态共存，行为不随侧车在线与否变化 → 不属于本守卫
  // 要防的「两套数据源 / 两套字段形状」，从判定中剔除（结构性修正，不靠基线豁免）。
  const rustFirst = new Set(
    [...(src.match(/RUST_FIRST_METHODS:\s*&\[&str\]\s*=\s*&\[([\s\S]*?)\];/)?.[1] ?? '')
      .matchAll(/"([^"]+)"/g)].map((m) => m[1]),
  )
  return [...arms]
    .filter(
      (m) =>
        !owned.has(m) && !rustFirst.has(m) && prefixes.some((p) => m.startsWith(p)),
    )
    .sort()
}

const dual = dualImplementations()
if (dual === null) {
  console.error(
    '[check-rpc-contract] 无法解析 PY_ENGINE_PREFIXES，双实现守卫拒绝静默通过',
  )
  process.exit(1)
}

const newcomers = dual.filter((m) => !DUAL_IMPL_BASELINE.has(m))
if (newcomers.length) {
  console.error(
    `[check-rpc-contract] 新增 ${newcomers.length} 个「双实现」方法（命中 Python 代理前缀且已有 Rust 臂）。\n` +
      '这会让该方法的返回值取决于侧车是否在线（两套数据源 / 两套字段形状）：',
  )
  for (const m of newcomers) console.error(`  - ${m}`)
  console.error(
    '\n修法（二选一）：\n' +
      '  ① 同源：在 core/src/gateway/methods.rs 的 RUST_OWNED_METHODS 里加上它（禁止代理，Rust 独占）；\n' +
      '  ② 委托：把方法名加入本脚本 DUAL_IMPL_BASELINE 并说明两侧为何可共存。',
  )
  process.exit(1)
}

const resolved = [...DUAL_IMPL_BASELINE].filter((m) => !dual.includes(m))
console.log(
  `[check-rpc-contract] OK — 双实现守卫：${dual.length} 个在册（基线 ${DUAL_IMPL_BASELINE.size}）` +
    (resolved.length ? `，其中 ${resolved.length} 个已消除：${resolved.join(', ')}` : '') ,
)
