<!-- 编排执行卡（蜂群 / 团队 / 专家团 / 子智能体共用）。
     设计目标（用户要求）：一次编排 = 一张可点进去的卡片。
       1. 卡片头：形态、目标、整体状态、成员/调用计数、耗时；
       2. 分工视图：每个代理一张小卡（角色、任务、耗时、调用数、状态）；
       3. 点某个代理 → 进入该代理的执行详情：完整任务、逐次工具调用（参数 + 输出）、
          该代理的结论/产出；「返回分工」回到网格。
     工具调用与输出由 ToolInvocationCard 统一美化（按 JSON / 代码 / diff / 链接 / 文本换渲染）。
     没有这张卡时，用户只能看到一个 taskId，执行过程对用户是黑盒。 -->
<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ToolInvocationCard from './ToolInvocationCard.vue'
import MemberLivenessPanel from './MemberLivenessPanel.vue'
import DisclosureCapsule from '@/components/chat/DisclosureCapsule.vue'
import { useChatTextRendering } from '@/composables/chat/useChatTextRendering'
import type { OrchestrationMember, OrchestrationRun } from '@/composables/chat/useOrchestrationRuns'
import {
  BACKEND_MEMBER_ARTIFACTS,
  BACKEND_MEMBER_SUMMARY_CHARS,
  BACKEND_MEMBER_THINKING_CHARS,
  MAX_THINKING_ROUNDS,
  MAX_TOOLS_PER_MEMBER,
} from '@/composables/chat/useOrchestrationRuns'
import { noticeText as renderNotice } from '@/utils/modeNotice'
import { BLOCKED_DISPLAY_KEY, fillParams, resolveBlockedOn } from '@/utils/orchestrationBlocked'
import type { OrchestrationLivenessCard } from '@/composables/chat/useOrchestrationLiveness'

const props = defineProps<{
  run: OrchestrationRun
  /** 用于「运行中 12s」的实时秒数（父级每秒更新）。 */
  now: number
  /**
   * 成员活性卡片（按 member id 归组，来自 `run.liveness.list`）。
   * 缺省 = 没有卡：成员行不显示心跳，也不因为「没卡」编一行「—」。
   */
  memberCards?: Record<string, OrchestrationLivenessCard>
  /**
   * 本轮正文里已经有这份答复（设计稿 §4.6「答复不重复」）。
   * 为真时块内不再重复渲染 `run.reply` —— 同一段话在对话里出现两次会被当成两件事。
   */
  replyAlreadyInChat?: boolean
}>()

const { t, te } = useI18n()
// 运行中默认展开（用户此刻最需要看到进度）；已结束默认收起，避免占满输入区。
const open = ref(props.run.status === 'running')
const openReply = ref(false)
/** 非空 = 已点进某个代理的详情（分工网格暂时让位）。 */
const selectedMemberId = ref<string | null>(null)
/** 活性卡片按需拉取（run.liveness.get），点开成员详情时不自动打 RPC。 */
const showLiveness = ref(false)

/** 成员详情四页签（设计稿 §4.6）：思考 / 工具 / 结论 / 产物。 */
type DetailTabId = 'thinking' | 'tools' | 'outcome' | 'products'
const detailTab = ref<DetailTabId>('tools')
const detailTabsId = useId()

// 本次会话内「刚跑完」时自动展开结论：后台任务的结果不会作为流式消息回到
// 对话流（它写的是会话历史），如果卡片也收起，用户会误以为任务没有产出。
watch(
  () => props.run.status,
  (next, prev) => {
    if (prev === 'running' && next === 'completed') {
      open.value = true
      if (props.run.reply && !props.replyAlreadyInChat) openReply.value = true
    }
    if (prev === 'running' && next === 'failed') open.value = true
  },
)

// 换一轮编排时回到分工视图（否则会停留在上一轮某个成员上，看着像串台）。
watch(
  () => props.run.runId,
  () => {
    selectedMemberId.value = null
    showLiveness.value = false
  },
)

const FORM_LABEL: Record<string, string> = {
  swarm: 'chat.orchestration.formSwarm',
  team: 'chat.orchestration.formTeam',
  expert: 'chat.orchestration.formExpert',
  subagent: 'chat.orchestration.formSubagent',
  single: 'chat.orchestration.formSingle',
}

const formLabel = computed(() => t(FORM_LABEL[props.run.form] ?? FORM_LABEL.swarm))

/**
 * 派发决策类提示（成本闸、派生档位的人数与成本）的 carrier 是 `run_started.notice`。
 *
 * 为什么不另开事件：它解释的正是「这次开几个人」，而首帧已经带着 `memberEstimate` /
 * `nodeTotal`；拆成两条帧，理由和结果迟早一边改了一边没改。
 *
 * 键暂时没加（等后端落地后再加）→ `noticeText` 落后端 `message`，不会空白；
 * 键落地后只改语言表，这个模板不动。
 */
const runNotice = computed(() => renderNotice(props.run.notice, t, te, 'chat.orchestration.notice.'))

const elapsedSeconds = computed(() => {
  const end = props.run.endedAtMs ?? props.now
  return Math.max(0, Math.round((end - props.run.startedAtMs) / 1000))
})

/**
 * 失败成员数。
 *
 * 后端只在「整轮崩掉」时发 `run_failed`；个别成员超时/报错时仍发 `run_completed`，
 * 于是卡片头部会打出绿色「已完成」，而展开后成员行却明晃晃写着 `timeout` —— 自相矛盾。
 * 这不是文案问题，是**完成度谎报**：用户据此以为任务做成了（实测：前端工程师 120s 超时、
 * 一个产物都没生成，头部依然是「已完成」）。所以这里把成员的失败如实上抬到轮次徽标。
 */
const failedMembers = computed(() => props.run.members.filter((m) => m.status === 'error'))
/** 轮次结束但有成员失败 —— 既不是成功也不是整轮失败，必须单独说清楚。 */
const isPartial = computed(
  () => props.run.status === 'completed' && failedMembers.value.length > 0,
)

const statusText = computed(() => {
  if (props.run.status === 'failed') return t('chat.orchestration.runFailed')
  if (isPartial.value) {
    return t('chat.orchestration.runCompletedPartial', { n: failedMembers.value.length })
  }
  if (props.run.status === 'completed') return t('chat.orchestration.runCompleted')
  if (props.run.synthesizing) return t('chat.orchestration.runSynthesizing')
  return t('chat.orchestration.runRunning', { s: elapsedSeconds.value })
})

const statusIconName = computed<'check' | 'alertTriangle' | 'play'>(() => {
  if (props.run.status === 'failed' || isPartial.value) return 'alertTriangle'
  if (props.run.status === 'completed') return 'check'
  return 'play'
})

const memberCount = computed(() =>
  props.run.members.length || props.run.memberEstimate || 0,
)

const toolTotal = computed(() =>
  props.run.members.reduce((sum, m) => sum + m.tools.length, 0),
)

/* ── 产出文件（真实参数解析，零推测）────────────────────────────────
 * 只在这些工具上取路径：写入/编辑/补丁/产物创建。工具名用**精确集合**判定，
 * 不做模糊包含匹配（否则 `file.read` 会被误当成写文件）。
 * 路径从 `argsPreview` 里解析：优先 JSON，失败再用 `path: ...` 行兜底；
 * 解析不出就跳过——宁可不显示，也不给用户一个假路径。
 */
const FILE_WRITE_TOOLS = new Set([
  'file.write',
  'file.edit',
  'str_replace_editor',
  'apply_patch',
  'artifact.create',
  'write_file',
  'edit_file',
])

interface ProducedFile {
  path: string
  member: string
  /**
   * 验收态（后端 `member_completed.productDigest` / `productChanged`）：
   *   · `accepted` —— 验收时登记了真实指纹；
   *   · `changed`  —— 验收后被改动 / 新增 / 删除，验收记录**已作废**；
   *   · `none`     —— 后端没给这个文件的指纹（不等于「没验收」，所以不显示角标）。
   */
  acceptance: 'accepted' | 'changed' | 'none'
  sha256?: string
}

/** 后端「验收时文件不存在 / 不可读」的哨兵；它不算已验收。 */
const DIGEST_ABSENT = '<absent>'

