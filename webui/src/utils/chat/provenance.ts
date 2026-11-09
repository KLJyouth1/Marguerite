/**
 * 转述来源标识（M3）。
 *
 * 问题：子代理回报 / 主会话转述在界面上和「本机真跑过命令」长得一样，
 * 用户无法判断这句话是谁说的。这里只做**来源标注**，绝不改写正文。
 *
 * 口径（与仓库「后端字段可缺席」一致）：
 * · 只认后端或消息模型明确给出的 `provenanceKind`；
 * · 缺失 / 未知取值一律返回 null —— **不推断**成 `model_claim`，
 *   也不因为「这条消息没有工具调用」就给它贴标；
 * · 同义词只在明确的枚举内归一（`local-exec` → `local_exec`），不做语义猜测。
 */

export type ProvenanceKind = 'local_exec' | 'tool_receipt' | 'agent_relay' | 'model_claim'

export interface ProvenanceBadge {
  kind: ProvenanceKind
  /** i18n key（`chat.provenance.*`）。 */
  labelKey: string
  /** ok=本机证据；warn=转述；dim=模型自述。 */
  tone: 'ok' | 'warn' | 'dim'
  /** 是否属于「未抽查」一类（转述 / 自述）。 */
  unverified: boolean
}

const SYNONYMS: Record<string, ProvenanceKind> = {
  local_exec: 'local_exec',
  'local-exec': 'local_exec',
  local: 'local_exec',
  tool_receipt: 'tool_receipt',
  'tool-receipt': 'tool_receipt',
  tool: 'tool_receipt',
  agent_relay: 'agent_relay',
  'agent-relay': 'agent_relay',
  relay: 'agent_relay',
  subagent: 'agent_relay',
  model_claim: 'model_claim',
  'model-claim': 'model_claim',
  claim: 'model_claim',
}

const BADGES: Record<ProvenanceKind, ProvenanceBadge> = {
  local_exec: { kind: 'local_exec', labelKey: 'chat.provenance.localExec', tone: 'ok', unverified: false },
  tool_receipt: { kind: 'tool_receipt', labelKey: 'chat.provenance.toolReceipt', tone: 'ok', unverified: false },
  agent_relay: { kind: 'agent_relay', labelKey: 'chat.provenance.agentRelay', tone: 'warn', unverified: true },
  model_claim: { kind: 'model_claim', labelKey: 'chat.provenance.modelClaim', tone: 'dim', unverified: true },
}

/** 把后端 `provenanceKind` 归一成一个徽标描述；认不出就 null（宁可不显示）。 */
export function provenanceBadge(raw: unknown): ProvenanceBadge | null {
  if (typeof raw !== 'string') return null
  const key = raw.trim().toLowerCase()
  if (!key) return null
  const kind = SYNONYMS[key]
  return kind ? BADGES[kind] : null
}

/** 子代理回报卡天然是转述：这是结构事实，不是对内容的推断。 */
export const SUBAGENT_RELAY_BADGE: ProvenanceBadge = BADGES.agent_relay
