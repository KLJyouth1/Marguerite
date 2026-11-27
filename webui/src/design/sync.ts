/**
 * 协作同步器：一条 op 提交队列 + 一条长轮询拉取 + 一条 presence 心跳。
 *
 * 与 `crdt.ts` 的分工：这里只管**传输与节流**，不懂合并；合并永远在 `CrdtDoc`。
 *
 * 三条循环：
 * 1. `queue()` → 16ms 合并成一批 POST；失败不丢，留在 outbox 里重试（断线重连不丢改动）。
 * 2. 长轮询 `GET ops?since=N&wait=15`：拿到别人/智能体的 op，`since` 只由轮询推进。
 * 3. presence：变化驱动 + 5s 心跳；全员 presence 按 2.5s 轮询（独处时退到 8s）。
 *
 * 节流预算是硬约束，不是随意取值：网关对同源 `/api` 有 100 req/60s 的 per-IP 限流
 * （`gateway/middleware.py` 的 `RateLimitMiddleware`），而 presence 走轮询而非 WS。
 * 单客户端稳态 ≈ 24(写) + 24(读) + 4(长轮询) = 52 req/min；同一台机器开两个客户端
 * 就会顶到桶上限，所以遇到 429 时 `throttle` 翻倍退避（上限 4x），三次成功后回落。
 * 不把 429 当断线：它只是"被限速"，画布仍可用。
 *
 * 延迟读数（验收要用）：`stats()` 给出 presence 往返、op 往返、轮询到落地三组 p50/p95。
 */

import { designApi, type PresencePayload, type PresenceSnapshot } from './api'
import type { ActorRecord, DesignOp, PendingOp } from './types'

export type SyncState = 'idle' | 'connecting' | 'live' | 'offline'

export interface LatencySummary {
  count: number
  p50: number
  p95: number
  max: number
  last: number
}

export class LatencyTracker {
  private readonly samples: number[] = []

  constructor(private readonly capacity = LATENCY_SAMPLE_CAPACITY) {}

  push(value: number): void {
    if (!Number.isFinite(value) || value < 0) return
    this.samples.push(value)
    if (this.samples.length > this.capacity) this.samples.shift()
  }

  get size(): number {
    return this.samples.length
  }

  summary(): LatencySummary {
    if (this.samples.length === 0) return { count: 0, p50: 0, p95: 0, max: 0, last: 0 }
    const sorted = [...this.samples].sort((a, b) => a - b)
    const at = (q: number) => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))]
    return {
      count: sorted.length,
      p50: Math.round(at(0.5) * 10) / 10,
      p95: Math.round(at(0.95) * 10) / 10,
      max: Math.round(sorted[sorted.length - 1] * 10) / 10,
      last: Math.round(sorted[sorted.length - 1] * 10) / 10,
    }
  }
}

export interface SyncHandlers {
  onOps: (ops: DesignOp[], source: 'remote' | 'self') => void
  onPresence: (snapshot: PresenceSnapshot) => void
  onState: (state: SyncState) => void
  onError: (error: unknown, context: 'ops' | 'poll' | 'presence' | 'lifecycle') => void
  /** join/改名的权威参与者记录（拿到就叫一次，用于立刻显示自己的名字）。 */
  onJoined?: (actor: ActorRecord) => void
  /**
   * 服务端**明确拒绝**了这一批 op（400/403/404/409/410）——不可重试。
   * 上层据此把乐观渲染的 op 从本地副本里撤掉（回滚）。
   */
  onRejected?: (ops: DesignOp[], error: unknown) => void
}

interface QueuedOp {
  op: DesignOp
  resolve?: (ok: boolean) => void
}

const FLUSH_DEBOUNCE_MS = 16
const PRESENCE_INTERVAL_MS = 2500
const PRESENCE_POLL_MS = 2500
const PRESENCE_POLL_SOLO_MS = 8000
const PRESENCE_HEARTBEAT_MS = 5000
const LONGPOLL_SECONDS = 15
const MAX_THROTTLE = 4
/** 节流下限（未退避时的倍率）。 */
const MIN_THROTTLE = 1
/** 退避倍率：429 时翻倍、恢复时减半。 */
const THROTTLE_BACKOFF_FACTOR = 2
/** 触发节流回落所需的连续成功次数。 */
const THROTTLE_RECOVERY_STREAK = 3
/** 延迟样本环形缓冲容量。 */
const LATENCY_SAMPLE_CAPACITY = 200
/** 被限速（429）后的重试基础间隔（ms），再乘 throttle。 */
const POLL_RETRY_BASE_MS = 2000
/** 普通轮询错误的重试间隔（ms）。 */
const POLL_RETRY_DELAY_MS = 900

