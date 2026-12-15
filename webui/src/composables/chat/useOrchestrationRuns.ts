// 编排运行视图模型（P2·E 可见性）：把后端 `session.event.progress` 里的
// `kind: "orchestration"` 帧聚合成「一次编排 = 一条泳道」。
//
// 为什么需要它：蜂群 / 团队此前在后台跑，对话页只拿到一个 taskId —— 用户看不到
// 谁在做什么、调了哪些工具、哪一步失败，等于黑盒。后端现在按 phase 发布
// run_started / member_started / tool_call / tool_result / member_completed /
// lead_synthesizing / run_completed / run_failed，这里负责把一串离散事件还原成
// 可折叠的执行时间线。
//
// 契约（与 core/src/agent/subagent.rs::ProgressReporter 对齐）：
//   { kind: "orchestration", phase, runId, memberId?, role?, ... }
// 产线帧同形状但带 `engine: "line"`，在 `handleFrame` 入口被排除（见该处注释）。
// 事件归因用 meta.session（WS 帧的 meta 字段），而不是 payload.sessionKey ——
// 后者只在部分 RPC 响应里出现。
import { computed, getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import { notifyReadFailure } from '@/utils/readFailureNotice'
import type { AppNotice } from '@/utils/modeNotice'

export type OrchestrationPhase =
  | 'run_started'
  | 'member_started'
  | 'member_thinking'
  | 'tool_call'
  | 'tool_result'
  | 'member_completed'
  | 'lead_synthesizing'
  | 'run_completed'
  | 'run_failed'

export interface OrchestrationThinkingRound {
  round: number
  text: string
}

/**
 * 成员产物验收账本（后端 `member_completed.productDigest`）。
 *
 * `files[].sha256` 是**验收时刻**的指纹；读不到的文件后端记哨兵 `<absent>`
 * （验收时不存在、Done 前才被创建出来同样算「变了」）。前端不重算哈希，
 * 只如实显示后端登记的那一份。
 */
export interface OrchestrationProductDigest {
  acceptedAtMs?: number
  files?: Array<{ path?: string; sha256?: string }>
}

export interface OrchestrationToolRow {
  id: string
  tool: string
  argsPreview: string
  outputPreview: string
  status: 'running' | 'ok' | 'error'
  elapsedMs: number | null
  at: string
}

export interface OrchestrationMember {
  id: string
  role: string
  roleLabel: string
  task: string
  status: 'running' | 'ok' | 'error'
  startedAtMs: number
  elapsedMs: number | null
  summary: string
  tools: OrchestrationToolRow[]
  /** 子代理各轮真实思考（后端 `member_thinking` 帧）。旧快照没有该字段。 */
  thinkingRounds?: OrchestrationThinkingRound[]
  /**
   * 本成员**成功写出**的文件路径（后端 `member_completed.artifacts`，已去重）。
   *
   * 为什么单独存：摘要（`summary`）是模型自述，产物是账。分工协同能不能被核对，
   * 取决于「这一棒到底交出了什么」——没有这份清单，四个成员跑完只剩四段话，
   * 用户看不出谁真的交了东西、谁只是说了句"已完成"。
   *
   * 旧快照没有该字段，缺省为空数组（不是 undefined），渲染层不必到处判空。
   */
  artifacts?: string[]
  /** 产物超出上报上限被截断（后端 `artifactsTruncated`）。 */
  artifactsTruncated?: boolean
  /**
   * 验收账本（后端 `member_completed.productDigest`）：验收时刻每个产物的 sha256。
   * 缺省 = 后端没报（**不等于**「没验收」）；有值才允许显示「已验收」。
   */
  productDigest?: OrchestrationProductDigest | null
  /**
   * 验收后被改动的产物路径（后端 `member_completed.productChanged`）：内容变 /
   * 新增 / 删除三个方向都算。出现即表示该成员的验收记录**已作废**。
   * 缺省 = 后端没报；空数组 = 报了，复核没发现变化。
   */
  productChanged?: string[]
}

export interface OrchestrationRun {
  runId: string
  form: string
  goal: string
  status: 'running' | 'completed' | 'failed'
  startedAtMs: number
  endedAtMs: number | null
  memberEstimate: number
  members: OrchestrationMember[]
  synthesizing: boolean
  reply: string
  error: string
  /**
   * `run_started.notice`：派发决策类提示（`cost_gate` / 派生档位的人数与成本）。
   *
   * 为什么挂在 run 上而不是另开一条事件：这条提示解释的正是「这次开几个人」，
   * 而首帧已经带着 `memberEstimate` / `nodeTotal`。理由与结果分居两条帧，
   * 迟早一边改了一边没改。
   *
   * 缺键 = 后端没给提示（写 `null`，不是 `undefined`），渲染层据此整行不渲染。
   */
  notice?: AppNotice | null
}

export type OrchestrationProgressFrame = {
  event?: string
  payload?: Record<string, unknown>
  meta?: { session?: string }
}

/** 前端保留上限：触顶时界面必须写明（设计稿 §七 #5「截断必须可见」）。 */
export const MAX_RUNS = 6
export const MAX_TOOLS_PER_MEMBER = 40
export const MAX_THINKING_ROUNDS = 40
/**
 * 后端截断上限（`core/src/agent/subagent.rs`）。帧上**不带**截断标记，
 * 前端只能按「长度触顶」判定，所以文案写的是「已达上限」，不说「已被截断」。
 */
export const BACKEND_MEMBER_THINKING_CHARS = 6000
export const BACKEND_MEMBER_SUMMARY_CHARS = 1200
export const BACKEND_MEMBER_ARTIFACTS = 32

/* ── 刷新 / 重启后仍可见 ──────────────────────────────────────────────
 *
 * 真机缺陷：泳道卡片只活在内存里，刷新页面就消失，用户又回到「只看到一条最终
 * 答复」的黑盒状态。后端进度事件不落库（体积大、且属于过程态），所以在会话维度
 * 做 localStorage 快照：只存**已结束**的编排（running 的留着重启后会永远转圈），
 * 每个会话一个桶，切换会话自动切换视图。
 *
 * 快照形状：旧版是裸数组；现在是 `{ runs, dropped }` —— `dropped` 是被
 * `MAX_RUNS` 挤掉的更早编排条数，刷新后这句「另有 N 次未显示」不能跟着丢。
 */
const STORAGE_VERSION = 1

function storageKey(session: string): string {
  return `marguerite.chat.orchRuns.v${STORAGE_VERSION}:${session}`
}

function isRunLike(value: unknown): value is OrchestrationRun {
  if (!value || typeof value !== 'object') return false
  const v = value as Record<string, unknown>
  return typeof v.runId === 'string'
    && (v.status === 'completed' || v.status === 'failed')
    && Array.isArray(v.members)
}

interface StoredRuns {
  runs: OrchestrationRun[]
  dropped: number
}

function readRuns(session: string): StoredRuns {
  if (!session) return { runs: [], dropped: 0 }
  try {
    const raw = globalThis.localStorage?.getItem(storageKey(session))
    if (!raw) return { runs: [], dropped: 0 }
    const parsed: unknown = JSON.parse(raw)
    if (Array.isArray(parsed)) {
      // 旧快照：只有数组，没有「被挤掉的条数」。
      return { runs: parsed.filter(isRunLike).slice(0, MAX_RUNS), dropped: 0 }
    }
    const record = parsed && typeof parsed === 'object'
      ? parsed as { runs?: unknown; dropped?: unknown }
      : null
    if (!record || !Array.isArray(record.runs)) {
      notifyReadFailure('orchestration-runs', 'shared.storage.orchestrationRunsReadFailed')
      return { runs: [], dropped: 0 }
    }
    const dropped = typeof record.dropped === 'number' && Number.isFinite(record.dropped) && record.dropped > 0
      ? Math.floor(record.dropped)
      : 0
    return { runs: record.runs.filter(isRunLike).slice(0, MAX_RUNS), dropped }
  } catch {
    // 快照损坏 / 存储不可用：泳道会看起来「这次的编排从未发生过」。
    // 能恢复（清掉坏快照即可），所以用 toast 明确告知，而不是空白。
    notifyReadFailure('orchestration-runs', 'shared.storage.orchestrationRunsReadFailed')
    return { runs: [], dropped: 0 }
  }
}

function writeRuns(session: string, items: OrchestrationRun[], dropped = 0): void {
  if (!session) return
  try {
    if (!items.length && dropped <= 0) {
      globalThis.localStorage?.removeItem(storageKey(session))
      return
    }
    globalThis.localStorage?.setItem(storageKey(session), JSON.stringify({ runs: items, dropped }))
  } catch {
    // 配额满 / 隐私模式：静默降级为「刷新即失」，不影响对话。
  }
}

function str(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function num(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

/** 每条工具调用需要一个稳定 id 才能在列表里正确更新（后端不分配）。 */
let toolSeq = 0

/**
 * 每个会话的运行列表（**含 running**），进程内缓存。
 *
 * 真机缺陷：切走会话时 `runs.value` 被换成新会话的桶，正在跑的那张卡直接消失；
 * 切回来也回不来（running 从不落盘），这期间到达的终态帧又被会话过滤丢掉 ——
 * 这次编排在 UI 上等于从未发生过。改为按会话缓存：切会话只换视图，不丢列表。
 */
const sessionRuns = new Map<string, OrchestrationRun[]>()
/** 每个会话被 `MAX_RUNS` 挤掉的更早编排条数（与 `sessionRuns` 同生命周期）。 */
const sessionDropped = new Map<string, number>()

/** 仅供测试：清空进程内会话缓存（localStorage 之外的跨用例脏状态）。 */
export function __resetOrchestrationRunsCache(): void {
  sessionRuns.clear()
  sessionDropped.clear()
}

export function useOrchestrationRuns(sessionKey: { readonly value: string }) {
  const initial = readRuns(sessionKey.value)
  const runs = ref<OrchestrationRun[]>(
    sessionRuns.get(sessionKey.value) ?? initial.runs,
  )
  const droppedRuns = ref(sessionDropped.get(sessionKey.value) ?? initial.dropped)
  const now = ref(Date.now())
  let ticker: ReturnType<typeof setInterval> | null = null
  let seq = 0

  // 切会话：只换视图。`flush: 'sync'` 是必须的 —— 切换后立刻到达的帧必须按新会话
  // 归约，异步 flush 会让它落到旧 key 的桶里。
  watch(
    () => sessionKey.value,
    (session, previous) => {
      stopTicker()
      if (previous) {
        sessionRuns.set(previous, runs.value)
        sessionDropped.set(previous, droppedRuns.value)
      }
      const stored = readRuns(session)
      runs.value = sessionRuns.get(session) ?? stored.runs
      droppedRuns.value = sessionDropped.get(session) ?? stored.dropped
      now.value = Date.now()
      if (runs.value.some(run => run.status === 'running')) ensureTicker()
    },
    { flush: 'sync' },
  )

  // 只落已结束的编排：running 的持久化后重开会永远停在转圈。
  watch(
    runs,
    (items) => {
      const session = sessionKey.value
      // 进程内缓存保持最新：组件重挂载（离开对话页再回来）也要能拿回运行中的卡片。
      if (session) {
        sessionRuns.set(session, items)
        sessionDropped.set(session, droppedRuns.value)
      }
      writeRuns(
        session,
        items.filter(run => run.status !== 'running').slice(0, MAX_RUNS),
        droppedRuns.value,
      )
    },
    { deep: true },
  )

  function ensureTicker() {
    if (ticker) return
    ticker = setInterval(() => {
      now.value = Date.now()
      if (!runs.value.some(run => run.status === 'running')) stopTicker()
    }, 1000)
  }

  function stopTicker() {
    if (ticker) {
      clearInterval(ticker)
      ticker = null
    }
  }

  function findMember(run: OrchestrationRun, memberId: string): OrchestrationMember | undefined {
    return run.members.find(m => m.id === memberId)
  }

  /**
   * 把一帧编排进度归约进 `list`，返回被修改的列表；`null` 表示该帧被忽略。
   *
   * 抽成「对列表操作」而不是直接读写 `runs.value`，是因为非当前会话的帧也必须
   * 归约并缓存 —— 否则切走期间的进度会整段丢失（切回来只剩一张过期的卡）。
   */
  function applyProgress(
    list: OrchestrationRun[],
    payload: Record<string, unknown>,
    /** 归约副作用：被 `MAX_RUNS` 挤掉的更早编排条数（调用方要留着计数）。 */
    stats: { dropped: number } = { dropped: 0 },
  ): OrchestrationRun[] | null {
    const phase = str(payload.phase) as OrchestrationPhase
    const runId = str(payload.runId) || `run-local-${++seq}`
    const findRun = (id: string) => list.find(run => run.runId === id)

    if (phase === 'run_started') {
      const existing = findRun(runId)
      if (!existing) {
        const created: OrchestrationRun = {
          runId,
          form: str(payload.form) || 'swarm',
          goal: str(payload.goal),
          status: 'running',
          startedAtMs: Date.now(),
          endedAtMs: null,
          memberEstimate: num(payload.memberEstimate) ?? 0,
          members: [],
          synthesizing: false,
          reply: '',
          error: '',
          // 派发决策提示（可能没有）：帧上没有该键就写 `null`，渲染层才有一个可判定的「没有」。
          notice: (payload.notice as AppNotice | undefined) ?? null,
        }
        // 新的在前：最近一次编排贴近日志关注点。超出上限的更早编排被挤掉，条数如实上报。
        const next = [created, ...list]
        if (next.length > MAX_RUNS) {
          stats.dropped += next.length - MAX_RUNS
          return next.slice(0, MAX_RUNS)
        }
        return next
      }
      // 重连对账 / 服务端重放会再发一次 run_started：已存在的 run 不得被重置起点，
      // 更不得把已落定的终态改回 running（否则卡片会「完成 → 又运行」）。
      existing.form = str(payload.form) || existing.form
      existing.goal = str(payload.goal) || existing.goal
      existing.memberEstimate = num(payload.memberEstimate) ?? existing.memberEstimate
      // 重放若带了 notice（例如这次才被成本闸拦下），覆盖它；不带则保留已有值。
      if (payload.notice) existing.notice = payload.notice as AppNotice
      return list
    }

    const run = findRun(runId)
    if (!run) return null
    const memberId = str(payload.memberId)
    const member = memberId ? findMember(run, memberId) : undefined
    const terminated = run.status === 'completed' || run.status === 'failed'

    if (phase === 'member_started') {
      // 终态之后的迟到帧（重放 / 乱序）不得再造出「运行中」的假成员行。
      if (terminated) return null
      if (memberId && !member) {
        run.members = [
          ...run.members,
          {
            id: memberId,
            role: str(payload.role),
            roleLabel: str(payload.roleLabel) || str(payload.role) || memberId.slice(0, 6),
            task: str(payload.task),
            status: 'running',
            startedAtMs: Date.now(),
            elapsedMs: null,
            summary: '',
            tools: [],
            thinkingRounds: [],
          },
        ]
      }
      return list
    }

    if (phase === 'member_thinking' && member) {
      // 终态后的迟到帧不追加（重放/乱序），否则已完成的成员会不断长出新思考。
      if (terminated) return null
      const text = str(payload.thinking).trim()
      if (!text) return null
      const round = num(payload.round) ?? (member.thinkingRounds?.length ?? 0) + 1
      const rounds = member.thinkingRounds ?? []
      // 同一轮重复帧（重连重放）覆盖而不是追加。
      member.thinkingRounds = [...rounds.filter(item => item.round !== round), { round, text }]
        .sort((a, b) => a.round - b.round)
        .slice(-MAX_THINKING_ROUNDS)
      return list
    }

    if (phase === 'tool_call' && member) {
      // 同上：已完成/失败之后不再追加运行中的工具行。
      if (terminated) return null
      const row: OrchestrationToolRow = {
        id: `tool-${++toolSeq}`,
        tool: str(payload.tool),
        argsPreview: str(payload.argsPreview),
        outputPreview: '',
        status: 'running',
        elapsedMs: null,
        at: new Date().toLocaleTimeString(),
      }
      member.tools = [...member.tools, row].slice(-MAX_TOOLS_PER_MEMBER)
      return list
    }

    if (phase === 'tool_result' && member) {
      const tool = str(payload.tool)
      // 结果帧不带宽带 id：回填该成员**最近一条同名且仍在运行**的工具行，
      // 多轮同名调用时才能正确配对（按名字找第一条会把结果贴错行）。
      const row = [...member.tools].reverse().find(t => t.tool === tool && t.status === 'running')
      if (row) {
        row.status = payload.ok === true ? 'ok' : 'error'
        row.outputPreview = str(payload.outputPreview)
        row.elapsedMs = num(payload.elapsedMs)
      }
      return list
    }

    if (phase === 'member_completed' && member) {
      member.status = payload.ok === true ? 'ok' : 'error'
      member.elapsedMs = num(payload.elapsedMs)
      member.summary = str(payload.summary)
      // 产物清单：后端只上报**成功写类工具**的真实路径（已去重）。旧版本没有这两个
      // 字段，缺省成空数组 + 未截断 —— 不能把「旧帧没带」显示成「他什么都没交」。
      member.artifacts = Array.isArray(payload.artifacts)
        ? payload.artifacts.filter((a): a is string => typeof a === 'string')
        : (member.artifacts ?? [])
      member.artifactsTruncated = payload.artifactsTruncated === true
      // 验收账本：只在后端真的带了字段时覆盖，缺键不等于「没验收」。
      if ('productDigest' in payload) {
        const raw = payload.productDigest
        if (raw && typeof raw === 'object') {
          const digest = raw as { acceptedAtMs?: unknown; files?: unknown }
          member.productDigest = {
            acceptedAtMs: num(digest.acceptedAtMs) ?? undefined,
            files: Array.isArray(digest.files)
              ? digest.files
                  .filter((f): f is { path?: string; sha256?: string } => !!f && typeof f === 'object')
                  .map(f => ({
                    path: typeof f.path === 'string' ? f.path : undefined,
                    sha256: typeof f.sha256 === 'string' ? f.sha256 : undefined,
                  }))
              : [],
          }
        } else {
          member.productDigest = null
        }
      }
      if ('productChanged' in payload) {
        member.productChanged = Array.isArray(payload.productChanged)
          ? payload.productChanged.filter((p): p is string => typeof p === 'string')
          : []
      }
      // 成员结束时仍标 running 的工具行统一收口，避免出现「永远转圈」的假运行态。
      member.tools = member.tools.map(t =>
        t.status === 'running' ? { ...t, status: member.status === 'ok' ? 'ok' : 'error' } : t,
      )
      return list
    }

    if (phase === 'lead_synthesizing') {
      if (run.status !== 'running') return list
      run.synthesizing = true
      return list
    }

    if (phase === 'run_completed' || phase === 'run_failed') {
      const ok = phase === 'run_completed' && payload.ok !== false
      run.status = ok ? 'completed' : 'failed'
      run.error = ok ? '' : str(payload.error)
      run.synthesizing = false
      run.endedAtMs = Date.now()
      run.reply = str(payload.reply) || run.reply
      const summaries = Array.isArray(payload.summaries) ? payload.summaries : []
      // 后端把成员摘要按顺序回传：没有单独 member_completed 的成员在这里补齐，
      // 保证「结论可见」而不是只有最终答复。
      // 终态即事实：丢失 member_completed 时成员行与工具行也必须收口 ——
      // 否则卡片头写着「已完成」，展开后成员/工具还在转圈。
      run.members = run.members.map((m, i) => {
        const summary = m.summary || (typeof summaries[i] === 'string' ? (summaries[i] as string) : '')
        const status: 'ok' | 'error' = ok ? 'ok' : 'error'
        return {
          ...m,
          summary,
          status: m.status === 'running' ? status : m.status,
          // 不再用本地时差补算：终态缺 `elapsedMs` 就留 `null`，由渲染层写「—」。
          // 后端已在收口时给未上报的成员补一条 member_completed（契约 §4），
          // 这里再补一个数就是编造。
          tools: m.tools.map(t =>
            t.status === 'running' ? { ...t, status } : t,
          ),
        }
      })
      return list
    }

    return null
  }

  /**
   * 处理一帧编排进度。
   *
   * 非当前会话的帧**不再丢弃**：归约进该会话的缓存并落终态快照，
   * 用户切回去就能看到完整（且已收敛）的卡片。
   */
  function handleFrame(frame: OrchestrationProgressFrame) {
    const payload = frame.payload
    if (!payload || payload.kind !== 'orchestration') return
    // 产线（`line.run`）复用同一套相位词表发布进度，但它在对话流里有**自己的**
    // 回执面（LineRunPanel）。这里的泳道卡是「一次编排 = 一条泳道，标签是表单」，
    // 而 `form` 缺省会兜底成 `swarm` —— 拿它呈现一条 solo/panel/relay 产线就是说谎。
    // 后端为此在帧上钉了 `engine: "line"`（不新造事件名，见计划 §7.1），所以在这
    // 个入口按引擎归属分流，而不是在渲染层猜 runId 前缀。
    if (payload.engine === 'line') return
    const current = sessionKey.value
    const frameSession = str(frame.meta?.session) || current
    if (!frameSession) return
    const isCurrent = !current || frameSession === current
    const list = isCurrent
      ? runs.value
      : (sessionRuns.get(frameSession) ?? readRuns(frameSession).runs)
    const stats = { dropped: 0 }
    const next = applyProgress(list, payload, stats)
    if (!next) return
    // 被 `MAX_RUNS` 挤掉的更早编排：计数必须留着，界面上要写「另有 N 次未显示」。
    let dropped = sessionDropped.get(frameSession) ?? 0
    if (stats.dropped > 0) {
      dropped += stats.dropped
      sessionDropped.set(frameSession, dropped)
    }
    if (isCurrent) {
      runs.value = [...next]
      droppedRuns.value = dropped
      if (next.some(run => run.status === 'running')) ensureTicker()
      return
    }
    sessionRuns.set(frameSession, next)
    writeRuns(
      frameSession,
      next.filter(run => run.status !== 'running').slice(0, MAX_RUNS),
      dropped,
    )
  }

  /**
   * 对账发现服务端**完全没有**这个 run 的任何记录（网关重启 / 后台任务被 kill）：
   * 如实收口为失败，而不是让卡片无限转圈。仅在覆盖窗口确实包含该 run 的起点时调用。
   */
  function markRunLost(runId: string, error: string, sourceSession = sessionKey.value) {
    const list = sourceSession === sessionKey.value ? runs.value : sessionRuns.get(sourceSession)
    const run = list?.find(run => run.runId === runId && run.status === 'running')
    if (!run) return
    // 丢失记录只有本地观察时长；正常后端终态仍只认上报的耗时。
    run.members = run.members.map(member => ({
      ...member,
      elapsedMs: member.elapsedMs ?? Math.max(0, Date.now() - member.startedAtMs),
    }))
    handleFrame({
      payload: { kind: 'orchestration', phase: 'run_failed', runId, ok: false, error },
      meta: { session: sourceSession },
    })
  }

  const activeCount = computed(() => runs.value.filter(r => r.status === 'running').length)

  function clear() {
    runs.value = []
    droppedRuns.value = 0
    sessionRuns.delete(sessionKey.value)
    sessionDropped.delete(sessionKey.value)
    stopTicker()
  }

  // 只在组件 setup 内注册卸载钩子：单测与独立调用没有组件实例，注册会刷 Vue 告警。
  if (getCurrentInstance()) onBeforeUnmount(stopTicker)

  return { runs, now, activeCount, droppedRuns, handleFrame, markRunLost, clear }
}