function pathFromToolArgs(preview: string): string {
  const raw = (preview || '').trim()
  if (!raw) return ''
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>
    for (const key of ['path', 'file_path', 'filePath', 'filename', 'target_file', 'file']) {
      const value = parsed[key]
      if (typeof value === 'string' && value.trim()) return value.trim()
    }
  } catch {
    // 非 JSON：走下面的行内 key: value 兜底
  }
  const match = raw.match(/"?(?:path|file_?path|filename|target_file|file)"?\s*[:=]\s*"?([^"\n,}]+)/i)
  return match ? match[1].trim() : ''
}

function acceptanceOf(
  member: OrchestrationMember,
  path: string,
): Pick<ProducedFile, 'acceptance' | 'sha256'> {
  if (member.productChanged?.includes(path)) return { acceptance: 'changed' }
  const entry = member.productDigest?.files?.find(file => file.path === path)
  const sha256 = typeof entry?.sha256 === 'string' ? entry.sha256 : ''
  if (sha256 && sha256 !== DIGEST_ABSENT) return { acceptance: 'accepted', sha256 }
  return { acceptance: 'none' }
}

interface MemberFile {
  path: string
  acceptance: ProducedFile['acceptance']
  sha256?: string
}

/**
 * 单个成员的产物清单。
 *
 * 权威来源：后端 `member_completed.artifacts`（解析**完整**工具参数 JSON、只在工具
 * 成功时登记、按成员去重）∪ 验收账本 ∪ 验收后变化。验收账本里的路径同样是产物：
 * 验收后被删除 / 被改动的文件可能不在 artifacts 里，但它们恰恰是用户最需要看见的
 * 那几条。旧帧没有这些字段时才回退到 argsPreview 正则。两条路径都不做推测。
 */
function filesOfMember(member: OrchestrationMember): MemberFile[] {
  const declared = new Set<string>(member.artifacts ?? [])
  for (const file of member.productDigest?.files ?? []) {
    if (typeof file.path === 'string' && file.path) declared.add(file.path)
  }
  for (const path of member.productChanged ?? []) {
    if (path) declared.add(path)
  }
  if (declared.size) {
    return [...declared].map(path => ({ path, ...acceptanceOf(member, path) }))
  }
  // 回退：旧帧 / 旧 localStorage 快照没有 `artifacts`。此时沿用正则从 `argsPreview`
  // （500 字符截断）里猜路径 —— 会漏（path 在截断之后）也会误（正则撞上非路径键），
  // 所以只作为没有权威数据时的兜底，不再作为主路径。
  const fallback: MemberFile[] = []
  for (const tool of member.tools) {
    if (tool.status !== 'ok' || !FILE_WRITE_TOOLS.has(tool.tool.toLowerCase())) continue
    const path = pathFromToolArgs(tool.argsPreview)
    if (!path) continue
    if (fallback.some(file => file.path === path)) continue
    fallback.push({ path, acceptance: 'none' })
  }
  return fallback
}

const producedFiles = computed<ProducedFile[]>(() => {
  const byPath = new Map<string, ProducedFile>()
  for (const member of props.run.members) {
    const label = member.roleLabel || member.role || member.id
    for (const file of filesOfMember(member)) {
      if (byPath.has(file.path)) continue
      byPath.set(file.path, { ...file, member: label })
    }
  }
  return [...byPath.values()]
})
/** 最多列 12 条：再长就不是总结而是清单，用户要点开详情看。 */
const MAX_LISTED_FILES = 12
const visibleProducedFiles = computed(() => producedFiles.value.slice(0, MAX_LISTED_FILES))

// 分工进度：卡片头部用一条细进度条表达「几个代理已经跑完」。
// 没有它时，用户只能靠「运行中 42s」猜这轮到底推进到哪一步。
const doneMembers = computed(
  () => props.run.members.filter((m) => m.status !== 'running').length,
)
const memberTotal = computed(() => memberCount.value)
/** 骨架数量跟随预估成员数（2–6 个占位块），避免「写着 3 名成员却只画 2 个占位块」。 */
const skeletonCount = computed(() =>
  Math.min(6, Math.max(2, props.run.memberEstimate || props.run.members.length || 2)),
)
const progressPercent = computed(() => {
  if (props.run.status === 'completed') return 100
  if (!memberTotal.value) return props.run.status === 'failed' ? 100 : 0
  return Math.min(100, Math.round((doneMembers.value / memberTotal.value) * 100))
})

/**
 * D11：**分母不真实就不许打百分比。**
 * `已完成 / 成员总数` 只有在「后端声明的成员数已经全部上报」时才是真进度；在此之
 * 前分母只是「此刻已经报到的人」，每多一个成员上报，同一个比值就会往回退（3/3 →
 * 3/4）。把这种比值画成进度条，等于拿"已经出现的阶段数"冒充"完成度"——这就是防
 * 谎报在 UI 上的同一件事。给不出真值就给不确定态：不给数字，也不给 ETA。
 */
const progressDeterminate = computed(() => {
  if (props.run.status !== 'running') return true
  const estimate = props.run.memberEstimate || 0
  return estimate > 0 && props.run.members.length >= estimate
})
const progressLabel = computed(() =>
  progressDeterminate.value
    ? t('chat.orchestration.runProgressLabel', {
        done: doneMembers.value,
        total: memberTotal.value,
      })
    : t('chat.orchestration.runProgressIndeterminate'),
)

/** 终态才显示总耗时：运行中已有「运行中 Ns」，重复展示会互相打架。 */
const elapsedText = computed(() =>
  props.run.endedAtMs ? `${elapsedSeconds.value}s` : '',
)

/** 供样式选择器使用（partial 要覆盖 completed 的绿色）。 */
const stateKey = computed(() => {
  if (props.run.status === 'failed') return 'failed'
  if (isPartial.value) return 'partial'
  if (props.run.status === 'completed') return 'ok'
  return 'running'
})

const selectedMember = computed(
  () => props.run.members.find((m) => m.id === selectedMemberId.value) ?? null,
)

// 代理结论与最终答复都是模型产出的 markdown 文本。
// 真机验收（2026-10-23，18899 网关）里它们被当成纯文本吐出：`## 结论`、`**加粗**`、
// 还有整张 GFM 表格的竖线全部原样显示 —— 这是「输出没美化」最扎眼的一处。
// 复用对话气泡同一套渲染管线（marked + DOMPurify + 高亮 + KaTeX）。
const { renderMarkdown } = useChatTextRendering()
const outcomeHtml = computed(() =>
  selectedMember.value?.summary ? renderMarkdown(selectedMember.value.summary) : '',
)
const replyHtml = computed(() => (props.run.reply ? renderMarkdown(props.run.reply) : ''))

/** 当前成员的真实思考轮次（旧快照没有该字段 → 空数组，不显示空块）。 */
const selectedMemberThinking = computed(() => selectedMember.value?.thinkingRounds ?? [])

/** 当前成员的产物清单（路径 + 验收指纹），与运行级清单同一套判定。 */
const selectedMemberFiles = computed<MemberFile[]>(() =>
  selectedMember.value ? filesOfMember(selectedMember.value) : [],
)

/** 思考轮触到后端 6000 字上限：帧上不带截断标记，只能按长度判定，所以写「已达上限」。 */
const thinkingAtCap = computed(() =>
  selectedMemberThinking.value.some(round => round.text.length >= BACKEND_MEMBER_THINKING_CHARS),
)

/**
 * 进详情时的默认页签：已收口且有结论 → 结论；还在跑 → 工具（有思考没工具就看思考）；
 * 都没有就看产物。页签顺序固定为 思考 / 工具 / 结论 / 产物。
 */
function defaultDetailTab(member: OrchestrationMember): DetailTabId {
  if (member.status !== 'running' && member.summary) return 'outcome'
  if (member.tools.length) return 'tools'
  if (member.thinkingRounds?.length) return 'thinking'
  if (filesOfMember(member).length) return 'products'
  return 'outcome'
}

watch(selectedMemberId, (id) => {
  const member = id ? props.run.members.find(m => m.id === id) : null
  detailTab.value = member ? defaultDetailTab(member) : 'tools'
})

const detailTabs = computed<Array<{ id: DetailTabId; label: string; count: number | null }>>(() => [
  {
    id: 'thinking',
    label: 'chat.orchestration.runMemberThinking',
    count: selectedMemberThinking.value.length,
  },
  {
    id: 'tools',
    label: 'chat.orchestration.runMemberActions',
    count: selectedMember.value?.tools.length ?? 0,
  },
  { id: 'outcome', label: 'chat.orchestration.runMemberOutcome', count: null },
  { id: 'products', label: 'chat.orchestration.runMemberProducts', count: selectedMemberFiles.value.length },
])