export class DesignSync {
  private readonly outbox: QueuedOp[] = []
  private flushTimer: ReturnType<typeof setTimeout> | null = null
  private pollAbort: AbortController | null = null
  private stopped = false
  private since = 0
  private localClock = 0
  private presenceTimer: ReturnType<typeof setTimeout> | null = null
  private lastPresenceSent = 0
  private pendingPresence: PresencePayload | null = null
  private presenceLoop: ReturnType<typeof setTimeout> | null = null
  private state: SyncState = 'idle'
  private throttle = MIN_THROTTLE
  private successStreak = 0
  private lastPresenceKey = ''
  private hasAudience = false
  private lastPayload: Omit<PresencePayload, 'actor' | 'sentAt'> | null = null
  private heartbeatTimer: ReturnType<typeof setInterval> | null = null

  readonly presenceRtt = new LatencyTracker()
  readonly opsRtt = new LatencyTracker()
  readonly applyLatency = new LatencyTracker()

  constructor(
    private readonly docId: string,
    private readonly self: ActorRecord,
    private readonly handlers: SyncHandlers,
  ) {}

  get started(): boolean {
    return this.since > 0
  }

  get id(): string {
    return this.docId
  }

  /** 当前权威昵称（服务端可能因重名追加了短 id 后缀）。 */
  get selfLabel(): string {
    return this.self.label
  }

  /** 用首屏加载到的 op 数量作为轮询起点；`lamport` 是已见 op 的最大 clock。 */
  seed(count: number, lamport = 0): void {
    this.since = count
    this.localClock = Math.max(this.localClock, lamport)
  }

  /** 见到远端/权威 op 就抬高本地时钟：保证我的下一次乐观写在本副本里是"较新"的。 */
  private observe(ops: readonly DesignOp[]): void {
    for (const op of ops) {
      if (typeof op.clock === 'number' && op.clock > this.localClock) this.localClock = op.clock
    }
  }

  async start(joinLabel: string): Promise<void> {
    this.stopped = false
    this.self.label = joinLabel || this.self.label
    this.setState('connecting')
    try {
      const joined = await designApi.join(this.docId, {
        id: this.self.id,
        label: this.self.label,
        kind: this.self.kind,
        level: this.self.level,
        color: this.self.color,
      })
      this.self.label = joined.actor?.label || this.self.label
      if (this.stopped) return
      this.handlers.onJoined?.(this.self)
      this.setState('live')
    } catch (error) {
      if (this.stopped) return
      this.handlers.onError(error, 'poll')
      this.setState('offline')
    }
    void this.pollLoop()
    this.schedulePresencePoll()
    // 心跳：人静置时也要让旁人看到"我还在场"，否则 15s 后会被判 stale。
    if (this.heartbeatTimer) clearInterval(this.heartbeatTimer)
    this.heartbeatTimer = setInterval(() => {
      if (this.lastPayload && !this.stopped) this.presence(this.lastPayload)
    }, PRESENCE_HEARTBEAT_MS)
  }

  /**
   * 改昵称：更新本地身份并重新 join，让服务端参与者表立刻改名。
   * 随后 store 会再发一次 presence（带 label），远端最多一个轮询周期就能看到新名字。
   */
  async setLabel(label: string): Promise<void> {
    this.self.label = label
    try {
      const joined = await designApi.join(this.docId, {
        id: this.self.id,
        label,
        kind: this.self.kind,
        level: this.self.level,
        color: this.self.color,
      })
      if (this.stopped) return
      this.self.label = joined.actor?.label || label
      this.handlers.onJoined?.(this.self)
    } catch (error) {
      if (this.stopped) return
      this.handlers.onError(error, 'presence')
    }
  }

