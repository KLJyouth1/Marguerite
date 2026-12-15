// =============================================================================
// check-turn-constructs.mjs — 对话面「六构件」边界守卫（设计稿 §十五 / P6）
// -----------------------------------------------------------------------------
// 一轮助手回复只能经六个构件渲染（TurnHead / TurnAnswer / TurnSpine / TurnTray /
// TurnReceipt / TurnInterrupt）。这条守卫把「结构」变成可判定契约：
//
//   1. 六个构件文件必须存在；
//   2. 被吸收组件的旧路径必须不存在（搬迁后不得复活）；
//   3. AssistantMessage.vue 不得 import `src/components/chat/` 下除六个构件与
//      `turn/types` 之外的任何组件 —— 轮内只经构件渲染；
//   4. `turn/**` 的外部引用方必须在冻结白名单里（新增引用方即红）。
//
// 用法：
//   node scripts/check-turn-constructs.mjs             # 正式检查
//   node scripts/check-turn-constructs.mjs --self-test # 正负例：证明判据会红
//
// 退出码：0 = 通过；1 = 违规；2 = 自测失败 / 参数错误。
// =============================================================================
import { existsSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const WEBUI_ROOT = resolve(here, '..')

const CONSTRUCTS = [
  'src/components/chat/turn/TurnHead.vue',
  'src/components/chat/turn/TurnAnswer.vue',
  'src/components/chat/turn/TurnSpine.vue',
  'src/components/chat/turn/TurnTray.vue',
  'src/components/chat/turn/TurnReceipt.vue',
  'src/components/chat/turn/TurnInterrupt.vue',
]

/** 被吸收组件的旧路径：搬迁后必须不存在。 */
const RETIRED = [
  'src/components/chat/parts/TextPart.vue',
  'src/components/chat/parts/ReasoningPart.vue',
  'src/components/chat/parts/StatusHistoryPart.vue',
  'src/components/chat/parts/InterruptPart.vue',
  'src/components/chat/ApprovalCard.vue',
  'src/components/chat/ClarifyCard.vue',
  'src/components/chat/ActivityDisclosure.vue',
  'src/components/chat/AssistantActivityTimeline.vue',
  'src/components/chat/ToolCallTimeline.vue',
  'src/components/chat/ActivityNarration.vue',
  'src/components/chat/PlanCard.vue',
  'src/components/chat/ComputerUseActivityCard.vue',
  'src/components/chat/ChatArtifactList.vue',
  'src/components/chat/ArtifactChip.vue',
  'src/components/chat/AudioArtifactCard.vue',
  'src/components/chat/VideoArtifactCard.vue',
  'src/components/chat/SourcesRow.vue',
  'src/components/chat/FileChangeDiffViewer.vue',
  'src/components/chat/DeliveryReceiptCard.vue',
  'src/components/chat/receiptViewModel.ts',
]

/**
 * 冻结白名单：turn/** 的外部引用方及其允许引用的路径（相对 `src/components/chat/`）。
 * 新增引用方必须先在这里登记并说明理由 —— 登记即冻结，改了就是结构漂移。
 *
 * R35（2026-12-13）：ChatView 的实时气泡改经六个构件渲染，原先登记的 9 个部件引用
 * 随之删除（条目只减不增）；只保留会话级 dock 的 ClarifyCard（它不属于任何一轮）。
 * 同日：22 个被吸收组件的单测搬进 turn/<construct>/，它们不再是外部引用方，对应条目
 * 一并删除。留下的每一条都是「主体不在 turn/ 里、只借用 turn 部件」的表面。
 */
const EXTERNAL_ALLOWLIST = {
  'src/components/chat/AssistantMessage.receipt.test.ts': ['turn/receipt/DeliveryReceiptCard.vue'],
  'src/components/chat/AssistantMessage.vue': [
    'turn/TurnAnswer.vue',
    'turn/TurnHead.vue',
    'turn/TurnInterrupt.vue',
    'turn/TurnReceipt.vue',
    'turn/TurnSpine.vue',
    'turn/TurnTray.vue',
    'turn/types.ts',
  ],
  'src/components/chat/ChatMessageList.virtual.test.ts': ['turn/tray/SourcesRow.vue'],
  'src/components/chat/SideChatPanel.vue': ['turn/interrupt/ApprovalCard.vue'],
  'src/components/chat/partRegistry.ts': [
    'turn/answer/TextPart.vue',
    'turn/interrupt/InterruptPart.vue',
    'turn/spine/PlanCard.vue',
    'turn/spine/ReasoningPart.vue',
    'turn/spine/ToolCallTimeline.vue',
  ],
  'src/components/run/RunTrace.activity-presentation.test.ts': ['turn/spine/ToolCallTimeline.vue'],
  'src/components/run/RunTrace.bulk-toggle.test.ts': ['turn/spine/ToolCallTimeline.vue'],
  'src/composables/chat/useChatShareExport.test.ts': ['turn/spine/ActivityDisclosure.vue'],
  'src/views/ChatView.vue': [
    'turn/TurnAnswer.vue',
    'turn/TurnHead.vue',
    'turn/TurnInterrupt.vue',
    'turn/TurnSpine.vue',
    'turn/TurnTray.vue',
    // 会话级 dock（计划问卷澄清卡）不属于任何一轮的裁决面：登记理由后保留。
    'turn/interrupt/ClarifyCard.vue',
  ],
}

const SCAN_EXT = new Set(['.ts', '.tsx', '.vue', '.js', '.mjs'])
const RESOLVE_EXT = ['', '.ts', '.tsx', '.d.ts', '.js', '.jsx', '.vue', '.json', '.mjs']
const SPEC_RE =
  /(?:from\s*|import\s*\(?\s*|require\s*\(\s*|vi\.mock\s*\(\s*|import\s+)(['"])([^'"\n]+)\1/g

function walk(dir, out = []) {
  if (!existsSync(dir)) return out
  for (const ent of readdirSync(dir, { withFileTypes: true })) {
    if (ent.name === 'node_modules' || ent.name === 'dist') continue
    const full = join(dir, ent.name)
    if (ent.isDirectory()) walk(full, out)
    else if (SCAN_EXT.has(ent.name.slice(ent.name.lastIndexOf('.')))) out.push(full)
  }
  return out
}

function resolveSpecifier(root, fileDir, spec) {
  const clean = spec.split(/[?#]/, 1)[0]
  let base
  if (clean.startsWith('@/')) base = join(root, 'src', clean.slice(2))
  else if (clean.startsWith('./') || clean.startsWith('../')) base = resolve(fileDir, clean)
  else return null
  for (const ext of RESOLVE_EXT) {
    if (ext && existsSync(base + ext)) return base + ext
  }
  if (existsSync(base)) {
    for (const ext of RESOLVE_EXT.slice(1)) {
      const indexFile = join(base, `index${ext}`)
      if (existsSync(indexFile)) return indexFile
    }
    return base
  }
  return null
}

function posix(p) {
  return p.split('\\').join('/')
}

/** 白名单条目可以不带扩展名（`turn/types`），实际解析出来的是 `turn/types.ts`。 */
function isAllowed(allowed, chatRel) {
  if (!allowed) return false
  const bare = chatRel.replace(/\.(ts|tsx|vue|js|mjs)$/, '')
  return allowed.some(entry => chatRel === entry || bare === entry)
}

/** 对给定根目录跑全部判据，返回违规列表（空 = 通过）。 */
export function checkTurnConstructs(root) {
  const failures = []
  const srcRoot = join(root, 'src')

  for (const construct of CONSTRUCTS) {
    if (!existsSync(join(root, construct))) failures.push(`缺构件：${construct}（六构件必须齐全）`)
  }
  for (const retired of RETIRED) {
    if (existsSync(join(root, retired))) failures.push(`旧路径复活：${retired}（被吸收组件只能住在 turn/<construct>/）`)
  }

  for (const file of walk(srcRoot)) {
    const rel = posix(relative(root, file))
    const text = readFileSync(file, 'utf8')
    SPEC_RE.lastIndex = 0
    let match
    while ((match = SPEC_RE.exec(text)) !== null) {
      const resolved = resolveSpecifier(root, dirname(file), match[2])
      if (!resolved) continue
      const target = posix(relative(root, resolved))
      if (!target.startsWith('src/components/chat/')) continue

      const chatRel = target.slice('src/components/chat/'.length)
      const insideTurn = rel.startsWith('src/components/chat/turn/')

      if (rel === 'src/components/chat/AssistantMessage.vue') {
        if (!isAllowed(EXTERNAL_ALLOWLIST[rel], chatRel)) {
          failures.push(
            `AssistantMessage 不得直接 import ${chatRel}（轮内只经六个构件渲染）`,
          )
        }
        continue
      }

      if (insideTurn) continue

      if (chatRel.startsWith('turn/')) {
        const allowed = EXTERNAL_ALLOWLIST[rel]
        if (!allowed) {
          failures.push(`turn/** 新增外部引用方：${rel} -> ${chatRel}（不在冻结白名单内）`)
        } else if (!isAllowed(allowed, chatRel)) {
          failures.push(`${rel} 引用了白名单之外的 turn 部件：${chatRel}`)
        }
      }
    }
  }

  return failures
}

function writeFileAt(root, rel, body) {
  const full = join(root, rel)
  mkdirSync(dirname(full), { recursive: true })
  writeFileSync(full, body, 'utf8')
}

function selfTest() {
  const results = []
  const record = (name, ok, detail = '') => {
    results.push({ name, ok })
    console.log(`[SELFTEST] ${ok ? 'ok  ' : 'FAIL'} ${name}${detail ? `  (${detail})` : ''}`)
  }

  const root = mkdtempSync(join(tmpdir(), 'turn-constructs-'))
  try {
    // 最小合规树：六个构件 + AssistantMessage 只引构件。
    for (const construct of CONSTRUCTS) writeFileAt(root, construct, '<template><div/></template>\n')
    writeFileAt(root, 'src/components/chat/turn/types.ts', 'export type X = 1\n')
    writeFileAt(root, 'src/components/chat/turn/spine/PlanCard.vue', '<template><div/></template>\n')
    writeFileAt(
      root,
      'src/components/chat/AssistantMessage.vue',
      "<template><TurnHead :model=\"m\" /></template>\n<script setup lang=\"ts\">\nimport TurnHead from '@/components/chat/turn/TurnHead.vue'\nimport type { X } from '@/components/chat/turn/types'\n</script>\n",
    )
    writeFileAt(
      root,
      'src/components/chat/turn/interrupt/ClarifyCard.vue',
      '<template><div/></template>\n',
    )
    writeFileAt(
      root,
      'src/views/ChatView.vue',
      "<script setup lang=\"ts\">\nimport TurnSpine from '@/components/chat/turn/TurnSpine.vue'\nimport ClarifyCard from '@/components/chat/turn/interrupt/ClarifyCard.vue'\n</script>\n",
    )
    writeFileAt(root, 'src/components/chat/TurnOutcomeStatus.vue', '<template><span/></template>\n')

    record('正例：合规树全绿', checkTurnConstructs(root).length === 0)

    // 负例 0（R35）：ChatView 只登记了构件与会话级 dock，绕过构件直接引用 turn 内部部件必须判红。
    writeFileAt(
      root,
      'src/views/ChatView.vue',
      "<script setup lang=\"ts\">\nimport PlanCard from '@/components/chat/turn/spine/PlanCard.vue'\n</script>\n",
    )
    const bypass = checkTurnConstructs(root)
    record(
      '负例0：ChatView 绕过构件直引部件判红',
      bypass.some(item => item.includes('白名单之外的 turn 部件')),
      bypass[0] ?? '',
    )
    writeFileAt(
      root,
      'src/views/ChatView.vue',
      "<script setup lang=\"ts\">\nimport TurnSpine from '@/components/chat/turn/TurnSpine.vue'\nimport ClarifyCard from '@/components/chat/turn/interrupt/ClarifyCard.vue'\n</script>\n",
    )

    // 负例 1：AssistantMessage 直接 import 被吸收部件。
    writeFileAt(
      root,
      'src/components/chat/AssistantMessage.vue',
      "<script setup lang=\"ts\">\nimport PlanCard from '@/components/chat/turn/spine/PlanCard.vue'\n</script>\n",
    )
    const direct = checkTurnConstructs(root)
    record('负例1：AssistantMessage 直引部件判红', direct.some(item => item.includes('不得直接 import')), direct[0] ?? '')

    // 负例 2：旧路径复活。
    writeFileAt(
      root,
      'src/components/chat/AssistantMessage.vue',
      "<script setup lang=\"ts\">\nimport TurnHead from '@/components/chat/turn/TurnHead.vue'\n</script>\n",
    )
    writeFileAt(root, 'src/components/chat/ApprovalCard.vue', '<template><div/></template>\n')
    const revived = checkTurnConstructs(root)
    record('负例2：旧路径复活判红', revived.some(item => item.includes('旧路径复活')), revived[0] ?? '')
    rmSync(join(root, 'src/components/chat/ApprovalCard.vue'))

    // 负例 3：新增外部引用方。
    writeFileAt(
      root,
      'src/components/chat/Other.vue',
      "<script setup lang=\"ts\">\nimport PlanCard from '@/components/chat/turn/spine/PlanCard.vue'\n</script>\n",
    )
    const newcomer = checkTurnConstructs(root)
    record('负例3：新增外部引用方判红', newcomer.some(item => item.includes('新增外部引用方')), newcomer[0] ?? '')
    rmSync(join(root, 'src/components/chat/Other.vue'))

    // 负例 4：构件缺失。
    rmSync(join(root, 'src/components/chat/turn/TurnReceipt.vue'))
    const missing = checkTurnConstructs(root)
    record('负例4：构件缺失判红', missing.some(item => item.includes('缺构件')), missing[0] ?? '')
  } finally {
    rmSync(root, { recursive: true, force: true })
  }

  const failed = results.filter(item => !item.ok)
  console.log(`[SELFTEST] summary checks=${results.length} failed=${failed.length}`)
  return failed.length === 0 ? 0 : 2
}

const args = process.argv.slice(2)
if (args.includes('--self-test')) {
  process.exit(selfTest())
}
if (args.length > 0) {
  console.error('[check-turn-constructs] 未知参数：' + args.join(' '))
  process.exit(2)
}

const failures = checkTurnConstructs(WEBUI_ROOT)
if (failures.length > 0) {
  for (const failure of failures) console.error(`[FAIL] ${failure}`)
  console.error(`[check-turn-constructs] ${failures.length} 处违规`)
  process.exit(1)
}
console.log(
  `[check-turn-constructs] OK — 六个构件齐全、旧路径已下线、AssistantMessage 只经构件渲染、` +
    `turn/** 外部引用方 ${Object.keys(EXTERNAL_ALLOWLIST).length} 个（冻结白名单）`,
)