/**
 * 成员耗时三支语义（2026-11-10 定死，别再合并成一句）：
 *   ① 后端给了真值（`member_completed.elapsedMs`）→ 显示真值；
 *   ② 成员**还在跑** → 本地秒表（这是本地观测，允许；它不会被说成后端回执）；
 *   ③ 已终态但没有真值 → `—` + `data-empty`，**不补算**。
 *
 * 为什么必须分支：删掉聚合层的补算后，若这里仍无条件用 `now - startedAtMs`，
 * 一个「已失败/已完成但没上报耗时」的成员会显示一个**还在涨**的数字 —— 比原来更坏。
 */
function memberElapsed(
  m: Pick<OrchestrationMember, 'elapsedMs' | 'startedAtMs' | 'status'>,
): string {
  if (typeof m.elapsedMs === 'number' && Number.isFinite(m.elapsedMs)) {
    return `${(m.elapsedMs / 1000).toFixed(1)}s`
  }
  if (m.status === 'running') {
    const live = Math.max(0, Math.round((props.now - m.startedAtMs) / 1000))
    return `${live}s`
  }
  return '—'
}

/** 代理状态文案复用工具状态词（运行中 / 完成 / 失败），避免再造一套同义词。 */
function memberStateText(status: 'running' | 'ok' | 'error'): string {
  if (status === 'running') return t('chat.tool.running')
  if (status === 'error') return t('chat.tool.failed')
  return t('chat.tool.done')
}

function shortTask(text: string, max = 90): string {
  const clean = text.replace(/\s+/g, ' ').trim()
  return clean.length > max ? `${clean.slice(0, max)}…` : clean
}

/* ── D9 密度契约（调研报告 §5.2 的量化值）────────────────────────────
 * 成员行 48px（阻塞行 72px）、行距 8px、指标条 3 列 12px 间距、列表 5 行封顶。
 * 数值以自定义属性下发，而不是散落在各个选择器里：同一组数字既要被样式消费，
 * 也要能被测试断言（happy-dom 没有布局引擎，量不到真实像素，只能量「交给了样式什么」）。 */
const DENSITY = {
  rowH: 48,
  rowHBlocked: 72,
  rowGap: 8,
  metricGap: 12,
  maxRows: 5,
} as const
/* 行高只有一处真源：--orch-row-h。JS 只下发**基准值** --orch-row-h-base，
   实际值由样式表指派（`.orch-run { --orch-row-h: var(--orch-row-h-base) }`），
   窄屏（≤720px）再由媒体查询把它改成 56px。5 行上限因此不能在 JS 里算成固定像素：
   那样会出现「按 48px 算上限、按 56px 渲染行」——第 5 行被裁掉一半。
   上限改由 CSS 的 calc 从同一批变量推导（见 `.orch-roster__list`），
   宽屏 5×48+4×8=272、窄屏 5×56+4×8=312，两者不可能漂开。 */
const densityVars = {
  '--orch-row-h-base': `${DENSITY.rowH}px`,
  '--orch-row-h-blocked': `${DENSITY.rowHBlocked}px`,
  '--orch-row-gap': `${DENSITY.rowGap}px`,
  '--orch-metric-gap': `${DENSITY.metricGap}px`,
  '--orch-rows': String(DENSITY.maxRows),
}

/** D10 状态图例：五种状态，每一种都必须「图标 + 文字」，颜色只是辅助而非唯一信号。 */
const LEGEND = [
  { state: 'running', icon: 'play', label: 'chat.orchestration.runLegendRunning' },
  { state: 'ok', icon: 'check', label: 'chat.orchestration.runLegendDone' },
  { state: 'partial', icon: 'alertTriangle', label: 'chat.orchestration.runLegendPartial' },
  { state: 'error', icon: 'x', label: 'chat.orchestration.runLegendFailed' },
  { state: 'blocked', icon: 'pause', label: 'chat.orchestration.runLegendBlocked' },
] as const

/* D3/D4 的后端字段（耗时真值、阻塞原因、token 计数）。读取时按「可选扩展」处理：
 * 字段不存在 → 该处显示「—」，绝不拿本地计时或估算值冒充后端回执。
 *
 * 阻塞原因的形状是**结构体** `{ code, params }`（契约 §3.1，后端已按此实现）：
 * 文案由前端查表 + 插值。旧帧里的字符串原句只作为诊断码保留，不直接当文案渲染
 * —— 那会让英文界面显示中文。 */
interface MemberExtras {
  blockedOn?: unknown
  tokens?: number | null
}
function extrasOf(m: OrchestrationMember): MemberExtras {
  return m as OrchestrationMember & MemberExtras
}

/**
 * `null` = 后端没有这个字段 / 显式声明已解除（不渲染阻塞行，行高 48）；
 * 非 null = 确实阻塞，返回查表后的文案（`—` 表示「阻塞了但没给原因」）。
 */
function blockedText(m: OrchestrationMember): string | null {
  const extra = extrasOf(m)
  if (!('blockedOn' in extra)) return null
  const resolved = resolveBlockedOn(extra.blockedOn)
  if (!resolved) return null
  // 没有可识别原因（`{}` / 空 code）：如实写「—」，不编一个原因。
  if (!resolved.rawCode && resolved.code === 'unknown') return '—'
  const label = t(
    `chat.orchestration.blocked.${BLOCKED_DISPLAY_KEY[resolved.code]}`,
    fillParams(resolved.code, resolved.params),
  )
  // 未知识别码必须保留原码供诊断，否则「unknown」是一句没有信息量的话。
  return resolved.rawCode ? `${label} · ${resolved.rawCode}` : label
}

function rowHeight(m: OrchestrationMember): number {
  // 多出一条事实行（阻塞原因 / 活性事实）就升到 72px 档；两者都没有才是 48px。
  return blockedText(m) === null && liveCard(m) === null ? DENSITY.rowH : DENSITY.rowHBlocked
}

function memberTokens(m: OrchestrationMember): string {
  const value = extrasOf(m).tokens
  return typeof value === 'number' && Number.isFinite(value) ? String(value) : '—'
}

/* ── 成员行活性事实（REQ-RUN-03）──────────────────────────────────────
 * 开始时间 / 最后心跳 / 判定依据来自活性卡片（`run.liveness.list`，按 member id
 * 归组）。没有卡就不显示这一行 —— 「列表没给」不等于「没心跳」，写「—」也是编造。
 */
function liveCard(m: OrchestrationMember): OrchestrationLivenessCard | null {
  return props.memberCards?.[m.id] ?? null
}

/** 当前步骤 = 最近一次工具调用（仍在跑的那条优先）；没有工具行就留空，不写「无」。 */
function memberStepText(m: OrchestrationMember): string {
  const tools = m.tools
  if (!tools.length) return ''
  const running = [...tools].reverse().find(row => row.status === 'running')
  return (running ?? tools[tools.length - 1]).tool
}