  stop(): void {
    this.stopped = true
    this.pollAbort?.abort()
    this.pollAbort = null
    if (this.flushTimer) clearTimeout(this.flushTimer)
    if (this.presenceTimer) clearTimeout(this.presenceTimer)
    if (this.presenceLoop) clearTimeout(this.presenceLoop)
    if (this.heartbeatTimer) clearInterval(this.heartbeatTimer)
    this.flushTimer = null
    this.presenceTimer = null
    this.presenceLoop = null
    this.heartbeatTimer = null
    this.setState('idle')
  }

  /** 本地改动入队：先乐观应用（观感即时），再批量提交。 */
  queue(ops: PendingOp[], onOptimistic?: (ops: DesignOp[]) => void): void {
    if (ops.length === 0) return
    const stamped: DesignOp[] = ops.map((op) => {
      this.localClock += 1
      return {
        ...op,
        id: `${this.self.id}:${this.localClock}`,
        actor: this.self.id,
        clock: this.localClock,
      } as DesignOp
    })
    for (const op of stamped) this.outbox.push({ op })
    onOptimistic?.(stamped)
    if (this.flushTimer) return
    this.flushTimer = setTimeout(() => {
      this.flushTimer = null
      void this.flush()
    }, FLUSH_DEBOUNCE_MS)
  }

  private async flush(): Promise<void> {
    if (this.stopped || this.outbox.length === 0) return
    const batch = this.outbox.splice(0, this.outbox.length)
    const started = performance.now()
    try {
      const result = await designApi.appendOps(
        this.docId,
        this.self.id,
        batch.map((item) => item.op as DesignOp),
      )
      this.opsRtt.push(performance.now() - started)
      this.setState('live')
      this.observe(result.accepted)
      if (result.accepted.length > 0) {
        this.handlers.onOps(result.accepted, 'self')
      }
      batch.forEach((item) => item.resolve?.(true))
    } catch (error) {
      if (this.isRejection(error)) {
        // 明确拒绝（暂停的智能体 409、已终止 410、参数非法 400）重试多少次都一样：
        // 出队并交给上层回滚，别让乐观渲染的改动永远挂在画布上。
        this.setState('live')
        batch.forEach((item) => item.resolve?.(false))
        this.handlers.onRejected?.(
          batch.map((item) => item.op),
          error,
        )
        return
      }
      // 失败把 op 放回队首，等下次重试（顺序不乱）；同时把错误交给上层提示。
      this.outbox.unshift(...batch)
      if (!this.noteRateLimited(error)) this.setState('offline')
      this.handlers.onError(error, 'ops')
      if (this.flushTimer === null && !this.stopped) {
        this.flushTimer = setTimeout(() => {
          this.flushTimer = null
          void this.flush()
        }, 1200)
      }
    }
  }

  /** 400/403/404/409/410 是语义拒绝；429/5xx/断网都还有救，继续重试。 */
  private isRejection(error: unknown): boolean {
    const status = (error as { status?: number })?.status
    return status === 400 || status === 403 || status === 404 || status === 409 || status === 410
  }

  private async pollLoop(): Promise<void> {
    while (!this.stopped) {
      this.pollAbort = new AbortController()
      const started = performance.now()
      try {
        const result = await designApi.pollOps(
          this.docId,
          this.since,
          LONGPOLL_SECONDS,
          this.pollAbort.signal,
        )
        this.applyLatency.push(performance.now() - started)
        this.since = result.next
        this.noteOk()
        if (result.ops.length > 0) {
          this.observe(result.ops)
          this.setState('live')
          this.handlers.onOps(result.ops, 'remote')
        }
      } catch (error) {
        if (this.stopped) return
        const aborted = (error as { name?: string })?.name === 'AbortError'
        if (!aborted) {
          // 429 只是被限速：画布仍可用，不回落到 offline，只拉长重试间隔。
          const limited = this.noteRateLimited(error)
          if (!limited) this.setState('offline')
          this.handlers.onError(error, 'poll')
          await new Promise((resolve) => setTimeout(resolve, limited ? POLL_RETRY_BASE_MS * this.throttle : POLL_RETRY_DELAY_MS))
        }
      } finally {
        this.pollAbort = null
      }
    }
  }

