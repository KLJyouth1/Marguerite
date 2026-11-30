/**
 * useMcpAuthorization.ts — MCP 服务授权请求的诚实状态机（2026-11-30）。
 *
 * 依据：docs/design/mcp-authorization-flow-2026-11-29.md §4（状态机）与
 * §0 总原则（默认未授权；状态由一次真实核查驱动，不由“用户点过按钮”推断）。
 *
 * 本版本能到达的状态只有：
 *   not-requested → requested → awaiting-provider → denied / revoked
 *   requested → sandbox-pending（仅滴滴、麦当劳）→ denied / revoked
 *   not-wired（目录项本身待核实、无可用授权入口）
 *
 * `authorized` 在类型里保留，但本版本没有任何代码路径写入它：
 * 没有真实核查调用（只读接口 / token 有效期），就永远不显示“已授权”。
 * 这是故意的——见 `canCallService()` 与测试
 * `useMcpAuthorization.test.ts` 的“绝不伪造已授权”一组断言。
 * 未来接通真实 OAuth + 一次只读核查后，再由核查函数写入 authorized。
 *
 * 不碰真实 OAuth 凭证、不注册任何真实服务、不发起网络请求。
 * 状态只存在本地 localStorage（键见 MCP_AUTHORIZATION_STORAGE_KEY），
 * 每条记录带时间戳、请求时的范围文案与完整流转历史（审计用）。
 */
import { computed, ref } from 'vue'

export const MCP_AUTHORIZATION_STORAGE_KEY = 'marguerite.mcp.authorization.v1'

export type McpAuthStatus =
  | 'not-requested'
  | 'requested'
  | 'awaiting-provider'
  | 'sandbox-pending'
  | 'denied'
  | 'revoked'
  | 'not-wired'
  | 'authorized'

export interface McpAuthEvent {
  status: McpAuthStatus
  at: string
  note?: string
}

export interface McpAuthRecord {
  serviceId: string
  serviceName: string
  status: McpAuthStatus
  /** 请求授权时记录的范围文案（来自目录数据），此后只读。 */
  scopes: string
  /** 是否走了沙箱流程（滴滴 / 麦当劳）。沙箱 ≠ 真实授权，见下。 */
  sandbox: boolean
  docsUrl: string | null
  updatedAt: string
  history: McpAuthEvent[]
}

/** 调用方（McpView）传入的目录项最小信息：只取 id / 名称 / 范围 / 状态。 */
export interface McpAuthTarget {
  id: string
  name: string
  scopes: string
  status: 'verified' | 'guide' | 'pending'
  docsUrl?: string
}

export interface McpSandboxGuide {
  docsUrl: string
  steps: string[]
  /** 必须随指引一起展示的警告文案。 */
  warning: string
}

/**
 * 沙箱指引（只有这两家）：步骤来自授权流程文档 §8 与目录数据的 docsUrl。
 * 这里只有“去哪里、按什么顺序做”的指引文字，不含任何凭证、不发起请求；
 * 走完沙箱步骤也不会变成 authorized——沙箱流程的终点是 sandbox-pending，
 * 仍需一次真实核查才能谈“已授权”。
 */
export const MCP_SANDBOX_GUIDES: Record<string, McpSandboxGuide> = {
  didi: {
    docsUrl: 'https://mcp.didichuxing.com/',
    steps: [
      '打开滴滴 MCP 官方文档，先走调试（沙箱）端点',
      '按文档申请 MCP Key；Key 写在 URL 里即凭据，只进系统钥匙串，勿粘贴进聊天记录或日志',
      '先用只读调用（估价）验证，再决定是否切生产；生产首次下单前须再确认一次',
    ],
    warning: '沙箱，未接真实 OAuth：本版本不做任何真实核查，走完沙箱步骤也不会显示“已授权”。',
  },
  'mcdonalds-cn': {
    docsUrl: 'https://open.mcd.cn/mcp/doc',
    steps: [
      '打开麦当劳开放平台文档，扫码登录后申请 MCP Token（Bearer）',
      'Token 只进系统钥匙串，勿粘贴进聊天记录或日志',
      '先用只读调用（优惠查询）验证 Token，再决定是否启用下单',
    ],
    warning: '沙箱，未接真实 OAuth：本版本不做任何真实核查，完成申请也不会显示“已授权”。',
  },
}