function memberStartedText(m: OrchestrationMember): string {
  const card = liveCard(m)
  const ms = typeof card?.startedAtMs === 'number' && Number.isFinite(card.startedAtMs)
    ? card.startedAtMs
    : m.startedAtMs
  if (typeof ms !== 'number' || !Number.isFinite(ms)) return '—'
  return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

function memberHeartbeatText(m: OrchestrationMember): string {
  const age = liveCard(m)?.heartbeatAgeSeconds
  return typeof age === 'number' && Number.isFinite(age) ? `${Math.round(age)}s` : '—'
}

/** 判定依据：无心跳时长 + 阈值 + 期间无进展的证据（后端 `stallReason` + `evidenceSummary`）。 */
function memberStallText(m: OrchestrationMember): string {
  const card = liveCard(m)
  if (!card || !card.stallCode) return ''
  const reason = card.stallReason || card.stallCode
  const evidence = Array.isArray(card.evidenceSummary) && card.evidenceSummary.length
    ? ` · ${card.evidenceSummary.join(' · ')}`
    : ''
  return `${reason}${evidence}`
}
</script>

<template>
  <section
    class="orch-run"
    :class="[`orch-run--${run.status}`, { 'orch-run--partial': isPartial }]"
    :data-state="stateKey"
    :style="densityVars"
    data-testid="orchestration-run"
    :aria-label="t('chat.orchestration.runTitle')"
  >
    <header class="orch-run__head">
      <div class="orch-run__headline">
        <span class="orch-run__badge">{{ formLabel }}</span>
        <span class="orch-run__status">
          <Icon :name="statusIconName" :size="11" aria-hidden="true" />
          <span>{{ statusText }}</span>
        </span>
        <span v-if="elapsedText" class="orch-run__elapsed">{{ elapsedText }}</span>
        <DisclosureCapsule
          head-class="orch-run__toggle"
          :expanded="open"
          :title="open ? t('chat.orchestration.runCollapse') : t('chat.orchestration.runExpand')"
          @click="open = !open"
          @escape="open = false"
        >
          <Icon name="chevronRight" :size="13" :class="['orch-run__chev', { 'is-open': open }]" />
        </DisclosureCapsule>
      </div>

      <p class="orch-run__goal" :title="run.goal">{{ run.goal || '—' }}</p>

      <!-- 派发决策提示：独立一行 role="status"，不挤进错误行（那不是错误，是告知），
           也不放在会关闭的弹层里。键未加时显示后端 message。 -->
      <p v-if="runNotice" class="orch-run__notice" role="status" data-testid="run-notice">
        {{ runNotice }}
      </p>

      <div
        v-if="memberTotal > 0"
        class="orch-run__meter"
        :data-progress="progressDeterminate ? 'determinate' : 'indeterminate'"
      >
        <!-- 确定态才给 aria-valuenow / 填充宽度；不确定态**没有**分母可信的进度，
             所以不给任何数值（连 aria 也不给），只给一段来回走的轨道。 -->
        <div
          class="orch-run__track"
          role="progressbar"
          :aria-label="progressLabel"
          :aria-valuemin="progressDeterminate ? 0 : undefined"
          :aria-valuemax="progressDeterminate ? 100 : undefined"
          :aria-valuenow="progressDeterminate ? progressPercent : undefined"
        >
          <span
            v-if="progressDeterminate"
            class="orch-run__fill"
            :style="{ width: progressPercent + '%' }"
          />
        </div>
        <span v-if="progressDeterminate" class="orch-run__ratio">{{ doneMembers }}/{{ memberTotal }}</span>
        <span v-else class="orch-run__ratio-unknown">
          {{ t('chat.orchestration.runProgressIndeterminate') }}
        </span>
      </div>

      <p class="orch-run__meta">
        <span>{{ t('chat.orchestration.runMemberCount', { n: memberCount }) }}</span>
        <span v-if="toolTotal > 0">· {{ t('chat.orchestration.runToolCount', { n: toolTotal }) }}</span>
        <span v-if="failedMembers.length > 0" class="orch-run__meta-fail">
          · {{ t('chat.orchestration.runFailedCount', { n: failedMembers.length }) }}
        </span>
      </p>
    </header>

    <div v-if="open" class="orch-run__body">
      <!-- 代理详情（点进某个代理后） -->
      <section v-if="selectedMember" class="orch-detail" :data-testid="'orchestration-member-detail'">
        <header class="orch-detail__head">
          <button type="button" class="orch-detail__back" @click="selectedMemberId = null">
            <Icon name="chevronRight" :size="12" class="orch-detail__back-ic" aria-hidden="true" />
            {{ t('chat.orchestration.runBackToRoster') }}
          </button>
          <strong class="orch-detail__role">{{ selectedMember.roleLabel }}</strong>
          <span class="orch-detail__state" :data-state="selectedMember.status">
            {{ memberStateText(selectedMember.status) }}
          </span>
          <span class="orch-detail__time">
            {{ memberElapsed(selectedMember) }}
          </span>
        </header>

        <section class="orch-detail__block">
          <p class="orch-detail__label">{{ t('chat.orchestration.runMemberTask') }}</p>
          <p class="orch-detail__task">{{ selectedMember.task || '—' }}</p>
        </section>

        <!-- 阻塞原因：后端结构体 `{code, params}` → 前端查表 + 插值（契约 §3.1）。
             没有该字段 / 已解除时显示「—」而不是用「等待中/进行中」这类含糊词填空。 -->
        <section class="orch-detail__block" data-testid="agent-blocked-reason">
          <p class="orch-detail__label">{{ t('chat.orchestration.runMemberBlocked') }}</p>
          <p class="orch-detail__task">{{ blockedText(selectedMember) ?? '—' }}</p>
        </section>

        <!-- 活性与恢复（REQ-RUN-03 / REQ-RUN-04）：开始时间 / 最后心跳 / 判定依据 /
             终止动作。按需拉取，避免每次点成员都打一次 RPC。 -->
        <section class="orch-detail__block">
          <button
            v-if="!showLiveness"
            type="button"
            class="orch-detail__liveness-toggle"
            @click="showLiveness = true"
          >
            {{ t('chat.orchestration.liveness.load') }}
          </button>
          <MemberLivenessPanel v-else :run-id="selectedMember.id" />
        </section>

        <!-- 四页签（设计稿 §4.6）：思考 / 工具 / 结论 / 产物。面板用 v-show 常驻 DOM ——
             切页签不丢已展开的工具卡与滚动位置，也不重复渲染 markdown。 -->
        <div
          class="orch-detail__tabs"
          role="tablist"
          :aria-label="t('chat.orchestration.detailTabsLabel')"
        >
          <button
            v-for="tab in detailTabs"
            :key="tab.id"
            type="button"
            role="tab"
            class="orch-detail__tab"
            :class="{ 'is-active': detailTab === tab.id }"
            :aria-selected="detailTab === tab.id"
            :aria-controls="`${detailTabsId}-${tab.id}`"
            :data-testid="`member-tab-${tab.id}`"
            @click="detailTab = tab.id"
          >
            <span>{{ t(tab.label) }}</span>
            <span v-if="tab.count !== null" class="orch-detail__tab-count">{{ tab.count }}</span>
          </button>
        </div>

        <!-- 思考：后端逐轮 `member_thinking` 帧，真实内容直出（不做摘要/改写）。 -->
        <section
          v-show="detailTab === 'thinking'"
          :id="`${detailTabsId}-thinking`"
          class="orch-detail__panel"
          role="tabpanel"
          data-testid="member-panel-thinking"
        >
          <ol v-if="selectedMemberThinking.length" class="orch-thinking">
            <li
              v-for="item in selectedMemberThinking"
              :key="item.round"
              class="orch-thinking__round"
            >
              <span class="orch-thinking__round-no">
                {{ t('chat.orchestration.runThinkingRound', { n: item.round }) }}
              </span>
              <pre class="orch-thinking__text">{{ item.text }}</pre>
            </li>
          </ol>
          <p v-else class="orch-detail__empty">
            {{ t('chat.orchestration.runMemberNoThinking') }}
          </p>
          <p v-if="thinkingAtCap" class="orch-detail__note">
            {{ t('chat.orchestration.runMemberThinkingCapped', { n: BACKEND_MEMBER_THINKING_CHARS }) }}
          </p>
          <p v-if="selectedMemberThinking.length >= MAX_THINKING_ROUNDS" class="orch-detail__note">
            {{ t('chat.orchestration.runMemberRoundsCapped', { n: MAX_THINKING_ROUNDS }) }}
          </p>
        </section>

        <section
          v-show="detailTab === 'tools'"
          :id="`${detailTabsId}-tools`"
          class="orch-detail__panel"
          role="tabpanel"
          data-testid="member-panel-tools"
        >
          <div v-if="selectedMember.tools.length" class="orch-detail__tools">
            <ToolInvocationCard
              v-for="tool in selectedMember.tools"
              :key="tool.id"
              :tool="tool.tool"
              :args="tool.argsPreview"
              :output="tool.outputPreview"
              :status="tool.status"
              :elapsed-ms="tool.elapsedMs"
              :default-open="selectedMember.tools.length === 1"
            />
          </div>
          <p v-else class="orch-detail__empty">
            {{ t('chat.orchestration.runMemberNoTools') }}
          </p>
          <p v-if="selectedMember.tools.length >= MAX_TOOLS_PER_MEMBER" class="orch-detail__note">
            {{ t('chat.orchestration.runMemberToolsCapped', { n: MAX_TOOLS_PER_MEMBER }) }}
          </p>
        </section>

        <section
          v-show="detailTab === 'outcome'"
          :id="`${detailTabsId}-outcome`"
          class="orch-detail__panel"
          role="tabpanel"
          data-testid="member-panel-outcome"
        >
          <!-- eslint-disable-next-line vue/no-v-html — renderMarkdown 输出经 DOMPurify 消毒 -->
          <div v-if="selectedMember.summary" class="orch-detail__out msg-ai-text" v-html="outcomeHtml" />
          <p v-else class="orch-detail__empty">
            {{ t('chat.orchestration.runMemberNoOutcome') }}
          </p>
          <p v-if="selectedMember.summary.length >= BACKEND_MEMBER_SUMMARY_CHARS" class="orch-detail__note">
            {{ t('chat.orchestration.runMemberSummaryCapped', { n: BACKEND_MEMBER_SUMMARY_CHARS }) }}
          </p>
        </section>

        <!-- 产物：路径 + 验收指纹（设计稿 §4.6）。指纹是后端登记的那一份，前端不重算。 -->
        <section
          v-show="detailTab === 'products'"
          :id="`${detailTabsId}-products`"
          class="orch-detail__panel"
          role="tabpanel"
          data-testid="member-panel-products"
        >
          <ul v-if="selectedMemberFiles.length" class="orch-products">
            <li
              v-for="file in selectedMemberFiles"
              :key="file.path"
              class="orch-products__item"
            >
              <Icon name="fileText" :size="11" aria-hidden="true" />
              <span class="orch-products__path" :title="file.path">{{ file.path }}</span>
              <span
                v-if="file.acceptance !== 'none'"
                class="orch-run__file-acceptance"
                data-testid="member-file-acceptance"
                :data-state="file.acceptance"
                :title="file.sha256 || ''"
              >
                <Icon
                  :name="file.acceptance === 'accepted' ? 'check' : 'alertTriangle'"
                  :size="11"
                  aria-hidden="true"
                />
                {{ file.acceptance === 'accepted'
                  ? t('chat.orchestration.runFileAccepted')
                  : t('chat.orchestration.runFileChangedAfterAccept') }}
              </span>
              <code v-if="file.sha256" class="orch-products__sha" :title="file.sha256">{{ file.sha256.slice(0, 12) }}</code>
            </li>
          </ul>
          <p v-else class="orch-detail__empty">
            {{ t('chat.orchestration.runMemberNoProducts') }}
          </p>
          <p v-if="selectedMember.artifactsTruncated" class="orch-detail__note">
            {{ t('chat.orchestration.runMemberProductsTruncated', { n: BACKEND_MEMBER_ARTIFACTS }) }}
          </p>
        </section>
      </section>

      <!-- 分工网格（默认视图） -->
      <section v-else class="orch-roster" :data-testid="'orchestration-roster'">
        <template v-if="run.members.length">
          <div class="orch-roster__head">
            <p class="orch-roster__title">{{ t('chat.orchestration.runRoster') }}</p>
            <!-- D10 状态图例：五种状态各自「图标 + 文字」，不让颜色单独承担语义
                 （色盲、灰度截图、强光下都要能读）。默认收起，不抢分工区的视线。 -->
            <details class="orch-legend" data-testid="agent-status-legend">
              <summary class="orch-legend__toggle">
                {{ t('chat.orchestration.runStatusLegend') }}
              </summary>
              <ul class="orch-legend__list">
                <li
                  v-for="item in LEGEND"
                  :key="item.state"
                  class="orch-legend__item"
                  :data-state="item.state"
                >
                  <Icon :name="item.icon" :size="11" aria-hidden="true" />
                  <span>{{ t(item.label) }}</span>
                </li>
              </ul>
            </details>
          </div>
          <div class="orch-roster__list" :data-max-rows="DENSITY.maxRows">
            <button
              v-for="m in run.members"
              :key="m.id"
              type="button"
              class="orch-agent"
              :class="[`orch-agent--${m.status}`]"
              :data-state="m.status"
              :data-row-h="rowHeight(m)"
              :data-testid="'orchestration-agent'"
              :aria-label="`${m.roleLabel} · ${memberStateText(m.status)}`"
              @click="selectedMemberId = m.id"
            >
              <span class="orch-agent__line">
                <span class="orch-agent__dot" aria-hidden="true" />
                <strong class="orch-agent__role">{{ m.roleLabel }}</strong>
                <span class="orch-agent__task" :title="m.task">{{ shortTask(m.task) || '—' }}</span>
                <!-- 当前步骤（REQ-RUN-03）：最近一次工具调用；没有就整格不出现。 -->
                <span
                  v-if="memberStepText(m)"
                  class="orch-agent__step"
                  data-testid="agent-step"
                  :title="memberStepText(m)"
                >{{ memberStepText(m) }}</span>
                <span class="orch-agent__state">{{ memberStateText(m.status) }}</span>
                <Icon name="chevronRight" :size="11" class="orch-agent__go" aria-hidden="true" />
              </span>
              <!-- 指标条固定三列（工具数 / token / 耗时）；缺失字段写「—」，不写 0 也不估算。 -->
              <span class="orch-agent__metrics" data-cols="3">
                <span class="orch-agent__metric" data-metric="calls" data-collapse="drop">
                  {{ t('chat.orchestration.runToolCount', { n: m.tools.length }) }}
                  <template v-if="(m.thinkingRounds?.length ?? 0) > 0">
                    · {{ t('chat.orchestration.runThinkingRounds', { n: m.thinkingRounds!.length }) }}
                  </template>
                  <!-- 交付物条数：分工协同里「这一棒交了什么」的直接读数。
                       没有它，成员行只能靠"几次工具调用"间接猜，而调 20 次工具
                       一个文件都没写出来的成员看起来跟真交付了一样忙。 -->
                  <span
                    v-if="(m.artifacts?.length ?? 0) > 0"
                    class="orch-agent__delivered"
                    data-testid="agent-artifacts"
                  >
                    · {{ t('chat.orchestration.runFileCount', { n: m.artifacts!.length }) }}
                  </span>
                </span>
                <span class="orch-agent__metric" data-metric="tokens">
                  {{ memberTokens(m) }} {{ t('chat.orchestration.runMetricTokens') }}
                </span>
                <span
                  class="orch-agent__metric"
                  data-metric="elapsed"
                  :data-empty="memberElapsed(m) === '—'"
                >
                  {{ memberElapsed(m) }}
                </span>
              </span>
              <!-- 阻塞行：后端给了 blockedOn（结构体）才展开成 72px 并如实写出查表原因 -->
              <span
                v-if="blockedText(m) !== null"
                class="orch-agent__blocked"
                data-testid="agent-blocked"
              >
                <Icon name="pause" :size="11" aria-hidden="true" />
                <span>{{ t('chat.orchestration.runMemberBlocked') }}: {{ blockedText(m) }}</span>
              </span>
              <!-- 活性事实行（REQ-RUN-03）：开始时间 + 最后心跳；没有活性卡片就整行不出现。 -->
              <span
                v-if="liveCard(m)"
                class="orch-agent__live"
                data-testid="agent-liveness"
              >
                <span class="orch-agent__live-fact">
                  {{ t('chat.orchestration.liveness.startedAt') }}
                  <b>{{ memberStartedText(m) }}</b>
                </span>
                <span class="orch-agent__live-fact">
                  {{ t('chat.orchestration.liveness.lastHeartbeat') }}
                  <b>{{ memberHeartbeatText(m) }}</b>
                </span>
              </span>
              <!-- 判定依据：疑似卡住时把「无心跳时长 + 阈值 + 期间无进展的证据」写在行上。 -->
              <span
                v-if="memberStallText(m)"
                class="orch-agent__stall"
                data-testid="agent-stall"
                :title="liveCard(m)?.stallCode || ''"
              >
                <Icon name="alertTriangle" :size="11" aria-hidden="true" />
                <span>{{ memberStallText(m) }}</span>
              </span>
            </button>
          </div>
        </template>

        <!-- 成员尚未上报：给出「正在组建」的骨架，而不是一句像报错的空文案 -->
        <div v-else class="orch-roster__empty">
          <p class="orch-run__empty">
            <span v-if="run.status === 'running'" class="orch-run__pulse" aria-hidden="true" />
            {{ t('chat.orchestration.runNoMembers') }}
          </p>
          <div v-if="run.status === 'running'" class="orch-roster__grid" aria-hidden="true">
            <span v-for="n in skeletonCount" :key="n" class="orch-skeleton" />
          </div>
        </div>
      </section>

      <p v-if="run.synthesizing" class="orch-run__stage">
        <span class="orch-run__pulse" aria-hidden="true" />
        {{ t('chat.orchestration.runSynthesizing') }}
      </p>
    </div>

    <p v-if="run.error" class="orch-run__error">{{ run.error }}</p>

    <!-- 答复：正文里已经有了就不重复（设计稿 §4.6）；只有后台运行（答复不回对话流）
         才在块内显示。 -->
    <div v-if="run.reply && !replyAlreadyInChat" class="orch-run__reply">
      <button type="button" class="orch-run__reply-toggle" :aria-expanded="openReply" @click="openReply = !openReply">
        <Icon name="chevronRight" :size="12" :class="['orch-run__chev', { 'is-open': openReply }]" />
        {{ t('chat.orchestration.runReply') }}
      </button>
      <div v-if="openReply" class="orch-run__reply-body msg-ai-text" v-html="replyHtml" />
    </div>

    <!-- 产出文件：权威来源是后端 `member_completed.artifacts`（解析完整工具参数 JSON、
         只在写类工具**成功**时登记、按成员去重）；旧帧没有该字段才回退到 argsPreview
         正则。两条路径都不做任何推测。 -->
    <section v-if="producedFiles.length" class="orch-run__files">
      <div class="orch-run__files-title">
        {{ t('chat.orchestration.runFiles', { n: producedFiles.length }) }}
      </div>
      <ul class="orch-run__files-list">
        <li
          v-for="file in visibleProducedFiles"
          :key="file.path"
          class="orch-run__file"
          :title="`${file.path} · ${file.member}`"
        >
          <Icon name="fileText" :size="11" aria-hidden="true" />
          <span class="orch-run__file-path">{{ file.path }}</span>
          <!-- 验收角标（设计稿 §4.4）：图标 + 文字，不靠颜色单独承担语义；
               后端没给这个文件的指纹时不显示角标（缺省 ≠ 未验收）。 -->
          <span
            v-if="file.acceptance !== 'none'"
            class="orch-run__file-acceptance"
            data-testid="agent-file-acceptance"
            :data-state="file.acceptance"
            :title="file.sha256 || ''"
          >
            <Icon
              :name="file.acceptance === 'accepted' ? 'check' : 'alertTriangle'"
              :size="11"
              aria-hidden="true"
            />
            {{ file.acceptance === 'accepted'
              ? t('chat.orchestration.runFileAccepted')
              : t('chat.orchestration.runFileChangedAfterAccept') }}
          </span>
          <span class="orch-run__file-member">{{ file.member }}</span>
        </li>
      </ul>
      <p v-if="producedFiles.length > visibleProducedFiles.length" class="orch-run__files-more">
        {{ t('chat.orchestration.runFilesMore', { n: producedFiles.length - visibleProducedFiles.length }) }}
      </p>
    </section>
  </section>
</template>

<style scoped>
.orch-run {
  /* 会话阅读列口径（见 chat-view.css 的 --chat-gutter / --chat-col-start）。
     它是 `.chat-orch-runs`（`.chat-thread` 弹性列的直接子块，chat-view.css 里的
     注释就写着「限制宽度跟随消息列」）里的子卡，过去 `margin: 0 auto` 会把每张
     运行卡推到屏幕几何中心，而它上下的正文是左起排的。
     宽度仍按 --composer-col 收一档（执行卡比正文窄是刻意的），但左边缘必须和
     正文同一起排点，多出来的空间全部留在右侧。
     窄屏由 --chat-gutter 的媒体查询退回 24px，这里不再硬编码。 */
  width: min(100%, var(--composer-col, 820px));
  max-width: var(--chat-col-start, var(--chat-col, min(calc(100% - 48px), 980px)));
  margin-block: 0 10px;
  margin-inline: var(--chat-gutter, 24px) auto;
  /* D9：卡片内边距 18px（--sp-4），与成员行 48px / 行距 8px / 指标 12px 同一套栅格。
     原来 12px 14px 是随手值，和成员行不共享同一组间距数字，读起来密度忽紧忽松。 */
  padding: var(--sp-4);
  /* 行高的**实际值**只在这里指派：JS 下发 --orch-row-h-base，窄屏媒体查询改这一个变量，
     成员行高、骨架高、5 行上限全部从 --orch-row-h 派生，三者不会各走各的。 */
  --orch-row-h: var(--orch-row-h-base, 48px);
  border: 1px solid color-mix(in srgb, var(--accent) 24%, var(--border));
  border-left: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--accent) 4%, var(--bg-surface));
  box-shadow: var(--shadow-sm);
  font-size: var(--fs-xs);
}
.orch-run--completed {
  border-color: color-mix(in srgb, var(--ok, var(--accent)) 28%, var(--border));
  border-left-color: var(--ok, var(--accent));
}
.orch-run--failed {
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
  border-left-color: var(--danger);
}
/* 完成但有成员失败：边框/状态色走 warn，别再给成功绿 —— 绿会把「有产物」和
   「有成员超时、什么都没产出」混成同一个视觉信号。 */