  /**
   * presence 上报：变化驱动 + 心跳。
   *
   * 同样的光标/选区/编辑态不重复发（只在 5s 心跳时补一次），所以静置几乎不占配额；
   * 连续拖动时按 `PRESENCE_INTERVAL_MS * throttle` 合并，发最后一帧。
   */
  presence(payload: Omit<PresencePayload, 'actor' | 'sentAt'>): void {
    this.lastPayload = payload
    const key = JSON.stringify([
      payload.label,
      payload.cursor,
      payload.anchor,
      payload.selection,
      payload.editing,
      payload.tool,
    ])
    const now = Date.now()
    if (key === this.lastPresenceKey && now - this.lastPresenceSent < PRESENCE_HEARTBEAT_MS) return
    this.lastPresenceKey = key
    this.pendingPresence = { ...payload, actor: this.self.id, sentAt: now }
    if (this.presenceTimer) return
    const wait = Math.max(0, PRESENCE_INTERVAL_MS * this.throttle - (now - this.lastPresenceSent))
    this.presenceTimer = setTimeout(() => {
      this.presenceTimer = null
      void this.flushPresence()
    }, wait)
  }

  private async flushPresence(): Promise<void> {
    const payload = this.pendingPresence
    if (!payload || this.stopped) return
    this.pendingPresence = null
    this.lastPresenceSent = Date.now()
    const started = performance.now()
    try {
      await designApi.sendPresence(this.docId, payload)
      this.presenceRtt.push(performance.now() - started)
      this.noteOk()
    } catch (error) {
      if (!this.stopped) {
        this.noteRateLimited(error)
        this.handlers.onError(error, 'presence')
      }
    }
  }

  /**
   * presence 轮询：有人在一起画才用 2.5s，独处退到 8s；标签页在后台再翻倍。
   * 这是为了守住网关 100 req/60s 的 per-IP 配额（见文件头）。
   */
  private schedulePresencePoll(): void {
    if (this.stopped) return
    const base = this.hasAudience ? PRESENCE_POLL_MS : PRESENCE_POLL_SOLO_MS
    const hidden = typeof document !== 'undefined' && document.hidden
    const delay = base * this.throttle * (hidden ? 2 : 1)
    this.presenceLoop = setTimeout(() => {
      void (async () => {
        try {
          const snapshot = await designApi.getPresence(this.docId)
          if (!this.stopped) {
            this.hasAudience = (snapshot.presence ?? []).some(
              (person) => person.actor !== this.self.id && !person.stale,
            )
            this.noteOk()
            this.handlers.onPresence(snapshot)
          }
        } catch (error) {
          if (!this.stopped) {
            this.noteRateLimited(error)
            this.handlers.onError(error, 'presence')
          }
        } finally {
          this.schedulePresencePoll()
        }
      })()
    }, delay)
  }

  /** 429 是限速而不是断线：翻倍退避并返回 true，调用方据此别把状态打成 offline。 */
  private noteRateLimited(error: unknown): boolean {
    if ((error as { status?: number })?.status !== 429) return false
    this.throttle = Math.min(MAX_THROTTLE, this.throttle * THROTTLE_BACKOFF_FACTOR)
    this.successStreak = 0
    return true
  }

  private noteOk(): void {
    this.successStreak += 1
    if (this.successStreak >= THROTTLE_RECOVERY_STREAK && this.throttle > MIN_THROTTLE) {
      this.throttle = Math.max(MIN_THROTTLE, this.throttle / THROTTLE_BACKOFF_FACTOR)
      this.successStreak = 0
    }
  }

  async lifecycle(actorId: string, action: 'pause' | 'resume' | 'takeover' | 'terminate'): Promise<void> {
    try {
      await designApi.lifecycle(this.docId, actorId, action, this.self.id)
      const snapshot = await designApi.getPresence(this.docId)
      this.handlers.onPresence(snapshot)
    } catch (error) {
      this.handlers.onError(error, 'lifecycle')
    }
  }

  stats(): { presence: LatencySummary; ops: LatencySummary; poll: LatencySummary } {
    return {
      presence: this.presenceRtt.summary(),
      ops: this.opsRtt.summary(),
      poll: this.applyLatency.summary(),
    }
  }

  private setState(state: SyncState): void {
    if (this.state === state) return
    this.state = state
    this.handlers.onState(state)
  }
}