const TERMINAL_STATES: ReadonlySet<McpAuthStatus> = new Set(['denied', 'revoked', 'not-wired'])

interface McpAuthPersisted {
  version: 1
  records: Record<string, McpAuthRecord>
}

function nowIso(): string {
  return new Date().toISOString()
}

function readStorage(): McpAuthPersisted {
  try {
    if (typeof localStorage === 'undefined') return { version: 1, records: {} }
    const raw = localStorage.getItem(MCP_AUTHORIZATION_STORAGE_KEY)
    if (!raw) return { version: 1, records: {} }
    const parsed: unknown = JSON.parse(raw)
    if (
      typeof parsed !== 'object' ||
      parsed === null ||
      (parsed as McpAuthPersisted).version !== 1 ||
      typeof (parsed as McpAuthPersisted).records !== 'object' ||
      (parsed as McpAuthPersisted).records === null
    ) {
      return { version: 1, records: {} }
    }
    return parsed as McpAuthPersisted
  } catch {
    // 本地记录损坏只影响展示：丢弃并从空状态开始，不抛错、不静默修复成“已授权”。
    return { version: 1, records: {} }
  }
}

function writeStorage(records: Record<string, McpAuthRecord>): void {
  try {
    if (typeof localStorage === 'undefined') return
    const payload: McpAuthPersisted = { version: 1, records }
    localStorage.setItem(MCP_AUTHORIZATION_STORAGE_KEY, JSON.stringify(payload))
  } catch {
    // 存储写满 / 被禁用时只影响持久化：内存里的状态照常用，不抛错。
  }
}

// 模块级单例：McpView 与目录组件共享同一份授权状态。
const recordsRef = ref<Record<string, McpAuthRecord>>(readStorage().records)

function persist(): void {
  writeStorage(recordsRef.value)
}

function appendHistory(record: McpAuthRecord, status: McpAuthStatus, note?: string): void {
  const event: McpAuthEvent = { status, at: nowIso() }
  if (note) event.note = note
  record.history = [...record.history, event]
  record.updatedAt = event.at
}