.orch-run--partial {
  border-color: color-mix(in srgb, var(--warn) 44%, var(--border));
  border-left-color: var(--warn);
}

/* 卡头三行结构：身份/状态 → 目标 → 进度+计数。
   目标独占一行（长 goal 不再把状态挤成省略号），进度条让「跑到哪」一眼可见。 */
.orch-run__head { display: flex; flex-direction: column; gap: var(--sp-2); min-width: 0; }
.orch-run__headline { display: flex; align-items: center; gap: var(--sp-2); min-width: 0; }
.orch-run__badge {
  flex-shrink: 0;
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
  background: color-mix(in srgb, var(--accent) 8%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
  letter-spacing: .04em;
}
.orch-run__goal {
  margin: 0;
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  -webkit-box-orient: vertical;
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  line-height: 1.45;
  word-break: break-word;
}
/* 派发决策提示：比目标低一档、不加边框——它是解释，不是告警，也不该抢过进度条。
   颜色只用既有 token（`check-webui-colors` 的对比度门禁照常覆盖）。 */
.orch-run__notice {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.orch-run__status {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}
.orch-run--completed .orch-run__status {
  background: color-mix(in srgb, var(--ok, var(--accent)) 14%, transparent);
  color: var(--ok, var(--accent));
}
.orch-run--failed .orch-run__status {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}
.orch-run--partial .orch-run__status {
  background: color-mix(in srgb, var(--warn) 16%, transparent);
  color: var(--warn);
}
.orch-run__elapsed {
  flex-shrink: 0;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.orch-run__toggle {
  margin-left: auto;
  flex-shrink: 0;
  padding: 2px;
  border: 0;
  background: none;
  color: var(--text-dim);
  cursor: pointer;
}
.orch-run__toggle:hover { color: var(--text-muted); }
.orch-run__chev { transition: transform var(--dur-fast) var(--ease-standard); }
.orch-run__chev.is-open { transform: rotate(90deg); }

.orch-run__meter { display: flex; align-items: center; gap: var(--sp-2); }
.orch-run__track {
  flex: 1;
  height: 4px;
  overflow: hidden;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--text-dim) 22%, transparent);
}
/* D11 不确定态：分母不真实时不画填充宽度，只让一小段光条来回走 ——
   它是「还在推进，但我说不出几成」的视觉表达，不是一个 0% 的假进度。 */
.orch-run__meter[data-progress='indeterminate'] .orch-run__track {
  position: relative;
}
.orch-run__meter[data-progress='indeterminate'] .orch-run__track::after {
  content: '';
  position: absolute;
  inset-block: 0;
  width: 38%;
  border-radius: inherit;
  background: color-mix(in srgb, var(--accent) 70%, transparent);
  animation: orch-indeterminate var(--dur-pulse) var(--ease-standard) infinite;
}
@keyframes orch-indeterminate {
  0% { transform: translateX(-40%); opacity: .5; }
  50% { opacity: 1; }
  100% { transform: translateX(260%); opacity: .5; }
}
.orch-run__ratio-unknown {
  flex-shrink: 0;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}
.orch-run__fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width var(--dur-fast) var(--ease-standard);
}
.orch-run--completed .orch-run__fill { background: var(--ok, var(--accent)); }
.orch-run--failed .orch-run__fill { background: var(--danger); }
.orch-run--partial .orch-run__fill { background: var(--warn); }
.orch-run__ratio {
  flex-shrink: 0;
  min-width: 30px;
  text-align: right;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}

.orch-run__meta {
  margin: 0;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
.orch-run__meta-fail { color: var(--warn); }

.orch-run__body { margin-top: var(--sp-3); display: flex; flex-direction: column; gap: var(--sp-3); }

/* ── 分工网格 ── */
/* ── 分工列表（D9：成员行 48px / 阻塞行 72px）────────────────────────
   原来是 auto-fit 网格小卡（每张约 62px、三行文字）：成员一多就把对话流顶下去，
   而且每张卡宽度随成员数变化，角色名/任务/耗时三行的对齐全乱。现在统一成行：
   一行文字 + 一行指标，指标列对齐，超过 5 行滚动。 */
.orch-roster__head { display: flex; align-items: center; gap: var(--sp-2); margin-bottom: var(--sp-2); }
.orch-roster__title {
  margin: 0;
  margin-right: auto;
  /* 小字号用 muted：dim 现在虽然过了 AA，但标题行与成员行要拉开一档层次。 */
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  letter-spacing: .06em;
  text-transform: uppercase;
}

/* D10 图例：默认收起，展开是 2 列 5 项，每项图标 + 文字。 */
.orch-legend { position: relative; flex-shrink: 0; }
.orch-legend__toggle {
  padding: 1px 7px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  white-space: nowrap;
  cursor: pointer;
  list-style: none;
}
.orch-legend__toggle::-webkit-details-marker { display: none; }
.orch-legend[open] .orch-legend__toggle { color: var(--accent); border-color: var(--accent); }
.orch-legend__list {
  position: absolute;
  right: 0;
  z-index: 2;
  display: grid;
  grid-template-columns: repeat(2, minmax(0, max-content));
  gap: var(--sp-1) var(--sp-3);
  margin: var(--sp-1) 0 0;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-md, var(--shadow-sm));
  list-style: none;
  animation: orch-legend-in var(--dur-enter) var(--ease-standard);
}
.orch-legend__item {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}
.orch-legend__item[data-state='running'] { color: var(--accent); }
.orch-legend__item[data-state='ok'] { color: var(--ok, var(--accent)); }
.orch-legend__item[data-state='partial'] { color: var(--warn); }
.orch-legend__item[data-state='error'] { color: var(--danger); }
.orch-legend__item[data-state='blocked'] { color: var(--warn); }
@keyframes orch-legend-in {
  from { opacity: 0; transform: translateY(-2px); }
  to { opacity: 1; transform: none; }
}