export function useMcpAuthorization() {
  const records = computed<McpAuthRecord[]>(() =>
    Object.values(recordsRef.value)
      .filter((record) => record.status !== 'not-requested')
      .sort((a, b) => (a.updatedAt < b.updatedAt ? 1 : -1)),
  )

  function statusOf(serviceId: string): McpAuthStatus {
    return recordsRef.value[serviceId]?.status ?? 'not-requested'
  }

  function recordOf(serviceId: string): McpAuthRecord | null {
    return recordsRef.value[serviceId] ?? null
  }

  /**
   * 用户点“请求授权”：只记录请求本身（时间 + 范围），不向任何服务发请求、
   * 不改变“已授权”状态。目录项待核实（pending）时记 not-wired，诚实说明
   * 无可用授权入口。已在流转中的重复点击不产生第二条历史。
   */
  function requestAuthorization(target: McpAuthTarget): McpAuthRecord {
    const existing = recordsRef.value[target.id]
    if (existing && !TERMINAL_STATES.has(existing.status)) return existing
    const now = nowIso()
    const record: McpAuthRecord = {
      serviceId: target.id,
      serviceName: target.name,
      status: target.status === 'pending' ? 'not-wired' : 'requested',
      scopes: target.scopes,
      sandbox: false,
      docsUrl: target.docsUrl ?? null,
      updatedAt: now,
      history: [
        {
          status: target.status === 'pending' ? 'not-wired' : 'requested',
          at: now,
          note:
            target.status === 'pending'
              ? '目录项待核实，无可用授权入口'
              : '已记录授权请求；尚未向服务方发起授权，未授权',
        },
      ],
    }
    recordsRef.value = { ...recordsRef.value, [target.id]: record }
    persist()
    return record
  }

  /**
   * 用户打开了官方授权页：只记录“已打开”，等待其在服务方完成。
   * 打开 ≠ 完成，本版本无核查调用，因此不推进到 authorized。
   */
  function markAwaitingProvider(serviceId: string): McpAuthRecord | null {
    const record = recordsRef.value[serviceId]
    if (!record || record.status !== 'requested') return null
    record.status = 'awaiting-provider'
    appendHistory(record, 'awaiting-provider', '已打开官方授权页，等待在服务方完成；未核实前不显示已授权')
    recordsRef.value = { ...recordsRef.value }
    persist()
    return record
  }

  /**
   * 用户打开沙箱指引（仅滴滴 / 麦当劳）：终点是 sandbox-pending。
   * 沙箱 ≠ 真实 OAuth，走完也不会变成 authorized。
   */
  function markSandboxPending(serviceId: string): McpAuthRecord | null {
    const record = recordsRef.value[serviceId]
    if (!record || record.status !== 'requested') return null
    if (!(serviceId in MCP_SANDBOX_GUIDES)) return null
    record.status = 'sandbox-pending'
    record.sandbox = true
    appendHistory(record, 'sandbox-pending', '沙箱指引已打开，未接真实 OAuth')
    recordsRef.value = { ...recordsRef.value }
    persist()
    return record
  }

  function deny(serviceId: string): McpAuthRecord | null {
    const record = recordsRef.value[serviceId]
    if (!record || TERMINAL_STATES.has(record.status)) return null
    record.status = 'denied'
    appendHistory(record, 'denied', '用户放弃授权请求')
    recordsRef.value = { ...recordsRef.value }
    persist()
    return record
  }

  function revoke(serviceId: string): McpAuthRecord | null {
    const record = recordsRef.value[serviceId]
    // 只有“进行中”的请求可撤销：denied / not-wired / revoked 已是终态，
    // 无授权可撤，撤销它们是空操作。
    if (!record || !['requested', 'awaiting-provider', 'sandbox-pending', 'authorized'].includes(record.status)) return null
    record.status = 'revoked'
    appendHistory(record, 'revoked', '用户撤销：本地立即停用该范围')
    recordsRef.value = { ...recordsRef.value }
    persist()
    return record
  }

  /**
   * 调用门禁：只有 authorized 才能调。 本版本 authorized 不可达，
   * 因此对一切服务都返回 false——“不凭空调用未授权的服务”的执行点。
   * 真实 OAuth + 一次只读核查接通后，核查通过的服务才会返回 true。
   */
  function canCallService(serviceId: string): boolean {
    return statusOf(serviceId) === 'authorized'
  }

  /** 仅测试用：清内存与本地记录。生产代码不调用。 */
  function __resetForTests(): void {
    recordsRef.value = {}
    try {
      if (typeof localStorage !== 'undefined') {
        localStorage.removeItem(MCP_AUTHORIZATION_STORAGE_KEY)
      }
    } catch {
      // ignore
    }
  }

  /** 仅测试用：从 localStorage 重读（模拟刷新页面后恢复）。 */
  function __reloadForTests(): void {
    recordsRef.value = readStorage().records
  }

  return {
    records,
    statusOf,
    recordOf,
    requestAuthorization,
    markAwaitingProvider,
    markSandboxPending,
    deny,
    revoke,
    canCallService,
    __resetForTests,
    __reloadForTests,
  }
}

export type McpAuthorizationStore = ReturnType<typeof useMcpAuthorization>