.orch-roster__list {
  display: flex;
  flex-direction: column;
  gap: var(--orch-row-gap, 8px);
  /* 5 行封顶：第 6 名成员开始滚动，编排卡不会把整个对话流顶出视口。
     上限与行高同源推导 —— rows × row-h + (rows-1) × gap：
     宽屏 5×48+4×8 = 272px，窄屏行高 56 时自动变 5×56+4×8 = 312px。
     这里**不写死像素**，就是为了杜绝「上限按一种行高算、行按另一种行高渲染」。 */
  max-height: calc(
    var(--orch-rows, 5) * var(--orch-row-h, 48px) + (var(--orch-rows, 5) - 1) * var(--orch-row-gap, 8px)
  );
  overflow-y: auto;
  overscroll-behavior: contain;
}
.orch-agent {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 1px;
  min-height: var(--orch-row-h, 48px);
  min-width: 0;
  padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg-surface-2) 55%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
/* 阻塞行：比成员行高一档（72px），多出来的一行放阻塞原因。 */
.orch-agent[data-row-h='72'] { min-height: var(--orch-row-h-blocked, 72px); }
/* 左侧状态条：整行的「忙/成/败」由它一眼区分（不再依赖小图标颜色）。 */
.orch-agent::before {
  content: '';
  position: absolute;
  left: 0;
  top: 7px;
  bottom: 7px;
  width: 2px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 55%, transparent);
}
.orch-agent--ok::before { background: var(--ok, var(--accent)); }
.orch-agent--error::before { background: var(--danger); }
.orch-agent--running::before { animation: orch-bar var(--dur-ambient-1400) ease-in-out infinite; }
.orch-agent:hover {
  background: var(--bg-hover);
  border-color: color-mix(in srgb, var(--accent) 45%, var(--hairline));
}
.orch-agent:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent) 60%, transparent);
  outline-offset: 1px;
}
.orch-agent__line { display: flex; align-items: center; gap: var(--sp-2); min-width: 0; }
.orch-agent__dot {
  flex-shrink: 0;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: color-mix(in srgb, var(--accent) 70%, transparent);
}
.orch-agent--ok .orch-agent__dot { background: var(--ok, var(--accent)); }
.orch-agent--error .orch-agent__dot { background: var(--danger); }
.orch-agent--running .orch-agent__dot { animation: orch-pulse var(--dur-slow) ease-in-out infinite; }
.orch-agent__role {
  flex-shrink: 0;
  max-width: 42%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
}
.orch-agent__task {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  /* 任务摘要用 muted 而不是 dim：它是「分工」的核心信息，必须稳过 AA。 */
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
.orch-agent__metrics {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--orch-metric-gap, 12px);
  padding-left: var(--sp-3);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.orch-agent__metric {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.orch-agent__delivered { color: var(--ok, var(--accent)); }
/* 当前步骤：等宽单行省略；它回答「这一棒现在在干什么」，比工具计数更直接。 */
.orch-agent__step {
  flex: 0 1 auto;
  min-width: 0;
  max-width: 34%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.orch-agent__blocked {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding-left: var(--sp-3);
  overflow: hidden;
  color: var(--warn);
  font-size: var(--fs-2xs);
  white-space: nowrap;
  text-overflow: ellipsis;
}
/* 活性事实行：开始时间 + 最后心跳；数字用 tabular-nums，避免心跳刷新时行宽抖动。 */
.orch-agent__live {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding-left: var(--sp-3);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.orch-agent__live-fact b {
  font-weight: 600;
  color: var(--text-muted);
}
.orch-agent__stall {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding-left: var(--sp-3);
  color: var(--warn);
  font-size: var(--fs-2xs);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.orch-agent__state { margin-left: auto; flex-shrink: 0; }
.orch-agent--ok .orch-agent__state { color: var(--ok, var(--accent)); }
.orch-agent--error .orch-agent__state { color: var(--danger); }
.orch-agent--running .orch-agent__state { color: var(--accent); }
.orch-agent__go { flex-shrink: 0; color: var(--text-dim); }

/* 成员尚未上报时的骨架：告诉用户「正在组建」，而不是一句像报错的空文案。
   骨架高度跟随成员行高，避免「占位块 62px、真行 48px」的跳变。 */
.orch-roster__grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: var(--orch-row-gap, 8px);
}
.orch-roster__empty { display: flex; flex-direction: column; gap: var(--sp-2); }
.orch-skeleton {
  display: block;
  height: var(--orch-row-h, 48px);
  border: 1px dashed color-mix(in srgb, var(--text-dim) 28%, transparent);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg-surface-2) 35%, transparent);
  animation: orch-pulse var(--dur-ambient-1400) ease-in-out infinite;
}
@keyframes orch-bar { 0%, 100% { opacity: .35; } 50% { opacity: 1; } }

/* ── 代理详情 ── */
.orch-detail {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg-surface-2) 45%, transparent);
}
.orch-detail__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  padding-bottom: var(--sp-2);
  border-bottom: 1px solid var(--hairline);
}
.orch-detail__back {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  flex-shrink: 0;
  padding: 1px 6px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.orch-detail__back:hover { color: var(--accent); border-color: var(--accent); }
.orch-detail__back-ic { transform: rotate(180deg); }
.orch-detail__role {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text);
  font-size: var(--fs-xs);
}
.orch-detail__state { flex-shrink: 0; color: var(--text-muted); }
.orch-detail__state[data-state='ok'] { color: var(--ok, var(--accent)); }
.orch-detail__state[data-state='error'] { color: var(--danger); }
.orch-detail__state[data-state='running'] { color: var(--accent); }
.orch-detail__time {
  margin-left: auto;
  flex-shrink: 0;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}
.orch-detail__block { display: flex; flex-direction: column; gap: var(--sp-1); }
.orch-detail__label {
  margin: 0;
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  letter-spacing: .06em;
  text-transform: uppercase;
}
.orch-detail__count {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  letter-spacing: 0;
  text-transform: none;
}
.orch-detail__task {
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg) 50%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
}
.orch-detail__tools {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg) 40%, transparent);
}
.orch-detail__empty { margin: 0; color: var(--text-muted); font-size: var(--fs-2xs); }
/* 四页签：当前页签靠下边线 + 字重区分（不只靠颜色）。 */
.orch-detail__tabs {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  border-bottom: 1px solid var(--hairline);
}
.orch-detail__tab {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px 8px;
  border: 0;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.orch-detail__tab:hover { color: var(--text); }
.orch-detail__tab.is-active {
  border-bottom-color: var(--accent);
  color: var(--text);
  font-weight: 600;
}
.orch-detail__tab:focus-visible { outline: none; box-shadow: var(--focus-ring); }
.orch-detail__tab-count { color: var(--text-dim); font-variant-numeric: tabular-nums; }
.orch-detail__panel { display: flex; flex-direction: column; gap: var(--sp-1); min-width: 0; }
/* 触顶提示：把「只留了最近 N 条 / 已达后端上限」写在面板里，不让清单假装完整。 */
.orch-detail__note { margin: 0; color: var(--text-dim); font-size: var(--fs-2xs); }
.orch-products { display: flex; flex-direction: column; gap: 2px; margin: 0; padding: 0; list-style: none; }
.orch-products__item { display: flex; align-items: center; gap: var(--sp-2); min-width: 0; }
.orch-products__path {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--text);
  font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: var(--fs-2xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.orch-products__sha { flex: 0 0 auto; color: var(--text-dim); font-size: var(--fs-2xs); }
.orch-detail__out {
  margin: 0;
  max-height: 260px;
  overflow: auto;
  padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-3);
  border-left: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg) 45%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.6;
  word-break: break-word;
}
/* markdown 注入内容的间距由这里收口（scoped 样式到不了 v-html 子节点） */
.orch-detail__out :deep(p:first-child),
.orch-detail__out :deep(h1:first-child),
.orch-detail__out :deep(h2:first-child),
.orch-detail__out :deep(h3:first-child) { margin-top: 0; }
.orch-detail__out :deep(p:last-child),
.orch-detail__out :deep(ul:last-child),
.orch-detail__out :deep(ol:last-child),
.orch-detail__out :deep(table:last-child) { margin-bottom: 0; }

.orch-run__empty {
  margin: 0;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  color: var(--text-muted);
}
.orch-run__stage {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 8%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
}
.orch-run__pulse {
  flex-shrink: 0;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  animation: orch-pulse var(--dur-slow) ease-in-out infinite;
}
@keyframes orch-pulse { 0%, 100% { opacity: .25; } 50% { opacity: 1; } }
.orch-run__error {
  margin: var(--sp-3) 0 0;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  color: var(--danger);
  white-space: pre-wrap;
  font-size: var(--fs-2xs);
  line-height: 1.55;
}
.orch-run__reply { margin-top: var(--sp-3); padding-top: var(--sp-2); border-top: 1px solid var(--hairline); }

/* 成员思考：按轮次分块，正文可滚动（单轮可能上千字），等宽字体便于看结构化推理。 */
.orch-thinking {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin: var(--sp-1) 0 0;
  padding: 0;
  list-style: none;
}
.orch-thinking__round {
  padding: var(--sp-2) var(--sp-2);
  border: 1px solid var(--border);
  border-left: 2px solid color-mix(in srgb, var(--accent) 45%, var(--border));
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 3%, transparent);
}
.orch-thinking__round-no {
  color: var(--text-dim);
  font-size: var(--fs-2xs, 11px);
  letter-spacing: 0.02em;
}
.orch-thinking__text {
  margin: 3px 0 0;
  max-height: 14rem;
  overflow-y: auto;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs, 11px);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
  overscroll-behavior: contain;
}

/* 产出文件：与最终答复同属「总结区」，用同一条分隔线归拢。 */
.orch-run__files { margin-top: var(--sp-3); padding-top: var(--sp-2); border-top: 1px solid var(--hairline); }
.orch-run__files-title {
  color: var(--text-dim);
  font-size: var(--fs-2xs, 11px);
  letter-spacing: 0.02em;
}
.orch-run__files-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: var(--sp-1) 0 0;
  padding: 0;
  list-style: none;
}
.orch-run__file {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  color: var(--text-muted);
  font-size: var(--fs-2xs, 11px);
  line-height: 1.5;
}
.orch-run__file-path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
}
/* 验收角标：图标 + 文字双编码（DFX-A01），颜色只是辅助。 */
.orch-run__file-acceptance {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  gap: var(--sp-1);
  font-size: var(--fs-2xs);
}
.orch-run__file-acceptance[data-state='accepted'] { color: var(--ok); }
.orch-run__file-acceptance[data-state='changed'] { color: var(--warn); }
.orch-run__file-member {
  flex: 0 0 auto;
  margin-left: auto;
  color: var(--text-dim);
}
.orch-run__files-more {
  margin: var(--sp-1) 0 0;
  color: var(--text-dim);
  font-size: var(--fs-2xs, 11px);
}
.orch-run__reply-toggle {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px 9px;
  border: 1px solid color-mix(in srgb, var(--accent) 30%, var(--hairline));
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 6%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.orch-run__reply-toggle:hover { background: color-mix(in srgb, var(--accent) 12%, transparent); }
.orch-run__reply-body {
  margin: var(--sp-2) 0 0;
  padding: var(--sp-3) var(--sp-3);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg) 50%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.7;
  max-height: 300px;
  overflow: auto;
}
.orch-run__reply-body :deep(p:first-child),
.orch-run__reply-body :deep(h1:first-child),
.orch-run__reply-body :deep(h2:first-child),
.orch-run__reply-body :deep(h3:first-child) { margin-top: 0; }
.orch-run__reply-body :deep(p:last-child),
.orch-run__reply-body :deep(ul:last-child),
.orch-run__reply-body :deep(ol:last-child),
.orch-run__reply-body :deep(table:last-child) { margin-bottom: 0; }

/* 活性与恢复入口：与详情里其它块同一套按钮语汇（描边 + 面，不加投影）。 */
.orch-detail__liveness-toggle {
  height: 28px;
  padding: 0 var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.orch-detail__liveness-toggle:hover { color: var(--text); }

/* 窄屏（手机 / 侧栏收起）：分工列表改单列，避免 2 列时每个代理卡只剩两三个字。 */
@media (max-width: 640px) {
  .orch-run { padding: 10px 11px; }
  .orch-roster__grid { grid-template-columns: 1fr; }
  .orch-run__goal { font-size: var(--fs-xs); }
}

/* D12：≤768px（统一断点，不再自造 720）指标条 3 列折 2 列、成员行放到 56px（一行文字放不下了）。
   收起的是「工具数」整格 —— 不是把三格各压成一个字，那样等于什么都没说。
   用媒体查询而不是容器查询：这张卡宽度跟随窗口（--composer-col 820px 封顶），
   窗口宽度就是它实际可用宽度的上界；而容器查询在旧 WebView 里支持不齐。
   行高只改 --orch-row-h 这一个变量：5 行上限、骨架高度都在同一变量上 calc，自动变 312px。 */
@media (max-width: 767.98px) {
  .orch-run { --orch-row-h: 56px; }
  .orch-agent__metrics { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .orch-agent__metric[data-collapse='drop'] { display: none; }
  .orch-agent__role { max-width: 55%; }
  .orch-legend__list { grid-template-columns: minmax(0, max-content); }
}

@media (prefers-reduced-motion: reduce) {
  .orch-run__pulse { animation: none; }
  .orch-skeleton { animation: none; }
  .orch-agent--running::before { animation: none; }
  .orch-agent--running .orch-agent__dot { animation: none; }
  .orch-run__chev { transition: none; }
  .orch-run__fill { transition: none; }
  .orch-run__meter[data-progress='indeterminate'] .orch-run__track::after { animation: none; }
  .orch-legend__list { animation: none; }
  .orch-agent { transition: none; }
}
</style>
